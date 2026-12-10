// Protocol self-test: decodes the same byte vectors the Rust tests use, and round-trips every message.
// Built as its own small program (no JUCE) and run in CI.
#include "protocol.h"

#include <cstdio>
#include <sstream>

using namespace gridscore::ipc;

static int failures = 0;
#define CHECK(cond) do { if (!(cond)) { std::printf("FAIL %s:%d: %s\n", __FILE__, __LINE__, #cond); ++failures; } } while (0)

int main() {
    // Same bytes as GOLDEN_OPEN_DEVICE in crates/ipc/src/codec.rs: OpenDevice { "ASIO", "RMEé" }.
    {
        Frame f { 3, { 4, 0, 0, 0, 'A', 'S', 'I', 'O', 5, 0, 0, 0, 'R', 'M', 'E', 0xC3, 0xA9 } };
        auto c = decodeCommand(f);
        CHECK(c.has_value());
        auto* o = std::get_if<OpenDevice>(&*c);
        CHECK(o && o->driver == "ASIO" && o->device == "RM\x45\xC3\xA9");
        CHECK(encode(*c).payload == f.payload);
    }
    // PlayTestTone { 440.0, 1000 } as in the Rust test exact_bytes.
    {
        Frame f { 4, { 0x00, 0x00, 0xDC, 0x43, 0xE8, 0x03, 0x00, 0x00 } };
        auto c = decodeCommand(f);
        auto* t = c ? std::get_if<PlayTestTone>(&*c) : nullptr;
        CHECK(t && t->frequencyHz == 440.0f && t->durationMs == 1000);
    }
    // Same bytes as GOLDEN_PLAY in crates/ipc/src/codec.rs.
    {
        Frame f { 7, { 0, 0, 0, 0, 0, 0, 0xF8, 0x3F, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x10, 0x40, 1 } };
        auto c = decodeCommand(f);
        auto* p = c ? std::get_if<Play>(&*c) : nullptr;
        CHECK(p && p->fromSeconds == 1.5 && p->loopStart == 0.0 && p->loopEnd == 4.0 && p->metronome);
        CHECK(c && encode(*c).payload == f.payload);
    }
    // A performance survives encode and decode.
    {
        LoadPerformance l;
        l.notes = { { 0.0, 60, 80 }, { 0.5, 60, 0 } };
        l.clicks = { { 0.0, true }, { 0.5, false } };
        auto back = decodeCommand(encode(Command { l }));
        auto* b = back ? std::get_if<LoadPerformance>(&*back) : nullptr;
        CHECK(b && b->notes.size() == 2 && b->notes[1].seconds == 0.5 && b->notes[1].velocity == 0);
        CHECK(b && b->clicks.size() == 2 && b->clicks[0].downbeat && !b->clicks[1].downbeat);
        CHECK(!decodeCommand(Frame { 6, { 0xFF, 0xFF, 0xFF, 0x0F } })); // count too large for the payload
    }
    // Every event survives encode and decode.
    {
        std::vector<Event> events = {
            Pong {}, DeviceList {}, DeviceList { { { "ASIO", "ASIO4ALL v2" }, { "Windows Audio", "H\xC3\xB6gtalare" } } },
            DeviceOpened { "ASIO", "RME", 48000, 128 }, TestToneStarted {}, Stopped {}, Error { 2, "Device not found" },
            Loaded { 24000 }, Playing { 48000 }, Position { 12.345, true },
        };
        for (auto& e : events) {
            auto back = decodeEvent(encode(e));
            CHECK(back.has_value());
            CHECK(back && back->index() == e.index());
            CHECK(back && encode(*back).payload == encode(e).payload);
        }
    }
    // Damaged payloads are refused.
    {
        CHECK(!decodeCommand(Frame { 99, {} }));
        CHECK(!decodeCommand(Frame { 1, { 0 } }));                 // trailing byte
        CHECK(!decodeCommand(Frame { 3, { 9, 0, 0, 0, 'A' } }));   // string longer than the payload
        CHECK(!decodeEvent(Frame { 2, { 0xFF, 0xFF, 0xFF, 0xFF } })); // absurd device count
    }
    // Framing over a stream, two frames back to back, then a clean end.
    {
        std::stringstream s;
        writeFrame(s, encode(Command { Ping {} }));
        writeFrame(s, encode(Event { Error { 3, "x" } }));
        Frame a, b, c;
        CHECK(readFrame(s, a) && a.tag == 1 && a.payload.empty());
        CHECK(readFrame(s, b) && b.tag == 6);
        CHECK(!readFrame(s, c));
    }
    if (failures == 0) std::printf("protocol self-test: all passed\n");
    return failures == 0 ? 0 : 1;
}
