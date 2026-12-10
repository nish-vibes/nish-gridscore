// Plays a loaded performance: notes through a small built-in synth, plus metronome clicks.
//
// The synth is a stand-in until the sampled piano arrives: a few sine partials with a
// piano-like decay and a short release, so playback can be heard and timed now.
#pragma once

#include "../ipc/protocol.h"

#include <juce_audio_devices/juce_audio_devices.h>

#include <algorithm>
#include <array>
#include <atomic>
#include <cmath>
#include <vector>

namespace gridscore::audio {

class Player final : public juce::AudioIODeviceCallback {
public:
    // Message thread: replace what is played. Stops playback.
    void load(std::vector<ipc::NoteEvent> notes, std::vector<ipc::ClickEvent> clicks) {
        std::stable_sort(notes.begin(), notes.end(), [](auto& a, auto& b) { return a.seconds < b.seconds; });
        std::stable_sort(clicks.begin(), clicks.end(), [](auto& a, auto& b) { return a.seconds < b.seconds; });
        const juce::SpinLock::ScopedLockType lock(guard);
        noteEvents = std::move(notes);
        clickEvents = std::move(clicks);
        playing.store(false);
        releaseAll();
    }

    // Message thread: start at a time; a loop is on when loopEnd > loopStart.
    void play(double fromSeconds, double loopStart, double loopEnd, bool metronome) {
        const juce::SpinLock::ScopedLockType lock(guard);
        loopFrom = loopStart;
        loopTo = loopEnd;
        clicksOn = metronome;
        seek(std::max(0.0, fromSeconds));
        playing.store(true);
    }

    void stop() {
        const juce::SpinLock::ScopedLockType lock(guard);
        playing.store(false);
        releaseAll();
    }

    double positionSeconds() const { return static_cast<double>(position.load()) / sampleRate.load(); }
    bool isPlaying() const { return playing.load(); }
    uint32_t rate() const { return static_cast<uint32_t>(sampleRate.load()); }

    void audioDeviceAboutToStart(juce::AudioIODevice* device) override { sampleRate.store(device->getCurrentSampleRate()); }
    void audioDeviceStopped() override {}

    void audioDeviceIOCallbackWithContext(const float* const*, int, float* const* outputs, int numOutputs, int numSamples,
                                          const juce::AudioIODeviceCallbackContext&) override {
        for (int ch = 0; ch < numOutputs; ++ch)
            if (outputs[ch] != nullptr) juce::FloatVectorOperations::clear(outputs[ch], numSamples);
        // Never wait in the audio thread: if the message thread holds the lock, play silence this block.
        const juce::SpinLock::ScopedTryLockType lock(guard);
        if (!lock.isLocked()) return;

        const double rate = sampleRate.load();
        int64_t pos = position.load();
        const bool on = playing.load();
        for (int i = 0; i < numSamples; ++i) {
            if (on) {
                const double t = static_cast<double>(pos) / rate;
                if (loopTo > loopFrom && t >= loopTo) {
                    releaseAll();
                    seek(loopFrom);
                    pos = position.load();
                }
                const double now = static_cast<double>(pos) / rate;
                while (nextNote < noteEvents.size() && noteEvents[nextNote].seconds <= now) trigger(noteEvents[nextNote++]);
                while (nextClick < clickEvents.size() && clickEvents[nextClick].seconds <= now) {
                    if (clicksOn) startClick(clickEvents[nextClick].downbeat);
                    ++nextClick;
                }
                ++pos;
            }
            const float s = renderSample(rate);
            for (int ch = 0; ch < numOutputs; ++ch)
                if (outputs[ch] != nullptr) outputs[ch][i] = s;
        }
        // Wrap at the end of the block too, so the reported position never sits on the loop end.
        if (on && loopTo > loopFrom && static_cast<double>(pos) / rate >= loopTo) {
            releaseAll();
            seek(loopFrom);
            pos = position.load();
        }
        if (on) position.store(pos);
        if (on && nextNote >= noteEvents.size() && nextClick >= clickEvents.size() && !(loopTo > loopFrom) && !anyVoice())
            playing.store(false); // reached the end
    }

private:
    struct Voice {
        bool active = false;
        bool releasing = false;
        uint8_t pitch = 0;
        double phase = 0, step = 0, amp = 0, age = 0, release = 1;
    };

