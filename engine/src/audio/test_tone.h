// A sine test tone with short fades, played from the audio callback.
#pragma once

#include <juce_audio_devices/juce_audio_devices.h>

#include <atomic>
#include <cmath>

namespace gridscore::audio {

class TestTone final : public juce::AudioIODeviceCallback {
public:
    // Thread-safe: called from the message thread while the device runs.
    void start(float frequencyHz, uint32_t durationMs) {
        frequency.store(frequencyHz);
        const double rate = sampleRate.load();
        remaining.store(static_cast<int64_t>(rate * durationMs / 1000.0));
        total.store(remaining.load());
    }

    void stop() { remaining.store(0); }

    bool isPlaying() const { return remaining.load() > 0; }

    void audioDeviceAboutToStart(juce::AudioIODevice* device) override {
        sampleRate.store(device->getCurrentSampleRate());
        phase = 0.0;
    }

    void audioDeviceStopped() override { remaining.store(0); }

    void audioDeviceIOCallbackWithContext(const float* const*, int, float* const* outputs, int numOutputs, int numSamples,
                                          const juce::AudioIODeviceCallbackContext&) override {
        for (int ch = 0; ch < numOutputs; ++ch)
            if (outputs[ch] != nullptr) juce::FloatVectorOperations::clear(outputs[ch], numSamples);

        int64_t left = remaining.load();
        if (left <= 0) return;

        const double rate = sampleRate.load();
        const double step = juce::MathConstants<double>::twoPi * frequency.load() / rate;
        const int64_t all = total.load();
        const double fade = rate * 0.01; // 10 ms fade in and out, so the tone never clicks
        const int n = static_cast<int>(std::min<int64_t>(left, numSamples));

        for (int i = 0; i < n; ++i) {
            const double done = static_cast<double>(all - left + i);
            const double togo = static_cast<double>(left - i);
            const double gain = level * std::min({ 1.0, done / fade, togo / fade });
            const float s = static_cast<float>(std::sin(phase) * gain);
            phase += step;
            if (phase > juce::MathConstants<double>::twoPi) phase -= juce::MathConstants<double>::twoPi;
            for (int ch = 0; ch < numOutputs; ++ch)
                if (outputs[ch] != nullptr) outputs[ch][i] = s;
        }
        remaining.store(left - n);
    }

private:
    static constexpr double level = 0.2; // about -14 dBFS
    std::atomic<float> frequency { 440.0f };
    std::atomic<double> sampleRate { 48000.0 };
    std::atomic<int64_t> remaining { 0 };
    std::atomic<int64_t> total { 0 };
    double phase = 0.0;
};

} // namespace gridscore::audio
