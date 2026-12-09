//! Undo, redo and snapshots.

use crate::commands::Command;
use crate::edit::{Edit, EditError};
use crate::model::Project;

/// A named copy of the whole project, for the version overlay.
#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    pub name: String,
    /// Milliseconds since the Unix epoch. Passed in by the caller so the core stays pure.
    pub time_ms: i64,
    pub project: Project,
}

#[derive(Debug, Clone)]
struct Entry {
    label: String,
    edit: Edit,
}

/// The command history of one open project. Undo is unlimited.
#[derive(Debug, Default, Clone)]
pub struct History {
    undo: Vec<Entry>,
    redo: Vec<Entry>,
    pub snapshots: Vec<Snapshot>,
}

impl History {
    pub fn new() -> History {
        History::default()
    }

    /// Runs a command. A command that would change nothing is not recorded.
    pub fn execute(&mut self, project: &mut Project, command: &Command) -> Result<(), EditError> {
        let edit = command.build(project)?;
        self.apply(project, command.label(), edit)
    }

    /// Applies a prepared edit as one undo step.
    pub fn apply(
        &mut self,
        project: &mut Project,
        label: &str,
        edit: Edit,
    ) -> Result<(), EditError> {
        if edit.is_empty() {
            return Ok(());
        }
        let inverse = edit.apply(project)?;
        self.undo.push(Entry {
            label: label.to_string(),
            edit: inverse,
        });
        self.redo.clear();
        Ok(())
    }

    /// Undoes the last step and returns its label, or None if there is nothing to undo.
    pub fn undo(&mut self, project: &mut Project) -> Option<String> {
        let entry = self.undo.pop()?;
        let forward = entry
            .edit
            .apply(project)
            .expect("an undo step always applies to the state it was made from");
        self.redo.push(Entry {
            label: entry.label.clone(),
            edit: forward,
        });
        Some(entry.label)
    }

    /// Redoes the last undone step and returns its label.
    pub fn redo(&mut self, project: &mut Project) -> Option<String> {
        let entry = self.redo.pop()?;
        let inverse = entry
            .edit
            .apply(project)
            .expect("a redo step always applies to the state it was made from");
        self.undo.push(Entry {
            label: entry.label.clone(),
            edit: inverse,
        });
        Some(entry.label)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Label of the step that Undo would undo ("Undo Move notes").
    pub fn undo_label(&self) -> Option<&str> {
        self.undo.last().map(|e| e.label.as_str())
    }

    pub fn redo_label(&self) -> Option<&str> {
        self.redo.last().map(|e| e.label.as_str())
    }

    pub fn take_snapshot(&mut self, project: &Project, name: &str, time_ms: i64) {
        self.snapshots.push(Snapshot {
            name: name.to_string(),
            time_ms,
            project: project.clone(),
        });
    }

    /// Restores a snapshot as one undoable step. The current state is not lost.
    pub fn restore_snapshot(
        &mut self,
        project: &mut Project,
        index: usize,
    ) -> Result<(), EditError> {
        let snap = self
            .snapshots
            .get(index)
            .ok_or_else(|| EditError::Invalid(format!("no snapshot {index}")))?;
        let label = format!("Restore \u{201c}{}\u{201d}", snap.name);
        let edit = Edit::ReplaceAll(Box::new(snap.project.clone()));
        self.apply(project, &label, edit)
    }
}
