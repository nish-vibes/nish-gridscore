//! The open score, held in the Rust core. The UI asks for a laid-out view and sends commands.

use score_model::{History, Project};
use std::sync::Mutex;

pub struct ScoreState {
    pub project: Project,
    pub history: History,
}

pub struct ScoreHandle(pub Mutex<ScoreState>);

impl ScoreHandle {
    pub fn new(project: Project) -> ScoreHandle {
        ScoreHandle(Mutex::new(ScoreState {
            project,
            history: History::new(),
        }))
    }
}

/// Bars shown even when the score is shorter, so there is room to write.
const MIN_MEASURES: usize = 16;

pub fn view_json(project: &Project) -> String {
    layout_prop::layout(project, MIN_MEASURES)
        .to_json()
        .to_pretty()
}

pub fn example(name: &str) -> Result<Project, String> {
    match name {
        "sketch" => Ok(score_model::examples::canvas_sketch()),
        "stress" => Ok(score_model::examples::stress(1000)),
        "empty" => Ok(Project::new_piano("Untitled")),
        other => Err(format!("no example called {other}")),
    }
}

/// The laid-out score as JSON (see crates/layout-prop for the fields).
#[tauri::command]
pub fn score_view(score: tauri::State<'_, ScoreHandle>) -> String {
    let s = score.0.lock().unwrap_or_else(|p| p.into_inner());
    view_json(&s.project)
}

/// Replaces the open score with an example and returns its view.
#[tauri::command]
pub fn score_open_example(
    score: tauri::State<'_, ScoreHandle>,
    name: String,
) -> Result<String, String> {
    let project = example(&name)?;
    let mut s = score.0.lock().unwrap_or_else(|p| p.into_inner());
    s.project = project;
    s.history = History::new();
    Ok(view_json(&s.project))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn examples_lay_out() {
        for name in ["sketch", "empty", "stress"] {
            let json = view_json(&example(name).unwrap());
            assert!(json.contains("\"tpq\": 960"), "{name}");
        }
        assert!(example("nope").is_err());
    }
}
