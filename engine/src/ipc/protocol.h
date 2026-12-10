// The engine's side of the message protocol. C++ twin of crates/ipc/src/lib.rs and codec.rs:
// keep the tags, field order and PROTOCOL_VERSION in step with the Rust side.
//
// Frame: u32 little-endian body length, then 1 tag byte, then the payload.
// Payload: little-endian u32/f32; strings as u32 byte length + UTF-8; lists as u32 count + items.
#pragma once

#include <cstdint>
#include <cstring>
#include <istream>
#include <optional>
#include <ostream>
#include <string>
#include <variant>
#include <vector>

namespace gridscore::ipc {

constexpr uint32_t PROTOCOL_VERSION = 2;
constexpr uint32_t MAX_FRAME_BYTES = 8u << 20;

struct Frame {
    uint8_t tag = 0;
    std::vector<uint8_t> payload;
};

// Commands (app to engine).
struct Ping {};
struct ListDevices {};
struct OpenDevice { std::string driver, device; };
struct PlayTestTone { float frequencyHz = 440.0f; uint32_t durationMs = 1000; };
struct Stop {};
struct NoteEvent { double seconds = 0; uint8_t pitch = 0, velocity = 0; }; // velocity 0 = note off
struct ClickEvent { double seconds = 0; bool downbeat = false; };
struct LoadPerformance { std::vector<NoteEvent> notes; std::vector<ClickEvent> clicks; };
struct Play { double fromSeconds = 0, loopStart = 0, loopEnd = 0; bool metronome = false; };
struct GetPosition {};
using Command = std::variant<Ping, ListDevices, OpenDevice, PlayTestTone, Stop, LoadPerformance, Play, GetPosition>;

// Events (engine to app).
struct DeviceInfo { std::string driver, name; };
struct Pong { uint32_t protocol = PROTOCOL_VERSION; };
struct DeviceList { std::vector<DeviceInfo> devices; };
struct DeviceOpened { std::string driver, device; uint32_t sampleRate = 0, bufferSize = 0; };
struct TestToneStarted {};
struct Stopped {};
struct Error { uint32_t code = 0; std::string message; };
struct Loaded { uint32_t notes = 0; };
struct Playing { uint32_t sampleRate = 0; };
struct Position { double seconds = 0; bool playing = false; };
using Event = std::variant<Pong, DeviceList, DeviceOpened, TestToneStarted, Stopped, Error, Loaded, Playing, Position>;

// Error codes sent in Error events.
enum ErrorCode : uint32_t {
    ErrBadMessage = 1,
    ErrDeviceNotFound = 2,
    ErrDeviceOpenFailed = 3,
    ErrNoDevice = 4,
};

// Writing.

class Writer {
public:
    std::vector<uint8_t> bytes;
    Writer& u32(uint32_t v) {
        for (int i = 0; i < 4; ++i) bytes.push_back(static_cast<uint8_t>(v >> (8 * i)));
        return *this;
    }
    Writer& f32(float v) {
        uint32_t bits;
        std::memcpy(&bits, &v, 4);
        return u32(bits);
    }
    Writer& f64(double v) {
        uint64_t bits;
        std::memcpy(&bits, &v, 8);
        for (int i = 0; i < 8; ++i) bytes.push_back(static_cast<uint8_t>(bits >> (8 * i)));
        return *this;
    }
    Writer& u8(uint8_t v) {
        bytes.push_back(v);
        return *this;
    }
    Writer& str(const std::string& s) {
        u32(static_cast<uint32_t>(s.size()));
        bytes.insert(bytes.end(), s.begin(), s.end());
        return *this;
    }
};

inline Frame encode(const Event& e) {
    Writer w;
    uint8_t tag = 0;
    if (auto* p = std::get_if<Pong>(&e)) { tag = 1; w.u32(p->protocol); }
    else if (auto* l = std::get_if<DeviceList>(&e)) {
        tag = 2;
        w.u32(static_cast<uint32_t>(l->devices.size()));
        for (auto& d : l->devices) w.str(d.driver).str(d.name);
    }
    else if (auto* o = std::get_if<DeviceOpened>(&e)) { tag = 3; w.str(o->driver).str(o->device).u32(o->sampleRate).u32(o->bufferSize); }
    else if (std::holds_alternative<TestToneStarted>(e)) { tag = 4; }
    else if (std::holds_alternative<Stopped>(e)) { tag = 5; }
    else if (auto* x = std::get_if<Error>(&e)) { tag = 6; w.u32(x->code).str(x->message); }
    else if (auto* l = std::get_if<Loaded>(&e)) { tag = 7; w.u32(l->notes); }
    else if (auto* p = std::get_if<Playing>(&e)) { tag = 8; w.u32(p->sampleRate); }
    else if (auto* q = std::get_if<Position>(&e)) { tag = 9; w.f64(q->seconds).u8(q->playing ? 1 : 0); }
    return Frame { tag, std::move(w.bytes) };
}

inline Frame encode(const Command& c) {
    Writer w;
    uint8_t tag = 0;
    if (std::holds_alternative<Ping>(c)) tag = 1;
    else if (std::holds_alternative<ListDevices>(c)) tag = 2;
    else if (auto* o = std::get_if<OpenDevice>(&c)) { tag = 3; w.str(o->driver).str(o->device); }
    else if (auto* t = std::get_if<PlayTestTone>(&c)) { tag = 4; w.f32(t->frequencyHz).u32(t->durationMs); }
    else if (std::holds_alternative<Stop>(c)) tag = 5;
    else if (auto* l = std::get_if<LoadPerformance>(&c)) {
        tag = 6;
        w.u32(static_cast<uint32_t>(l->notes.size()));
        for (auto& n : l->notes) w.f64(n.seconds).u8(n.pitch).u8(n.velocity);
        w.u32(static_cast<uint32_t>(l->clicks.size()));
        for (auto& k : l->clicks) w.f64(k.seconds).u8(k.downbeat ? 1 : 0);
    }
    else if (auto* p = std::get_if<Play>(&c)) { tag = 7; w.f64(p->fromSeconds).f64(p->loopStart).f64(p->loopEnd).u8(p->metronome ? 1 : 0); }
    else if (std::holds_alternative<GetPosition>(c)) tag = 8;
    return Frame { tag, std::move(w.bytes) };
}

// Reading.

class Reader {
public:
    explicit Reader(const std::vector<uint8_t>& b) : data(b) {}
    bool ok = true;
    uint32_t u32() {
        if (!need(4)) return 0;
        uint32_t v = 0;
        for (int i = 0; i < 4; ++i) v |= static_cast<uint32_t>(data[pos + i]) << (8 * i);
        pos += 4;
        return v;
    }
    float f32() {
        uint32_t bits = u32();
        float v;
        std::memcpy(&v, &bits, 4);
        return v;
    }
    double f64() {
        if (!need(8)) return 0;
        uint64_t bits = 0;
        for (int i = 0; i < 8; ++i) bits |= static_cast<uint64_t>(data[pos + i]) << (8 * i);
        pos += 8;
        double v;
        std::memcpy(&v, &bits, 8);
        return v;
    }
    uint8_t u8() {
        if (!need(1)) return 0;
        return data[pos++];
    }
    std::string str() {
        uint32_t n = u32();
        if (!need(n)) return {};
        std::string s(reinterpret_cast<const char*>(data.data() + pos), n);
        pos += n;
        return s;
    }
    bool atEnd() const { return pos == data.size(); }
    size_t remaining() const { return data.size() - pos; }

private:
    bool need(size_t n) {
        if (!ok || data.size() - pos < n) { ok = false; return false; }
        return true;
    }
    const std::vector<uint8_t>& data;
    size_t pos = 0;
};

inline std::optional<Command> decodeCommand(const Frame& f) {
    Reader r(f.payload);
    Command c;
    switch (f.tag) {
        case 1: c = Ping {}; break;
        case 2: c = ListDevices {}; break;
        case 3: { OpenDevice o; o.driver = r.str(); o.device = r.str(); c = o; break; }
        case 4: { PlayTestTone t; t.frequencyHz = r.f32(); t.durationMs = r.u32(); c = t; break; }
        case 5: c = Stop {}; break;
        case 6: {
            LoadPerformance l;
            uint32_t n = r.u32();
            if (n > r.remaining() / 10) return std::nullopt;
            l.notes.reserve(n);
            for (uint32_t i = 0; i < n; ++i) { NoteEvent e; e.seconds = r.f64(); e.pitch = r.u8(); e.velocity = r.u8(); l.notes.push_back(e); }
            uint32_t k = r.u32();
            if (k > r.remaining() / 9) return std::nullopt;
            l.clicks.reserve(k);
            for (uint32_t i = 0; i < k; ++i) { ClickEvent e; e.seconds = r.f64(); e.downbeat = r.u8() != 0; l.clicks.push_back(e); }
            c = std::move(l);
            break;
        }
        case 7: { Play p; p.fromSeconds = r.f64(); p.loopStart = r.f64(); p.loopEnd = r.f64(); p.metronome = r.u8() != 0; c = p; break; }
        case 8: c = GetPosition {}; break;
        default: return std::nullopt;
    }
    if (!r.ok || !r.atEnd()) return std::nullopt;
    return c;
}

inline std::optional<Event> decodeEvent(const Frame& f) {
    Reader r(f.payload);
    Event e;
    switch (f.tag) {
        case 1: e = Pong { r.u32() }; break;
        case 2: {
            DeviceList l;
            uint32_t n = r.u32();
            if (n > r.remaining() / 8) return std::nullopt;
            for (uint32_t i = 0; i < n; ++i) { DeviceInfo d; d.driver = r.str(); d.name = r.str(); l.devices.push_back(d); }
            e = l;
            break;
        }
        case 3: { DeviceOpened o; o.driver = r.str(); o.device = r.str(); o.sampleRate = r.u32(); o.bufferSize = r.u32(); e = o; break; }
        case 4: e = TestToneStarted {}; break;
        case 5: e = Stopped {}; break;
        case 6: { Error x; x.code = r.u32(); x.message = r.str(); e = x; break; }
        case 7: e = Loaded { r.u32() }; break;
        case 8: e = Playing { r.u32() }; break;
        case 9: { Position p; p.seconds = r.f64(); p.playing = r.u8() != 0; e = p; break; }
        default: return std::nullopt;
    }
    if (!r.ok || !r.atEnd()) return std::nullopt;
    return e;
}

// Framing over streams. Returns false at end of stream or on a damaged frame.

inline bool readFrame(std::istream& in, Frame& out) {
    uint8_t len[4];
    if (!in.read(reinterpret_cast<char*>(len), 4)) return false;
    uint32_t n = len[0] | (len[1] << 8) | (len[2] << 16) | (static_cast<uint32_t>(len[3]) << 24);
    if (n == 0 || n > MAX_FRAME_BYTES) return false;
    std::vector<uint8_t> body(n);
    if (!in.read(reinterpret_cast<char*>(body.data()), n)) return false;
    out.tag = body[0];
    out.payload.assign(body.begin() + 1, body.end());
    return true;
}

inline bool writeFrame(std::ostream& out, const Frame& f) {
    uint32_t n = static_cast<uint32_t>(f.payload.size() + 1);
    uint8_t len[4] = { uint8_t(n), uint8_t(n >> 8), uint8_t(n >> 16), uint8_t(n >> 24) };
    out.write(reinterpret_cast<const char*>(len), 4);
    out.put(static_cast<char>(f.tag));
    out.write(reinterpret_cast<const char*>(f.payload.data()), static_cast<std::streamsize>(f.payload.size()));
    out.flush();
    return static_cast<bool>(out);
}

} // namespace gridscore::ipc
