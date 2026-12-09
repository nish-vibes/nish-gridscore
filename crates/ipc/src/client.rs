//! The app's side of the engine link: starts the sidecar, sends commands, and restarts it
//! if it crashes or stops answering.
//!
//! Requests are answered in order: each command gets the next event as its reply.

use crate::{read_frame, write_frame, Command, Event, FrameError, PROTOCOL_VERSION};
use std::collections::VecDeque;
use std::fmt;
use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

/// A running engine process, as far as the client needs to control it.
pub trait EngineProcess: Send {
    /// Ends the process (it is also asked to exit by closing its input).
    fn kill(&mut self);
}

/// A freshly started engine: where to write commands, where to read events, and the process.
pub struct Spawned {
    pub input: Box<dyn Write + Send>,
    pub output: Box<dyn Read + Send>,
    pub process: Box<dyn EngineProcess>,
}

pub type Spawner = Box<dyn FnMut() -> io::Result<Spawned> + Send>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineState {
    NotStarted,
    Running,
    /// Gave up after too many restarts. `reset` allows new attempts.
    Failed(String),
    Stopped,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineError {
    /// The engine could not be started.
    Spawn(String),
    /// The engine speaks another protocol version (app and engine are from different builds).
    ProtocolMismatch { engine: u32, app: u32 },
    /// No reply in time.
    Timeout,
    /// The engine closed the connection or sent something unreadable.
    Lost(String),
    /// Restarted too often; the engine is marked failed.
    GaveUp(String),
    /// The engine answered with an error.
    Engine { code: u32, message: String },
}

impl fmt::Display for EngineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EngineError::Spawn(why) => write!(f, "could not start the audio engine: {why}"),
            EngineError::ProtocolMismatch { engine, app } => {
                write!(
                    f,
                    "the audio engine is from another build (protocol {engine}, app expects {app})"
                )
            }
            EngineError::Timeout => write!(f, "the audio engine did not answer in time"),
            EngineError::Lost(why) => write!(f, "lost the audio engine: {why}"),
            EngineError::GaveUp(why) => {
                write!(f, "the audio engine keeps failing and was stopped: {why}")
            }
            EngineError::Engine { code, message } => {
                write!(f, "audio engine error {code}: {message}")
            }
        }
    }
}

impl std::error::Error for EngineError {}

/// How often the engine may be restarted before the client gives up.
#[derive(Debug, Clone, Copy)]
pub struct RestartPolicy {
    pub max_restarts: usize,
    pub window: Duration,
}

impl Default for RestartPolicy {
    fn default() -> Self {
        RestartPolicy {
            max_restarts: 3,
            window: Duration::from_secs(60),
        }
    }
}

struct Connection {
    input: Box<dyn Write + Send>,
    events: Receiver<Result<Event, String>>,
    process: Box<dyn EngineProcess>,
}

pub struct Engine {
    spawner: Spawner,
    conn: Option<Connection>,
    state: EngineState,
    timeout: Duration,
    policy: RestartPolicy,
    restarts: VecDeque<Instant>,
    /// How many times the engine has been (re)started, for the status bar and tests.
    pub starts: u32,
}

impl Engine {
    pub fn new(spawner: Spawner, timeout: Duration, policy: RestartPolicy) -> Engine {
        Engine {
            spawner,
            conn: None,
            state: EngineState::NotStarted,
            timeout,
            policy,
            restarts: VecDeque::new(),
            starts: 0,
        }
    }

    pub fn state(&self) -> &EngineState {
        &self.state
    }

