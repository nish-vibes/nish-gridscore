//! Payload encoding for each message.
//!
//! Little-endian fixed-size numbers; strings as a u32 byte length then UTF-8 bytes;
//! lists as a u32 count then the items. `engine/src/ipc/protocol.h` is the C++ twin of
//! this file, and the C++ self-test decodes the same byte vectors as the tests here.

use crate::{Command, DeviceInfo, Event, Frame};
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodeError {
    UnknownTag(u8),
    Truncated,
    BadUtf8,
    TrailingBytes,
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DecodeError::UnknownTag(t) => write!(f, "unknown message tag {t}"),
            DecodeError::Truncated => write!(f, "message ends early"),
            DecodeError::BadUtf8 => write!(f, "text is not valid UTF-8"),
            DecodeError::TrailingBytes => write!(f, "extra bytes after the message"),
        }
    }
}

impl std::error::Error for DecodeError {}

#[derive(Default)]
struct Writer(Vec<u8>);

impl Writer {
    fn u32(&mut self, v: u32) -> &mut Self {
        self.0.extend_from_slice(&v.to_le_bytes());
        self
    }
    fn f32(&mut self, v: f32) -> &mut Self {
        self.0.extend_from_slice(&v.to_le_bytes());
        self
    }
    fn str(&mut self, s: &str) -> &mut Self {
        self.u32(s.len() as u32);
        self.0.extend_from_slice(s.as_bytes());
        self
    }
}

struct Reader<'a> {
    b: &'a [u8],
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], DecodeError> {
        if self.b.len() < n {
            return Err(DecodeError::Truncated);
        }
        let (head, rest) = self.b.split_at(n);
        self.b = rest;
        Ok(head)
    }
    fn u32(&mut self) -> Result<u32, DecodeError> {
        Ok(u32::from_le_bytes(
            self.take(4)?.try_into().expect("4 bytes"),
        ))
    }
    fn f32(&mut self) -> Result<f32, DecodeError> {
        Ok(f32::from_le_bytes(
            self.take(4)?.try_into().expect("4 bytes"),
        ))
    }
    fn str(&mut self) -> Result<String, DecodeError> {
        let n = self.u32()? as usize;
        String::from_utf8(self.take(n)?.to_vec()).map_err(|_| DecodeError::BadUtf8)
    }
    fn end(&self) -> Result<(), DecodeError> {
        if self.b.is_empty() {
            Ok(())
        } else {
            Err(DecodeError::TrailingBytes)
        }
    }
}

impl Command {
    pub fn encode(&self) -> Frame {
        let mut w = Writer::default();
        match self {
            Command::Ping | Command::ListDevices | Command::Stop => {}
            Command::OpenDevice { driver, device } => {
                w.str(driver).str(device);
            }
            Command::PlayTestTone {
                frequency_hz,
                duration_ms,
            } => {
                w.f32(*frequency_hz).u32(*duration_ms);
            }
        }
        Frame {
            tag: self.tag(),
            payload: w.0,
        }
    }

    pub fn decode(frame: &Frame) -> Result<Command, DecodeError> {
        let mut r = Reader { b: &frame.payload };
        let c = match frame.tag {
            1 => Command::Ping,
            2 => Command::ListDevices,
            3 => Command::OpenDevice {
                driver: r.str()?,
                device: r.str()?,
            },
            4 => Command::PlayTestTone {
                frequency_hz: r.f32()?,
                duration_ms: r.u32()?,
            },
            5 => Command::Stop,
            t => return Err(DecodeError::UnknownTag(t)),
        };
        r.end()?;
        Ok(c)
    }
}

impl Event {
    pub fn encode(&self) -> Frame {
        let mut w = Writer::default();
        match self {
            Event::Pong { protocol } => {
                w.u32(*protocol);
            }
            Event::DeviceList { devices } => {
                w.u32(devices.len() as u32);
                for d in devices {
                    w.str(&d.driver).str(&d.name);
                }
            }
            Event::DeviceOpened {
                driver,
                device,
                sample_rate,
                buffer_size,
            } => {
                w.str(driver)
                    .str(device)
                    .u32(*sample_rate)
                    .u32(*buffer_size);
            }
            Event::TestToneStarted | Event::Stopped => {}
            Event::Error { code, message } => {
                w.u32(*code).str(message);
            }
        }
        Frame {
            tag: self.tag(),
            payload: w.0,
        }
    }

