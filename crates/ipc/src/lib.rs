//! Messages between the app (Rust core) and the audio engine sidecar (C++, JUCE).
//!
//! This crate is the single definition. The C++ side is generated from
//! `schema/engine.fbs`; the test `tags_match_schema` keeps the two in step.
//!
//! Wire format: a stream of frames over the sidecar's stdin and stdout. Each frame is a
//! 4-byte little-endian length, then one tag byte, then the payload (see [`codec`]).

pub mod client;
pub mod codec;

use std::io::{self, Read, Write};

/// Bumped on any change that an older sidecar cannot read.
pub const PROTOCOL_VERSION: u32 = 2;

/// Largest accepted frame body (tag + payload). Guards against a corrupt length.
pub const MAX_FRAME_BYTES: u32 = 8 << 20;

/// Messages from the app to the engine.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    Ping,
    ListDevices,
    OpenDevice {
        driver: String,
        device: String,
    },
    PlayTestTone {
        frequency_hz: f32,
        duration_ms: u32,
    },
    /// Stops the test tone and playback.
    Stop,
    /// Replaces the notes and metronome clicks the engine plays. Times are in seconds.
    LoadPerformance {
        notes: Vec<NoteEvent>,
        clicks: Vec<ClickEvent>,
    },
    /// Starts playback at a time. A loop is on when `loop_end` is after `loop_start`.
    Play {
        from_seconds: f64,
        loop_start: f64,
        loop_end: f64,
        metronome: bool,
    },
    GetPosition,
}

/// A note-on (velocity 1 to 127) or note-off (velocity 0) at a time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NoteEvent {
    pub seconds: f64,
    pub pitch: u8,
    pub velocity: u8,
}

/// A metronome click.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClickEvent {
    pub seconds: f64,
    pub downbeat: bool,
}

/// An audio output the engine can open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceInfo {
    /// Driver type as the engine names it: "ASIO", "Windows Audio", "Windows Audio (Exclusive Mode)".
    pub driver: String,
    pub name: String,
}

/// Messages from the engine to the app.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Pong { protocol: u32 },
    DeviceList { devices: Vec<DeviceInfo> },
    DeviceOpened { driver: String, device: String, sample_rate: u32, buffer_size: u32 },
    TestToneStarted,
    Stopped,
    Error { code: u32, message: String },
    Loaded { notes: u32 },
    Playing { sample_rate: u32 },
    Position { seconds: f64, playing: bool },
}

impl Command {
    pub const TAGS: [(&'static str, u8); 8] = [
        ("Ping", 1),
        ("ListDevices", 2),
        ("OpenDevice", 3),
        ("PlayTestTone", 4),
        ("Stop", 5),
        ("LoadPerformance", 6),
        ("Play", 7),
        ("GetPosition", 8),
    ];

    pub fn tag(&self) -> u8 {
        match self {
            Command::Ping => 1,
            Command::ListDevices => 2,
            Command::OpenDevice { .. } => 3,
            Command::PlayTestTone { .. } => 4,
            Command::Stop => 5,
            Command::LoadPerformance { .. } => 6,
            Command::Play { .. } => 7,
            Command::GetPosition => 8,
        }
    }
}

impl Event {
    pub const TAGS: [(&'static str, u8); 9] = [
        ("Pong", 1),
        ("DeviceList", 2),
        ("DeviceOpened", 3),
        ("TestToneStarted", 4),
        ("Stopped", 5),
        ("Error", 6),
        ("Loaded", 7),
        ("Playing", 8),
        ("Position", 9),
    ];

    pub fn tag(&self) -> u8 {
        match self {
            Event::Pong { .. } => 1,
            Event::DeviceList { .. } => 2,
            Event::DeviceOpened { .. } => 3,
            Event::TestToneStarted => 4,
            Event::Stopped => 5,
            Event::Error { .. } => 6,
            Event::Loaded { .. } => 7,
            Event::Playing { .. } => 8,
            Event::Position { .. } => 9,
        }
    }
}

/// One frame on the wire: a tag and its payload bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub tag: u8,
    pub payload: Vec<u8>,
}

/// Why a frame could not be read.
#[derive(Debug)]
pub enum FrameError {
    /// The stream ended cleanly between frames (the peer closed the pipe).
    Closed,
    /// The length was zero (no room for a tag) or above [`MAX_FRAME_BYTES`].
    BadLength(u32),
    Io(io::Error),
}

impl From<io::Error> for FrameError {
    fn from(e: io::Error) -> Self {
        FrameError::Io(e)
    }
}

pub fn write_frame<W: Write>(w: &mut W, frame: &Frame) -> io::Result<()> {
    let body = 1 + frame.payload.len();
    let len = u32::try_from(body)
        .ok()
        .filter(|l| *l <= MAX_FRAME_BYTES)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "frame too large"))?;
    w.write_all(&len.to_le_bytes())?;
    w.write_all(&[frame.tag])?;
    w.write_all(&frame.payload)
}

