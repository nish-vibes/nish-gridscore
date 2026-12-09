//! The audio engine sidecar, as the UI sees it: Tauri commands over the ipc client.
//!
//! The engine runs as `gridscore-engine(.exe)` next to the app executable. It is started in the
//! background when the app opens and restarted by the client if it crashes or hangs.

use ipc::client::{process_spawner, Engine, EngineState, RestartPolicy};
use ipc::{Command, Event};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone)]
pub struct EngineHandle(pub Arc<Mutex<Engine>>);

impl EngineHandle {
    pub fn new() -> EngineHandle {
        let engine = Engine::new(
            process_spawner(engine_path()),
            Duration::from_secs(5),
            RestartPolicy::default(),
        );
        EngineHandle(Arc::new(Mutex::new(engine)))
    }

    fn with<T>(&self, f: impl FnOnce(&mut Engine) -> T) -> T {
        let mut guard = self
            .0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        f(&mut guard)
    }
}

impl Default for EngineHandle {
    fn default() -> Self {
        EngineHandle::new()
    }
}

/// Where the sidecar lives: next to the app's own executable.
pub fn engine_path() -> PathBuf {
    let name = if cfg!(windows) {
        "gridscore-engine.exe"
    } else {
        "gridscore-engine"
    };
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join(name)))
        .unwrap_or_else(|| PathBuf::from(name))
}

#[derive(Debug, Serialize, PartialEq)]
pub struct EngineStatus {
    /// "not-started", "running", "failed" or "stopped".
    pub state: &'static str,
    pub detail: Option<String>,
    pub starts: u32,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct Device {
    pub driver: String,
    pub name: String,
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Opened {
    pub driver: String,
    pub device: String,
    pub sample_rate: u32,
    pub buffer_size: u32,
}

pub fn status_of(engine: &Engine) -> EngineStatus {
    let (state, detail) = match engine.state() {
        EngineState::NotStarted => ("not-started", None),
        EngineState::Running => ("running", None),
        EngineState::Failed(why) => ("failed", Some(why.clone())),
        EngineState::Stopped => ("stopped", None),
    };
    EngineStatus {
        state,
        detail,
        starts: engine.starts,
    }
}

fn unexpected(e: Event) -> String {
    format!("unexpected reply from the audio engine: {e:?}")
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn engine_status(engine: tauri::State<'_, EngineHandle>) -> Result<EngineStatus, String> {
    let h = engine.inner().clone();
    blocking(move || h.with(|e| status_of(e))).await
}

/// Starts the engine if needed (also after it was marked failed) and returns its status.
#[tauri::command]
pub async fn engine_start(engine: tauri::State<'_, EngineHandle>) -> Result<EngineStatus, String> {
    let h = engine.inner().clone();
    blocking(move || {
        h.with(|e| {
            if matches!(e.state(), EngineState::Failed(_) | EngineState::Stopped) {
                e.reset();
            }
            let _ = e.start();
            status_of(e)
        })
    })
    .await
}

#[tauri::command]
pub async fn engine_list_devices(
    engine: tauri::State<'_, EngineHandle>,
) -> Result<Vec<Device>, String> {
    let h = engine.inner().clone();
    blocking(move || {
        h.with(|e| match e.request(&Command::ListDevices) {
            Ok(Event::DeviceList { devices }) => Ok(devices
                .into_iter()
                .map(|d| Device {
                    driver: d.driver,
                    name: d.name,
                })
                .collect()),
            Ok(other) => Err(unexpected(other)),
            Err(err) => Err(err.to_string()),
        })
    })
    .await?
}

#[tauri::command]
pub async fn engine_open_device(
    engine: tauri::State<'_, EngineHandle>,
    driver: String,
    device: String,
) -> Result<Opened, String> {
    let h = engine.inner().clone();
    blocking(move || {
        h.with(
            |e| match e.request(&Command::OpenDevice { driver, device }) {
                Ok(Event::DeviceOpened {
                    driver,
                    device,
                    sample_rate,
                    buffer_size,
                }) => Ok(Opened {
                    driver,
                    device,
                    sample_rate,
                    buffer_size,
                }),
                Ok(other) => Err(unexpected(other)),
                Err(err) => Err(err.to_string()),
            },
        )
    })
    .await?
}

#[tauri::command]
pub async fn engine_test_tone(
    engine: tauri::State<'_, EngineHandle>,
    frequency_hz: f32,
    duration_ms: u32,
) -> Result<(), String> {
    let h = engine.inner().clone();
    blocking(move || {
        h.with(|e| {
            match e.request(&Command::PlayTestTone {
                frequency_hz,
                duration_ms,
            }) {
                Ok(Event::TestToneStarted) => Ok(()),
                Ok(other) => Err(unexpected(other)),
                Err(err) => Err(err.to_string()),
            }
        })
    })
    .await?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_sits_next_to_the_app() {
        let p = engine_path();
        let name = p.file_name().unwrap().to_string_lossy().to_string();
        assert!(name.starts_with("gridscore-engine"));
        assert_eq!(p.parent(), std::env::current_exe().unwrap().parent());
    }

    #[test]
    fn status_before_start() {
        let h = EngineHandle::new();
        let s = h.with(|e| status_of(e));
        assert_eq!(
            s,
            EngineStatus {
                state: "not-started",
                detail: None,
                starts: 0
            }
        );
    }
}
