use serde::Serialize;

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
        .invoke_handler(tauri::generate_handler![app_info])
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
