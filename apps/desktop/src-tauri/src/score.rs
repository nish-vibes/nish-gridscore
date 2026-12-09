//! The open score: thin Tauri wrappers around `session::Session`. Every command returns the
//! session's JSON reply (view, selection, step caret, undo labels, message).

use session::Session;
use std::path::PathBuf;
use std::sync::Mutex;
use tauri_plugin_dialog::DialogExt;

pub struct ScoreHandle {
    pub session: Mutex<Session>,
    pub path: Mutex<Option<PathBuf>>,
}

impl ScoreHandle {
    pub fn new(project: score_model::Project) -> ScoreHandle {
        ScoreHandle { session: Mutex::new(Session::new(project)), path: Mutex::new(None) }
    }

    fn with<T>(&self, f: impl FnOnce(&mut Session) -> T) -> T {
        let mut s = self.session.lock().unwrap_or_else(|p| p.into_inner());
        f(&mut s)
    }
}

pub fn example(name: &str) -> Result<score_model::Project, String> {
    match name {
        "sketch" => Ok(score_model::examples::canvas_sketch()),
        "stress" => Ok(score_model::examples::stress(1000)),
        "empty" => Ok(score_model::Project::new_piano("Untitled")),
        other => Err(format!("no example called {other}")),
    }
}

type Score<'a> = tauri::State<'a, ScoreHandle>;

#[tauri::command]
pub fn score_view(score: Score<'_>) -> String {
    score.with(|s| s.reply(&[], None))
}

#[tauri::command]
pub fn score_execute(score: Score<'_>, command: String, selection: Vec<u64>) -> String {
    score.with(|s| s.execute(&command, &selection))
}

#[tauri::command]
pub fn score_text(score: Score<'_>, line: String, selection: Vec<u64>, tick: i64) -> String {
    score.with(|s| s.text(&line, &selection, tick))
}

#[tauri::command]
pub fn score_undo(score: Score<'_>) -> String {
    score.with(|s| s.undo())
}

#[tauri::command]
pub fn score_redo(score: Score<'_>) -> String {
    score.with(|s| s.redo())
}

#[tauri::command]
pub fn score_step_start(score: Score<'_>, staff: u64, tick: i64) -> String {
    score.with(|s| s.step_start(staff, tick))
}

#[tauri::command]
pub fn score_step_key(score: Score<'_>, key: String) -> String {
    score.with(|s| s.step_key(&key))
}

#[tauri::command]
pub fn score_step_stop(score: Score<'_>) -> String {
    score.with(|s| s.step_stop())
}

#[tauri::command]
pub fn score_inspect(score: Score<'_>, id: u64) -> String {
    score.with(|s| s.inspect(id))
}

#[tauri::command]
pub fn score_open_example(score: Score<'_>, name: String) -> Result<String, String> {
    let project = example(&name)?;
    *score.path.lock().unwrap_or_else(|p| p.into_inner()) = None;
    Ok(score.with(|s| s.replace(project)))
}

const FILTER_NAME: &str = "NiSH GridScore project";
const EXTENSION: &str = "nishgrid";

/// Saves to the current file, or asks where when there is none (or `ask` is true).
#[tauri::command]
pub async fn score_save(app: tauri::AppHandle, score: Score<'_>, ask: bool) -> Result<Option<String>, String> {
    let current = score.path.lock().unwrap_or_else(|p| p.into_inner()).clone();
    let path = match current.filter(|_| !ask) {
        Some(p) => p,
        None => {
            let title = score.with(|s| s.project.title.clone());
            let picked = app
                .dialog()
                .file()
                .add_filter(FILTER_NAME, &[EXTENSION])
                .set_file_name(format!("{}.{EXTENSION}", if title.is_empty() { "Untitled" } else { &title }))
                .blocking_save_file();
            match picked {
                None => return Ok(None),
                Some(p) => p.into_path().map_err(|e| e.to_string())?,
            }
        }
    };
    let text = score.with(|s| s.save());
    std::fs::write(&path, text).map_err(|e| format!("could not save {}: {e}", path.display()))?;
    let name = path.file_name().map(|n| n.to_string_lossy().to_string());
    *score.path.lock().unwrap_or_else(|p| p.into_inner()) = Some(path);
    Ok(name)
}

/// Asks for a project file and opens it. Returns the reply, or None when cancelled.
#[tauri::command]
pub async fn score_open(app: tauri::AppHandle, score: Score<'_>) -> Result<Option<String>, String> {
    let picked = app.dialog().file().add_filter(FILTER_NAME, &[EXTENSION]).blocking_pick_file();
    let Some(picked) = picked else { return Ok(None) };
    let path = picked.into_path().map_err(|e| e.to_string())?;
    let text = std::fs::read_to_string(&path).map_err(|e| format!("could not read {}: {e}", path.display()))?;
    let reply = score.with(|s| s.open(&text))?;
    *score.path.lock().unwrap_or_else(|p| p.into_inner()) = Some(path);
    Ok(Some(reply))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn examples_lay_out() {
        for name in ["sketch", "empty", "stress"] {
            let handle = ScoreHandle::new(example(name).unwrap());
            assert!(handle.with(|s| s.reply(&[], None)).contains("\"tpq\": 960"), "{name}");
        }
        assert!(example("nope").is_err());
    }
}
