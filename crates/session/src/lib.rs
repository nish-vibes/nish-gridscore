//! The open document as the UI talks to it.
//!
//! Every call returns a reply as JSON: the laid-out view, what to select, the step-input caret,
//! and the undo and redo labels. The Tauri commands are thin wrappers around these calls.

use score_model::command_json::command_from_json;
use score_model::json::{int, obj, parse, string, Value};
use score_model::resolve::{explain, resolve_note};
use score_model::step_input::{StepInput, StepKey};
use score_model::text_command::{parse_text_command, TextContext};
use score_model::{Command, History, Id, Project, Tick, TICKS_PER_QUARTER};

/// What the audio engine needs to play the score from a point.
#[derive(Debug, Clone, PartialEq)]
pub struct PlaybackPlan {
    /// (seconds, pitch, velocity); velocity 0 is a note-off.
    pub notes: Vec<(f64, u8, u8)>,
    /// (seconds, downbeat)
    pub clicks: Vec<(f64, bool)>,
    pub from_seconds: f64,
    /// Loop start and end in seconds, when looping.
    pub loop_seconds: Option<(f64, f64)>,
}

/// Bars shown even when the score is shorter, so there is room to write.
pub const MIN_MEASURES: usize = 16;

pub struct Session {
    pub project: Project,
    pub history: History,
    pub step: Option<StepInput>,
    /// Duration and dot of the last step input, so they carry over to the next.
    step_duration: (Tick, bool),
    /// The project as it was last saved or opened, to tell whether there are unsaved changes.
    saved: Project,
}

impl Session {
    pub fn new(project: Project) -> Session {
        Session {
            saved: project.clone(),
            project,
            history: History::new(),
            step: None,
            step_duration: (TICKS_PER_QUARTER, false),
        }
    }

    pub fn dirty(&self) -> bool {
        self.project != self.saved
    }

    /// The reply the UI gets after every call.
    pub fn reply(&self, select: &[Id], message: Option<&str>) -> String {
        let view = layout_prop::layout(&self.project, MIN_MEASURES).to_json();
        let step = match &self.step {
            None => Value::Null,
            Some(s) => obj(vec![
                ("staff", int(s.staff as i64)),
                ("caret", int(s.caret)),
                ("len", int(s.note_len())),
                ("dotted", Value::Bool(s.dotted)),
                ("accidental", s.accidental.map(|a| string(a.code())).unwrap_or(Value::Null)),
            ]),
        };
        obj(vec![
            ("view", view),
            ("select", Value::Array(select.iter().map(|id| int(*id as i64)).collect())),
            ("step", step),
            ("undo", self.history.undo_label().map(string).unwrap_or(Value::Null)),
            ("redo", self.history.redo_label().map(string).unwrap_or(Value::Null)),
            ("dirty", Value::Bool(self.dirty())),
            ("message", message.map(string).unwrap_or(Value::Null)),
        ])
        .to_pretty()
    }

    /// What to select after a command: the notes it touched, or the note it added.
    fn after(command: &Command, added: Id, selection: &[Id]) -> Vec<Id> {
        match command {
            Command::AddNote { .. } => vec![added],
            Command::DeleteNotes { .. } => vec![],
            Command::MoveRows { ids, .. }
            | Command::MoveOctaves { ids, .. }
            | Command::MoveSemitones { ids, .. }
            | Command::MoveTime { ids, .. }
            | Command::SetLength { ids, .. }
            | Command::ChangeLength { ids, .. }
            | Command::SetVelocity { ids, .. }
            | Command::SetAccidental { ids, .. }
            | Command::Respell { ids }
            | Command::SetTie { ids, .. }
            | Command::SetCourtesy { ids, .. }
            | Command::MoveToStaff { ids, .. } => ids.clone(),
            Command::Batch(list) => list.last().map(|c| Self::after(c, added, selection)).unwrap_or_default(),
            _ => selection.to_vec(),
        }
    }

    fn run(&mut self, command: Command, selection: &[Id]) -> String {
        let added = self.project.next_id;
        match self.history.execute(&mut self.project, &command) {
            Ok(()) => self.reply(&Self::after(&command, added, selection), None),
            Err(e) => self.reply(selection, Some(&e.to_string())),
        }
    }

    /// Runs a command sent as JSON (see `score_model::command_json`).
    pub fn execute(&mut self, command_json: &str, selection: &[Id]) -> String {
        match parse(command_json).map_err(|e| e.to_string()).and_then(|v| command_from_json(&v)) {
            Ok(command) => self.run(command, selection),
            Err(e) => self.reply(selection, Some(&e)),
        }
    }

    /// Runs a typed palette command, such as "key Eb".
    pub fn text(&mut self, line: &str, selection: &[Id], tick: Tick) -> String {
        let starts = self.project.measure_starts(tick);
        let measure = pitch_resolver::measure_index(&starts, tick) as u32;
        let ctx = TextContext { selection: selection.to_vec(), measure, tick };
        match parse_text_command(line, &ctx) {
            Ok(command) => self.run(command, selection),
            Err(e) => self.reply(selection, Some(&e)),
        }
    }

    pub fn undo(&mut self) -> String {
        match self.history.undo(&mut self.project) {
            Some(label) => self.reply(&[], Some(&format!("Undid {}", label.to_lowercase()))),
            None => self.reply(&[], Some("Nothing to undo")),
        }
    }

    pub fn redo(&mut self) -> String {
        match self.history.redo(&mut self.project) {
            Some(label) => self.reply(&[], Some(&format!("Redid {}", label.to_lowercase()))),
            None => self.reply(&[], Some("Nothing to redo")),
        }
    }

