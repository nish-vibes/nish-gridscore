mod engine;
mod playback;
mod score;

use serde::Serialize;
use tauri::Manager;

/// What the UI shows in the status bar.
#[derive(Debug, Serialize, PartialEq)]
pub struct AppInfo {
    pub version: &'static str,
    pub protocol: u32,
}

pub fn app_info_value() -> AppInfo {
    AppInfo { version: env!("CARGO_PKG_VERSION"), protocol: ipc::PROTOCOL_VERSION }
}

#[tauri::command]
fn app_info() -> AppInfo {
    app_info_value()
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(engine::EngineHandle::new())
        .manage(score::ScoreHandle::new(score_model::examples::canvas_sketch()))
        .setup(|app| {
            // Start the audio engine in the background so the window opens at once.
            let handle = app.state::<engine::EngineHandle>().inner().clone();
            std::thread::spawn(move || {
                let mut e = handle.0.lock().unwrap_or_else(|p| p.into_inner());
                let _ = e.start();
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            app_info,
            engine::engine_status,
            engine::engine_start,
            engine::engine_list_devices,
            engine::engine_open_device,
            engine::engine_test_tone,
            score::score_view,
            score::score_execute,
            score::score_text,
            score::score_undo,
            score::score_redo,
            score::score_step_start,
            score::score_step_key,
            score::score_step_stop,
            score::score_inspect,
            score::score_open_example,
            score::score_save,
            score::score_open,
            playback::play_start,
            playback::play_stop,
            playback::play_position,
        ])
        .run(tauri::generate_context!())
        .expect("error while running NiSH GridScore");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_info_reports_crate_version_and_protocol() {
        let info = app_info_value();
        assert_eq!(info.version, "0.0.1");
        assert_eq!(info.protocol, ipc::PROTOCOL_VERSION);
    }
}