    pub fn decode(frame: &Frame) -> Result<Event, DecodeError> {
        let mut r = Reader { b: &frame.payload };
        let e = match frame.tag {
            1 => Event::Pong { protocol: r.u32()? },
            2 => {
                let n = r.u32()?;
                // Each item is at least 8 bytes; refuse counts the payload cannot hold.
                if n as usize > r.b.len() / 8 {
                    return Err(DecodeError::Truncated);
                }
                let mut devices = Vec::with_capacity(n as usize);
                for _ in 0..n {
                    devices.push(DeviceInfo {
                        driver: r.str()?,
                        name: r.str()?,
                    });
                }
                Event::DeviceList { devices }
            }
            3 => Event::DeviceOpened {
                driver: r.str()?,
                device: r.str()?,
                sample_rate: r.u32()?,
                buffer_size: r.u32()?,
            },
            4 => Event::TestToneStarted,
            5 => Event::Stopped,
            6 => Event::Error {
                code: r.u32()?,
                message: r.str()?,
            },
            t => return Err(DecodeError::UnknownTag(t)),
        };
        r.end()?;
        Ok(e)
    }
}

/// Byte vectors shared with the C++ self-test (`engine/src/ipc/self_test.cpp`).
/// If one changes here, change it there too.
/// `OpenDevice { driver: "ASIO", device: "RMEé" }`.
pub const GOLDEN_OPEN_DEVICE: &[u8] = &[
    4, 0, 0, 0, b'A', b'S', b'I', b'O', //
    5, 0, 0, 0, b'R', b'M', b'E', 0xC3, 0xA9, // "é" is two bytes in UTF-8
];

#[cfg(test)]
mod tests {
    use super::*;

    fn all_commands() -> Vec<Command> {
        vec![
            Command::Ping,
            Command::ListDevices,
            Command::OpenDevice {
                driver: "ASIO".into(),
                device: "Focusrite USB ASIO".into(),
            },
            Command::OpenDevice {
                driver: String::new(),
                device: String::new(),
            },
            Command::PlayTestTone {
                frequency_hz: 440.0,
                duration_ms: 1500,
            },
            Command::Stop,
        ]
    }

    fn all_events() -> Vec<Event> {
        vec![
            Event::Pong {
                protocol: crate::PROTOCOL_VERSION,
            },
            Event::DeviceList { devices: vec![] },
            Event::DeviceList {
                devices: vec![
                    DeviceInfo {
                        driver: "Windows Audio".into(),
                        name: "Högtalare (Realtek)".into(),
                    },
                    DeviceInfo {
                        driver: "ASIO".into(),
                        name: "ASIO4ALL v2".into(),
                    },
                ],
            },
            Event::DeviceOpened {
                driver: "ASIO".into(),
                device: "RME".into(),
                sample_rate: 48000,
                buffer_size: 128,
            },
            Event::TestToneStarted,
            Event::Stopped,
            Event::Error {
                code: 2,
                message: "Device not found".into(),
            },
        ]
    }

    #[test]
    fn commands_round_trip() {
        for c in all_commands() {
            assert_eq!(Command::decode(&c.encode()).unwrap(), c);
        }
    }

    #[test]
    fn events_round_trip() {
        for e in all_events() {
            assert_eq!(Event::decode(&e.encode()).unwrap(), e);
        }
    }

    #[test]
    fn exact_bytes() {
        let f = Command::PlayTestTone {
            frequency_hz: 440.0,
            duration_ms: 1000,
        }
        .encode();
        assert_eq!(f.tag, 4);
        assert_eq!(f.payload, [0x00, 0x00, 0xDC, 0x43, 0xE8, 0x03, 0x00, 0x00]);
        let f = Command::OpenDevice {
            driver: "ASIO".into(),
            device: "RMEé".into(),
        }
        .encode();
        assert_eq!(f.payload, GOLDEN_OPEN_DEVICE);
    }

    #[test]
    fn rejects_damaged_payloads() {
        let mut f = Command::OpenDevice {
            driver: "ASIO".into(),
            device: "X".into(),
        }
        .encode();
        f.payload.pop();
        assert_eq!(Command::decode(&f), Err(DecodeError::Truncated));
        let mut f = Command::Ping.encode();
        f.payload.push(0);
        assert_eq!(Command::decode(&f), Err(DecodeError::TrailingBytes));
        assert_eq!(
            Command::decode(&Frame {
                tag: 99,
                payload: vec![]
            }),
            Err(DecodeError::UnknownTag(99))
        );
        let bad_utf8 = Frame {
            tag: 3,
            payload: vec![1, 0, 0, 0, 0xFF, 0, 0, 0, 0],
        };
        assert_eq!(Command::decode(&bad_utf8), Err(DecodeError::BadUtf8));
        // A device count far larger than the payload must not allocate.
        let huge = Frame {
            tag: 2,
            payload: vec![0xFF, 0xFF, 0xFF, 0xFF],
        };
        assert_eq!(Event::decode(&huge), Err(DecodeError::Truncated));
    }
}