    /// Starts step input on a staff at a tick (snapped back to the beat).
    pub fn step_start(&mut self, staff: Id, tick: Tick) -> String {
        if self.project.staff(staff).is_none() {
            return self.reply(&[], Some(&format!("no staff with id {staff}")));
        }
        let caret = (tick.max(0) / (TICKS_PER_QUARTER / 2)) * (TICKS_PER_QUARTER / 2);
        let mut s = StepInput::new(staff, caret);
        if let Some(previous) = &self.step {
            self.step_duration = (previous.duration, previous.dotted);
        }
        (s.duration, s.dotted) = self.step_duration;
        self.step = Some(s);
        self.reply(&[], None)
    }

    pub fn step_key(&mut self, key: &str) -> String {
        let Some(step) = self.step.as_mut() else {
            return self.reply(&[], Some("step input is off: press N to start"));
        };
        let Some(k) = StepKey::parse(key) else {
            return self.reply(&[], Some(&format!("unknown step-input key {key}")));
        };
        match step.key(&mut self.project, &mut self.history, k) {
            Ok(select) => self.reply(&select, None),
            Err(e) => self.reply(&[], Some(&e.to_string())),
        }
    }

    pub fn step_stop(&mut self) -> String {
        if let Some(previous) = self.step.take() {
            self.step_duration = (previous.duration, previous.dotted);
        }
        self.reply(&[], None)
    }

    /// Details of one note for the Inspector.
    pub fn inspect(&self, id: Id) -> String {
        let Some((_, staff, note)) = self.project.find_note(id) else {
            return Value::Null.to_pretty();
        };
        let r = resolve_note(&self.project, id).expect("the note exists");
        let starts = self.project.measure_starts(note.start);
        let m = pitch_resolver::measure_index(&starts, note.start);
        let beat = (note.start - starts[m]) as f64 / TICKS_PER_QUARTER as f64 + 1.0;
        let respelled = {
            let mut probe = self.project.clone();
            let mut h = History::new();
            h.execute(&mut probe, &Command::Respell { ids: vec![id] }).ok();
            probe.note(id).map(|n| n.spelling.name()).unwrap_or_default()
        };
        obj(vec![
            ("id", int(id as i64)),
            ("staff", int(staff.id as i64)),
            ("written", string(&note.spelling.name())),
            ("sounding", string(&sounding_name(note.spelling, r.alteration))),
            ("midi", int(r.midi as i64)),
            ("bar", int(m as i64 + 1)),
            ("beat", score_model::json::num(beat)),
            ("start", int(note.start)),
            ("len", int(note.len)),
            ("velocity", int(note.velocity as i64)),
            ("played", note.played.map(|p| Value::Array(vec![int(p.start), int(p.len)])).unwrap_or(Value::Null)),
            ("why", explain(&self.project, id).map(|s| string(&s)).unwrap_or(Value::Null)),
            ("respell", string(&respelled)),
            ("tie", Value::Bool(note.tie_forward)),
        ])
        .to_pretty()
    }

    /// The notes and clicks to play, from `from_tick`, optionally looping over a tick range.
    pub fn playback_plan(
        &self,
        from_tick: Tick,
        loop_ticks: Option<(Tick, Tick)>,
        played_timing: bool,
    ) -> PlaybackPlan {
        let perf = perf_render::render(&self.project, perf_render::Options { played_timing });
        let tempo = perf_render::TempoMap::new(&self.project.tempo_map);
        let notes = perf
            .events
            .iter()
            .map(|e| match e.kind {
                perf_render::EventKind::NoteOn { pitch, velocity } => (e.seconds, pitch, velocity.max(1)),
                perf_render::EventKind::NoteOff { pitch } => (e.seconds, pitch, 0),
            })
            .collect();
        let clicks = perf.clicks.iter().map(|c| (c.seconds, c.downbeat)).collect();
        let loop_seconds = loop_ticks.filter(|(a, b)| b > a).map(|(a, b)| (tempo.seconds(a.max(0)), tempo.seconds(b)));
        let mut from_seconds = tempo.seconds(from_tick.max(0));
        if let Some((a, b)) = loop_seconds {
            if from_seconds < a || from_seconds >= b {
                from_seconds = a;
            }
        }
        PlaybackPlan { notes, clicks, from_seconds, loop_seconds }
    }

    /// The tick at a playback time, for the playhead.
    pub fn tick_at_seconds(&self, seconds: f64) -> f64 {
        perf_render::TempoMap::new(&self.project.tempo_map).tick(seconds)
    }

    pub fn save(&mut self) -> String {
        let text = score_model::save(&self.project, &self.history.snapshots);
        self.saved = self.project.clone();
        text
    }

    pub fn open(&mut self, text: &str) -> Result<String, String> {
        let doc = score_model::load(text).map_err(|e| e.to_string())?;
        self.project = doc.project;
        self.saved = self.project.clone();
        self.history = History::new();
        self.history.snapshots = doc.snapshots;
        self.step = None;
        Ok(self.reply(&[], None))
    }

    pub fn replace(&mut self, project: Project) -> String {
        *self = Session::new(project);
        self.reply(&[], None)
    }
}

/// "D#5" for a D with a sharp from any source (written, carried, tied or key).
fn sounding_name(spelling: pitch_resolver::Spelling, alteration: i8) -> String {
    let acc = pitch_resolver::Accidental::from_alteration(alteration)
        .filter(|a| *a != pitch_resolver::Accidental::Natural)
        .map(|a| a.code())
        .unwrap_or("");
    format!("{}{acc}{}", spelling.step.letter(), spelling.octave)
}

#[cfg(test)]
mod tests;