pub fn read_frame<R: Read>(r: &mut R) -> Result<Frame, FrameError> {
    let mut len_bytes = [0u8; 4];
    match r.read_exact(&mut len_bytes) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Err(FrameError::Closed),
        Err(e) => return Err(e.into()),
    }
    let len = u32::from_le_bytes(len_bytes);
    if len == 0 || len > MAX_FRAME_BYTES {
        return Err(FrameError::BadLength(len));
    }
    let mut body = vec![0u8; len as usize];
    r.read_exact(&mut body)?;
    let tag = body[0];
    body.remove(0);
    Ok(Frame { tag, payload: body })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn frame_round_trip() {
        let frame = Frame { tag: 4, payload: vec![1, 2, 3, 250] };
        let mut buf = Vec::new();
        write_frame(&mut buf, &frame).unwrap();
        assert_eq!(buf.len(), 4 + 1 + 4);
        assert_eq!(read_frame(&mut Cursor::new(buf)).unwrap(), frame);
    }

    #[test]
    fn empty_payload_round_trip() {
        let frame = Frame { tag: 1, payload: vec![] };
        let mut buf = Vec::new();
        write_frame(&mut buf, &frame).unwrap();
        assert_eq!(read_frame(&mut Cursor::new(buf)).unwrap(), frame);
    }

    #[test]
    fn two_frames_in_a_row() {
        let a = Frame { tag: 1, payload: vec![] };
        let b = Frame { tag: 5, payload: vec![9; 100] };
        let mut buf = Vec::new();
        write_frame(&mut buf, &a).unwrap();
        write_frame(&mut buf, &b).unwrap();
        let mut c = Cursor::new(buf);
        assert_eq!(read_frame(&mut c).unwrap(), a);
        assert_eq!(read_frame(&mut c).unwrap(), b);
        assert!(matches!(read_frame(&mut c), Err(FrameError::Closed)));
    }

    #[test]
    fn rejects_bad_lengths() {
        let zero = 0u32.to_le_bytes().to_vec();
        assert!(matches!(read_frame(&mut Cursor::new(zero)), Err(FrameError::BadLength(0))));
        let huge = (MAX_FRAME_BYTES + 1).to_le_bytes().to_vec();
        assert!(matches!(read_frame(&mut Cursor::new(huge)), Err(FrameError::BadLength(_))));
    }

    #[test]
    fn truncated_body_is_an_error_not_closed() {
        let mut buf = 10u32.to_le_bytes().to_vec();
        buf.extend([1, 2, 3]);
        assert!(matches!(read_frame(&mut Cursor::new(buf)), Err(FrameError::Io(_))));
    }

    #[test]
    fn write_refuses_oversized_payload() {
        let frame = Frame { tag: 1, payload: vec![0; MAX_FRAME_BYTES as usize] };
        assert!(write_frame(&mut Vec::new(), &frame).is_err());
    }

    #[test]
    fn tags_are_unique_and_match_variants() {
        let cmds = [
            Command::Ping,
            Command::ListDevices,
            Command::OpenDevice { driver: String::new(), device: String::new() },
            Command::PlayTestTone { frequency_hz: 440.0, duration_ms: 1000 },
            Command::Stop,
            Command::LoadPerformance { notes: vec![], clicks: vec![] },
            Command::Play { from_seconds: 0.0, loop_start: 0.0, loop_end: 0.0, metronome: false },
            Command::GetPosition,
        ];
        assert_eq!(cmds.len(), Command::TAGS.len());
        for (c, (_, tag)) in cmds.iter().zip(Command::TAGS) {
            assert_eq!(c.tag(), tag);
        }
        let events = [
            Event::Pong { protocol: PROTOCOL_VERSION },
            Event::DeviceList { devices: vec![] },
            Event::DeviceOpened { driver: String::new(), device: String::new(), sample_rate: 0, buffer_size: 0 },
            Event::TestToneStarted,
            Event::Stopped,
            Event::Error { code: 0, message: String::new() },
            Event::Loaded { notes: 0 },
            Event::Playing { sample_rate: 0 },
            Event::Position { seconds: 0.0, playing: false },
        ];
        assert_eq!(events.len(), Event::TAGS.len());
        for (e, (_, tag)) in events.iter().zip(Event::TAGS) {
            assert_eq!(e.tag(), tag);
        }
    }

    #[test]
    fn tags_match_schema() {
        let schema = include_str!("../schema/engine.fbs");
        let line = |prefix: &str| schema.lines().find(|l| l.starts_with(prefix)).unwrap().to_string();
        let cmd_line = line("enum CommandTag");
        for (name, tag) in Command::TAGS {
            assert!(cmd_line.contains(&format!("{name} = {tag}")), "{name} missing in schema");
        }
        let ev_line = line("enum EventTag");
        for (name, tag) in Event::TAGS {
            assert!(ev_line.contains(&format!("{name} = {tag}")), "{name} missing in schema");
        }
    }
}
