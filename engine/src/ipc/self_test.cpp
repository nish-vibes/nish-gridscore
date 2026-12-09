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
    // Every event survives encode and decode.
    {
        std::vector<Event> events = {
            Pong {}, DeviceList {}, DeviceList { { { "ASIO", "ASIO4ALL v2" }, { "Windows Audio", "H\xC3\xB6gtalare" } } },
            DeviceOpened { "ASIO", "RME", 48000, 128 }, TestToneStarted {}, Stopped {}, Error { 2, "Device not found" },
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
