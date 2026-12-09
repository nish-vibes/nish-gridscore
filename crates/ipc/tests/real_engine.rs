//! Talks to the real C++ engine through the Rust client.
//! Runs only when GRIDSCORE_ENGINE points at a built `gridscore-engine` executable
//! (CI sets it after the CMake build); otherwise it is skipped.

use ipc::client::{process_spawner, Engine, EngineError, EngineState, RestartPolicy};
use ipc::{Command, Event};
use std::path::PathBuf;
use std::time::Duration;

fn engine_path() -> Option<PathBuf> {
    std::env::var_os("GRIDSCORE_ENGINE").map(PathBuf::from)
}

#[test]
fn real_engine_round_trip() {
    let Some(path) = engine_path() else {
        eprintln!("GRIDSCORE_ENGINE not set: skipping the real engine test");
        return;
    };
    let mut e = Engine::new(
        process_spawner(path),
        Duration::from_secs(10),
        RestartPolicy::default(),
    );
    e.start()
        .expect("engine starts and answers Ping with our protocol");
    assert_eq!(*e.state(), EngineState::Running);

    match e.request(&Command::ListDevices).unwrap() {
        Event::DeviceList { devices } => {
            for d in &devices {
                eprintln!("device: {}: {}", d.driver, d.name);
            }
        }
        other => panic!("expected a device list, got {other:?}"),
    }

    let err = e
        .request(&Command::OpenDevice {
            driver: "No Such Driver".into(),
            device: String::new(),
        })
        .unwrap_err();
    assert!(
        matches!(err, EngineError::Engine { code: 2, .. }),
        "{err:?}"
    );

    assert_eq!(e.request(&Command::Stop).unwrap(), Event::Stopped);
    assert_eq!(e.starts, 1, "the engine must not have been restarted");
    e.shutdown();
}

#[test]
fn real_engine_exits_when_the_app_goes_away() {
    let Some(path) = engine_path() else { return };
    let mut child = std::process::Command::new(path)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdin.take()); // like the app quitting
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            assert!(status.success(), "engine exited with {status}");
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "engine did not exit after its input closed"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}