    /// Starts the engine (if it is not running) and checks that it speaks our protocol.
    pub fn start(&mut self) -> Result<(), EngineError> {
        if self.conn.is_some() {
            return Ok(());
        }
        if let EngineState::Failed(why) = &self.state {
            return Err(EngineError::GaveUp(why.clone()));
        }
        let spawned = (self.spawner)().map_err(|e| EngineError::Spawn(e.to_string()))?;
        self.starts += 1;
        let (tx, rx) = mpsc::channel();
        let mut output = spawned.output;
        thread::spawn(move || loop {
            let item = match read_frame(&mut output) {
                Ok(frame) => Event::decode(&frame).map_err(|e| e.to_string()),
                Err(FrameError::Closed) => Err("the engine closed its output".to_string()),
                Err(FrameError::BadLength(n)) => Err(format!("bad frame length {n}")),
                Err(FrameError::Io(e)) => Err(e.to_string()),
            };
            let stop = item.is_err();
            if tx.send(item).is_err() || stop {
                return;
            }
        });
        self.conn = Some(Connection {
            input: spawned.input,
            events: rx,
            process: spawned.process,
        });
        match self.exchange(&Command::Ping) {
            Ok(Event::Pong { protocol }) if protocol == PROTOCOL_VERSION => {
                self.state = EngineState::Running;
                Ok(())
            }
            Ok(Event::Pong { protocol }) => {
                self.drop_connection();
                let err = EngineError::ProtocolMismatch {
                    engine: protocol,
                    app: PROTOCOL_VERSION,
                };
                self.state = EngineState::Failed(err.to_string());
                Err(err)
            }
            Ok(other) => {
                self.drop_connection();
                Err(EngineError::Lost(format!("expected Pong, got {other:?}")))
            }
            Err(e) => {
                self.drop_connection();
                Err(e)
            }
        }
    }

    /// Sends a command and returns the engine's reply. If the engine has died, it is restarted
    /// (within the restart policy) and the command is sent once more.
    pub fn request(&mut self, command: &Command) -> Result<Event, EngineError> {
        if self.conn.is_none() {
            // Every start after the first counts against the restart policy.
            if self.starts == 0 {
                self.start()?;
            } else {
                self.restart()?;
            }
        }
        match self.exchange(command) {
            Ok(Event::Error { code, message }) => Err(EngineError::Engine { code, message }),
            Ok(event) => Ok(event),
            Err(EngineError::Timeout) | Err(EngineError::Lost(_)) => {
                self.drop_connection();
                self.restart()?;
                match self.exchange(command) {
                    Ok(Event::Error { code, message }) => {
                        Err(EngineError::Engine { code, message })
                    }
                    Ok(event) => Ok(event),
                    Err(e) => {
                        self.drop_connection();
                        Err(e)
                    }
                }
            }
            Err(e) => Err(e),
        }
    }

    fn restart(&mut self) -> Result<(), EngineError> {
        let now = Instant::now();
        while self
            .restarts
            .front()
            .is_some_and(|t| now.duration_since(*t) > self.policy.window)
        {
            self.restarts.pop_front();
        }
        if self.restarts.len() >= self.policy.max_restarts {
            let why = format!(
                "{} restarts within {} s",
                self.restarts.len(),
                self.policy.window.as_secs()
            );
            self.state = EngineState::Failed(why.clone());
            return Err(EngineError::GaveUp(why));
        }
        self.restarts.push_back(now);
        self.start()
    }

    fn exchange(&mut self, command: &Command) -> Result<Event, EngineError> {
        let conn = self
            .conn
            .as_mut()
            .ok_or_else(|| EngineError::Lost("not connected".into()))?;
        write_frame(&mut conn.input, &command.encode())
            .and_then(|_| conn.input.flush())
            .map_err(|e| EngineError::Lost(e.to_string()))?;
        match conn.events.recv_timeout(self.timeout) {
            Ok(Ok(event)) => Ok(event),
            Ok(Err(why)) => Err(EngineError::Lost(why)),
            Err(RecvTimeoutError::Timeout) => Err(EngineError::Timeout),
            Err(RecvTimeoutError::Disconnected) => {
                Err(EngineError::Lost("the engine stopped".into()))
            }
        }
    }

    fn drop_connection(&mut self) {
        if let Some(mut conn) = self.conn.take() {
            conn.process.kill();
        }
    }

    /// Allows new start attempts after the engine was marked failed.
    pub fn reset(&mut self) {
        self.drop_connection();
        self.restarts.clear();
        self.state = EngineState::NotStarted;
    }

