//! The score model: entities, commands with undo, snapshots and the `.nishgrid` file.
//!
//! One model, measured in ticks, is the single source of truth. The notation, the MIDI
//! overlay and the MIDI output are all computed from it.

pub mod command_json;
pub mod commands;
pub mod edit;
pub mod examples;
pub mod file;
pub mod history;
pub mod json;
pub mod model;
pub mod resolve;
pub mod step_input;
pub mod text_command;

pub use commands::Command;
pub use edit::{Edit, EditError};
pub use file::{load, save, Document, LoadError};
pub use history::{History, Snapshot};
pub use model::*;