    void seek(double seconds) {
        position.store(static_cast<int64_t>(seconds * sampleRate.load()));
        auto firstAt = [seconds](auto& list) {
            return static_cast<size_t>(std::lower_bound(list.begin(), list.end(), seconds,
                                                        [](auto& e, double t) { return e.seconds < t; }) - list.begin());
        };
        nextNote = firstAt(noteEvents);
        nextClick = firstAt(clickEvents);
    }

    void trigger(const ipc::NoteEvent& e) {
        if (e.velocity == 0) {
            for (auto& v : voices)
                if (v.active && !v.releasing && v.pitch == e.pitch) v.releasing = true;
            return;
        }
        // A free voice, or else the oldest one.
        Voice* pick = &voices[0];
        for (auto& v : voices) {
            if (!v.active) { pick = &v; break; }
            if (v.age > pick->age) pick = &v;
        }
        const double freq = 440.0 * std::pow(2.0, (e.pitch - 69) / 12.0);
        *pick = Voice { true, false, e.pitch, 0.0, juce::MathConstants<double>::twoPi * freq / sampleRate.load(), e.velocity / 127.0 * 0.18, 0.0, 1.0 };
    }

    void startClick(bool downbeat) {
        clickPhase = 0;
        clickStep = juce::MathConstants<double>::twoPi * (downbeat ? 1600.0 : 1100.0) / sampleRate.load();
        clickAmp = downbeat ? 0.35 : 0.22;
    }

    float renderSample(double rate) {
        double out = 0;
        const double dt = 1.0 / rate;
        for (auto& v : voices) {
            if (!v.active) continue;
            const double attack = std::min(1.0, v.age / 0.004);   // 4 ms attack, no click
            const double decay = std::exp(-v.age / 1.6);          // piano-like fall-off
            if (v.releasing) v.release *= std::exp(-dt / 0.03);   // about 120 ms to silence
            const double env = v.amp * attack * decay * v.release;
            out += env * (std::sin(v.phase) + 0.35 * std::sin(2 * v.phase) + 0.12 * std::sin(3 * v.phase));
            v.phase += v.step;
            if (v.phase > juce::MathConstants<double>::twoPi * 64) v.phase -= juce::MathConstants<double>::twoPi * 64;
            v.age += dt;
            if (v.release < 0.0005 || decay < 0.0005) v.active = false;
        }
        if (clickAmp > 0.0005) {
            out += clickAmp * std::sin(clickPhase);
            clickPhase += clickStep;
            clickAmp *= std::exp(-dt / 0.012);
        }
        return static_cast<float>(std::tanh(out)); // soft limit, never harsh clipping
    }

    void releaseAll() {
        for (auto& v : voices)
            if (v.active) v.releasing = true;
    }

    bool anyVoice() const {
        for (auto& v : voices)
            if (v.active) return true;
        return false;
    }

    juce::SpinLock guard;
    std::vector<ipc::NoteEvent> noteEvents;
    std::vector<ipc::ClickEvent> clickEvents;
    size_t nextNote = 0, nextClick = 0;
    double loopFrom = 0, loopTo = 0;
    bool clicksOn = false;
    std::array<Voice, 48> voices {};
    double clickPhase = 0, clickStep = 0, clickAmp = 0;
    std::atomic<bool> playing { false };
    std::atomic<int64_t> position { 0 };
    std::atomic<double> sampleRate { 48000.0 };
};

} // namespace gridscore::audio
