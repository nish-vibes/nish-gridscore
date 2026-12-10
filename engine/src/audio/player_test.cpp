// Offline test of the player: renders audio by calling the callback directly, no device needed.
#include "player.h"

#include <cstdio>

using namespace gridscore;

static int failures = 0;
#define CHECK(cond) do { if (!(cond)) { std::printf("FAIL %s:%d: %s\n", __FILE__, __LINE__, #cond); ++failures; } } while (0)

// Renders `seconds` of audio at 48 kHz in blocks of 480 samples; returns the peak level per 10 ms block.
static std::vector<float> render(audio::Player& p, double seconds) {
    const int block = 480;
    std::vector<float> left(block), right(block), peaks;
    float* outs[] = { left.data(), right.data() };
    juce::AudioIODeviceCallbackContext ctx {};
    const int blocks = static_cast<int>(seconds * 100);
    for (int b = 0; b < blocks; ++b) {
        p.audioDeviceIOCallbackWithContext(nullptr, 0, outs, 2, block, ctx);
        float peak = 0;
        for (float s : left) peak = std::max(peak, std::abs(s));
        peaks.push_back(peak);
    }
    return peaks;
}

int main() {
    juce::ScopedJuceInitialiser_GUI juce;

    // A half-second note: sound while it plays, silence soon after, position exact.
    {
        audio::Player p;
        p.load({ { 0.0, 69, 100 }, { 0.5, 69, 0 } }, {});
        p.play(0.0, 0, 0, false);
        auto peaks = render(p, 1.0);
        CHECK(peaks[10] > 0.05f);  // 0.1 s: playing
        CHECK(peaks[90] < 0.001f); // 0.9 s: released
        CHECK(!p.isPlaying());     // stopped at the end of the music
        CHECK(p.positionSeconds() > 0.5 && p.positionSeconds() < 1.0); // ends after the release tail
    }
    // No drift: after ten minutes of blocks the position is exactly the number of samples played.
    {
        audio::Player p;
        p.load({ { 0.0, 60, 80 }, { 700.0, 60, 0 } }, {});
        p.play(0.0, 0, 0, false);
        render(p, 600.0);
        CHECK(p.positionSeconds() == 600.0);
    }
    // A loop stays inside its range.
    {
        audio::Player p;
        p.load({ { 0.0, 60, 80 }, { 2.0, 60, 0 } }, { { 0.0, true }, { 0.5, false } });
        p.play(0.0, 0.0, 0.25, true);
        render(p, 1.0);
        CHECK(p.isPlaying());
        CHECK(p.positionSeconds() < 0.25);
    }
    // Starting part-way skips earlier events; the metronome alone makes sound.
    {
        audio::Player p;
        p.load({}, { { 0.0, true }, { 1.0, false } });
        p.play(0.9, 0, 0, true);
        auto peaks = render(p, 0.3);
        CHECK(peaks[2] < 0.001f);  // 0.92 s: nothing yet
        CHECK(peaks[10] > 0.05f);  // 1.00 s: the click
    }
    // Stop silences quickly.
    {
        audio::Player p;
        p.load({ { 0.0, 64, 120 }, { 5.0, 64, 0 } }, {});
        p.play(0.0, 0, 0, false);
        render(p, 0.2);
        p.stop();
        auto peaks = render(p, 0.5);
        CHECK(peaks.back() < 0.001f);
    }
    if (failures == 0) std::printf("player test: all passed\n");
    return failures == 0 ? 0 : 1;
}
