// NiSH GridScore audio engine: a sidecar process started by the app.
//
// It reads commands from stdin and writes events to stdout (see src/ipc/protocol.h). When stdin
// closes (the app quit or crashed) the engine stops the audio device and exits.
//
//   gridscore-engine            run as the app's sidecar
//   gridscore-engine --list     print the audio outputs, one per line, and exit
//   gridscore-engine --version  print the protocol version and exit

#include "audio/player.h"
#include "audio/test_tone.h"
#include "ipc/protocol.h"

#include <juce_audio_devices/juce_audio_devices.h>
#include <juce_events/juce_events.h>

#include <cstdio>
#include <iostream>
#include <thread>

#if JUCE_WINDOWS
#include <fcntl.h>
#include <io.h>
#endif

namespace ipc = gridscore::ipc;

namespace {

class Engine {
public:
    Engine() {
        devices.addAudioCallback(&tone);
        devices.addAudioCallback(&player);
    }
    ~Engine() {
        devices.removeAudioCallback(&player);
        devices.removeAudioCallback(&tone);
        devices.closeAudioDevice();
    }

    std::vector<ipc::DeviceInfo> listDevices() {
        std::vector<ipc::DeviceInfo> out;
        for (auto* type : devices.getAvailableDeviceTypes()) {
            type->scanForDevices();
            for (auto& name : type->getDeviceNames(false))
                out.push_back({ type->getTypeName().toStdString(), name.toStdString() });
        }
        return out;
    }

    ipc::Event handle(const ipc::Command& command) {
        if (std::holds_alternative<ipc::Ping>(command)) return ipc::Pong {};
        if (std::holds_alternative<ipc::ListDevices>(command)) return ipc::DeviceList { listDevices() };
        if (auto* open = std::get_if<ipc::OpenDevice>(&command)) return openDevice(open->driver, open->device);
        if (auto* t = std::get_if<ipc::PlayTestTone>(&command)) {
            if (devices.getCurrentAudioDevice() == nullptr) {
                auto opened = openDevice({}, {});
                if (std::holds_alternative<ipc::Error>(opened)) return opened;
            }
            tone.start(t->frequencyHz, t->durationMs);
            return ipc::TestToneStarted {};
        }
        if (std::holds_alternative<ipc::Stop>(command)) {
            tone.stop();
            player.stop();
            return ipc::Stopped {};
        }
        if (auto* load = std::get_if<ipc::LoadPerformance>(&command)) {
            const auto count = static_cast<uint32_t>(load->notes.size());
            player.load(load->notes, load->clicks);
            return ipc::Loaded { count };
        }
        if (auto* p = std::get_if<ipc::Play>(&command)) {
            if (devices.getCurrentAudioDevice() == nullptr) {
                auto opened = openDevice({}, {});
                if (std::holds_alternative<ipc::Error>(opened)) return opened;
            }
            player.play(p->fromSeconds, p->loopStart, p->loopEnd, p->metronome);
            return ipc::Playing { player.rate() };
        }
        if (std::holds_alternative<ipc::GetPosition>(command)) return ipc::Position { player.positionSeconds(), player.isPlaying() };
        return ipc::Error { ipc::ErrBadMessage, "unknown command" };
    }

private:
    // An empty driver or device means the system default.
    ipc::Event openDevice(const std::string& driver, const std::string& device) {
        if (!driver.empty()) {
            bool known = false;
            for (auto* type : devices.getAvailableDeviceTypes())
                known |= type->getTypeName().toStdString() == driver;
            if (!known) return ipc::Error { ipc::ErrDeviceNotFound, "no audio driver called " + driver };
            devices.setCurrentAudioDeviceType(juce::String(juce::CharPointer_UTF8(driver.c_str())), true);
        }

        juce::String error;
        if (device.empty()) {
            error = devices.initialise(0, 2, nullptr, true);
        } else {
            juce::AudioDeviceManager::AudioDeviceSetup setup;
            devices.getAudioDeviceSetup(setup);
            setup.outputDeviceName = juce::String(juce::CharPointer_UTF8(device.c_str()));
            setup.inputDeviceName = {};
            setup.useDefaultOutputChannels = true;
            setup.useDefaultInputChannels = false;
            setup.inputChannels.clear();
            error = devices.setAudioDeviceSetup(setup, true);
        }

        auto* current = devices.getCurrentAudioDevice();
        if (error.isNotEmpty() || current == nullptr) {
            auto why = error.isNotEmpty() ? error.toStdString() : std::string("no audio output found");
            return ipc::Error { current == nullptr ? ipc::ErrNoDevice : ipc::ErrDeviceOpenFailed, why };
        }
        return ipc::DeviceOpened {
            devices.getCurrentAudioDeviceType().toStdString(),
            current->getName().toStdString(),
            static_cast<uint32_t>(current->getCurrentSampleRate()),
            static_cast<uint32_t>(current->getCurrentBufferSizeSamples()),
        };
    }

    juce::AudioDeviceManager devices;
    gridscore::audio::TestTone tone;
    gridscore::audio::Player player;
};

void useBinaryStdio() {
#if JUCE_WINDOWS
    _setmode(_fileno(stdin), _O_BINARY);
    _setmode(_fileno(stdout), _O_BINARY);
#endif
}

} // namespace

int main(int argc, char* argv[]) {
    const std::string arg = argc > 1 ? argv[1] : "";
    if (arg == "--version") {
        std::printf("gridscore-engine protocol %u\n", ipc::PROTOCOL_VERSION);
        return 0;
    }

    juce::ScopedJuceInitialiser_GUI juce;
    auto engine = std::make_unique<Engine>();

    if (arg == "--list") {
        for (auto& d : engine->listDevices()) std::printf("%s: %s\n", d.driver.c_str(), d.name.c_str());
        return 0;
    }

    useBinaryStdio();
    auto* messages = juce::MessageManager::getInstance();

    // stdin is read on its own thread; each command is handled on the message thread,
    // which is also the only thread that writes to stdout.
    std::thread reader([messages, &engine] {
        ipc::Frame frame;
        while (ipc::readFrame(std::cin, frame)) {
            juce::MessageManager::callAsync([frame, &engine] {
                auto command = ipc::decodeCommand(frame);
                ipc::Event reply = command ? engine->handle(*command)
                                           : ipc::Event { ipc::Error { ipc::ErrBadMessage, "unreadable command" } };
                ipc::writeFrame(std::cout, ipc::encode(reply));
            });
        }
        // The app closed our input: shut down.
        messages->stopDispatchLoop();
    });

    messages->runDispatchLoop();
    reader.join();
    engine.reset();
    return 0;
}