    /// Stops the engine: closing its input asks it to exit, then the process is ended.
    pub fn shutdown(&mut self) {
        self.drop_connection();
        self.state = EngineState::Stopped;
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.drop_connection();
    }
}

struct ChildProcess(std::process::Child);

impl EngineProcess for ChildProcess {
    fn kill(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Starts the real engine executable with its stdin and stdout piped to the app.
pub fn process_spawner(path: PathBuf) -> Spawner {
    Box::new(move || {
        let mut cmd = std::process::Command::new(&path);
        cmd.stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = cmd.spawn()?;
        let input = child.stdin.take().expect("piped stdin");
        let output = child.stdout.take().expect("piped stdout");
        Ok(Spawned {
            input: Box::new(input),
            output: Box::new(output),
            process: Box::new(ChildProcess(child)),
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DeviceInfo;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::Arc;

    #[derive(Clone, Copy)]
    enum Behaviour {
        Normal,
        /// Exits after answering this many commands (counting the Ping).
        CrashAfter(u32),
        WrongProtocol,
        Silent,
        /// Answers this many commands, then keeps reading but never answers again.
        HangAfter(u32),
    }

    struct FakeProcess;
    impl EngineProcess for FakeProcess {
        fn kill(&mut self) {}
    }

    /// A spawner whose engine is a thread in this process, talking over real pipes.
    fn fake(behaviours: Vec<Behaviour>, spawns: Arc<AtomicU32>) -> Spawner {
        Box::new(move || {
            let n = spawns.fetch_add(1, Ordering::SeqCst) as usize;
            let behaviour = *behaviours.get(n).or(behaviours.last()).unwrap();
            let (cmd_r, cmd_w) = io::pipe()?;
            let (ev_r, ev_w) = io::pipe()?;
            thread::spawn(move || {
                let (mut r, mut w) = (cmd_r, ev_w);
                let mut answered = 0;
                while let Ok(frame) = read_frame(&mut r) {
                    if let Behaviour::CrashAfter(k) = behaviour {
                        if answered >= k {
                            return;
                        }
                    }
                    if matches!(behaviour, Behaviour::Silent) {
                        continue;
                    }
                    if let Behaviour::HangAfter(k) = behaviour {
                        if answered >= k {
                            continue;
                        }
                    }
                    let reply = match Command::decode(&frame).unwrap() {
                        Command::Ping => Event::Pong {
                            protocol: if matches!(behaviour, Behaviour::WrongProtocol) {
                                999
                            } else {
                                PROTOCOL_VERSION
                            },
                        },
                        Command::ListDevices => Event::DeviceList {
                            devices: vec![DeviceInfo {
                                driver: "Windows Audio".into(),
                                name: "Speakers".into(),
                            }],
                        },
                        Command::OpenDevice { device, .. } if device == "missing" => Event::Error {
                            code: 2,
                            message: "Device not found".into(),
                        },
                        Command::OpenDevice { driver, device } => Event::DeviceOpened {
                            driver,
                            device,
                            sample_rate: 48000,
                            buffer_size: 128,
                        },
                        Command::PlayTestTone { .. } => Event::TestToneStarted,
                        Command::Stop => Event::Stopped,
                    };
                    write_frame(&mut w, &reply.encode()).unwrap();
                    answered += 1;
                }
            });
            Ok(Spawned {
                input: Box::new(cmd_w),
                output: Box::new(ev_r),
                process: Box::new(FakeProcess),
            })
        })
    }

    fn engine(behaviours: Vec<Behaviour>) -> (Engine, Arc<AtomicU32>) {
        let spawns = Arc::new(AtomicU32::new(0));
        let e = Engine::new(
            fake(behaviours, spawns.clone()),
            Duration::from_millis(300),
            RestartPolicy::default(),
        );
        (e, spawns)
    }

    #[test]
    fn starts_and_answers() {
        let (mut e, _) = engine(vec![Behaviour::Normal]);
        e.start().unwrap();
        assert_eq!(*e.state(), EngineState::Running);
        match e.request(&Command::ListDevices).unwrap() {
            Event::DeviceList { devices } => assert_eq!(devices[0].name, "Speakers"),
            other => panic!("{other:?}"),
        }
        assert_eq!(
            e.request(&Command::PlayTestTone {
                frequency_hz: 440.0,
                duration_ms: 500
            })
            .unwrap(),
            Event::TestToneStarted
        );
    }

    #[test]
    fn engine_errors_come_back_as_errors() {
        let (mut e, _) = engine(vec![Behaviour::Normal]);
        let err = e
            .request(&Command::OpenDevice {
                driver: "ASIO".into(),
                device: "missing".into(),
            })
            .unwrap_err();
        assert_eq!(
            err,
            EngineError::Engine {
                code: 2,
                message: "Device not found".into()
            }
        );
        assert_eq!(*e.state(), EngineState::Running);
    }

    #[test]
    fn restarts_after_a_crash_and_retries_the_command() {
        // The first engine answers the Ping and one command, then dies.
        let (mut e, spawns) = engine(vec![Behaviour::CrashAfter(2), Behaviour::Normal]);
        e.request(&Command::ListDevices).unwrap();
        assert_eq!(
            e.request(&Command::PlayTestTone {
                frequency_hz: 440.0,
                duration_ms: 100
            })
            .unwrap(),
            Event::TestToneStarted
        );
        assert_eq!(spawns.load(Ordering::SeqCst), 2);
        assert_eq!(e.starts, 2);
        assert_eq!(*e.state(), EngineState::Running);
    }

    #[test]
    fn restarts_after_a_hang() {
        // The first engine answers the Ping, then hangs.
        let (mut e, spawns) = engine(vec![Behaviour::HangAfter(1), Behaviour::Normal]);
        assert_eq!(e.request(&Command::Stop).unwrap(), Event::Stopped);
        assert_eq!(spawns.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn a_silent_engine_times_out() {
        let (mut e, _) = engine(vec![Behaviour::Silent]);
        assert_eq!(e.start(), Err(EngineError::Timeout));
    }

    #[test]
    fn gives_up_after_too_many_restarts() {
        // Every engine dies right after the Ping.
        let (mut e, spawns) = engine(vec![Behaviour::CrashAfter(1)]);
        let mut last = Ok(Event::Stopped);
        for _ in 0..10 {
            last = e.request(&Command::ListDevices);
            if matches!(last, Err(EngineError::GaveUp(_))) {
                break;
            }
        }
        assert!(matches!(last, Err(EngineError::GaveUp(_))), "{last:?}");
        assert!(matches!(e.state(), EngineState::Failed(_)));
        // 1 first start + at most 3 restarts.
        assert!(spawns.load(Ordering::SeqCst) <= 4);
        // Further requests fail fast until reset.
        assert!(matches!(
            e.request(&Command::Ping),
            Err(EngineError::GaveUp(_))
        ));
        e.reset();
        assert_eq!(*e.state(), EngineState::NotStarted);
    }

    #[test]
    fn refuses_an_engine_from_another_build() {
        let (mut e, _) = engine(vec![Behaviour::WrongProtocol]);
        assert_eq!(
            e.start(),
            Err(EngineError::ProtocolMismatch {
                engine: 999,
                app: PROTOCOL_VERSION
            })
        );
        assert!(matches!(e.state(), EngineState::Failed(_)));
    }

    #[test]
    fn missing_executable_is_a_spawn_error() {
        let mut e = Engine::new(
            process_spawner(PathBuf::from("/definitely/not/here/gridscore-engine")),
            Duration::from_millis(200),
            RestartPolicy::default(),
        );
        assert!(matches!(e.start(), Err(EngineError::Spawn(_))));
    }

    #[test]
    fn shutdown_stops() {
        let (mut e, _) = engine(vec![Behaviour::Normal]);
        e.start().unwrap();
        e.shutdown();
        assert_eq!(*e.state(), EngineState::Stopped);
    }
}
