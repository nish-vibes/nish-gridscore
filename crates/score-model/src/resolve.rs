//! Runs the pitch resolver over the model.

use crate::model::*;
use pitch_resolver::{resolve_staff, NoteIn, Resolved, StaffContext};
use std::collections::HashMap;

/// Everything the resolver needs about one staff, built from the project.
pub struct StaffInputs {
    pub notes: Vec<NoteIn>,
    measure_starts: Vec<Tick>,
    keys: Vec<(Tick, KeySig)>,
    clefs: Vec<(Tick, Clef)>,
    ottavas: Vec<pitch_resolver::OttavaSpan>,
    transposition: i8,
}

impl StaffInputs {
    pub fn build(project: &Project, staff: &Staff) -> StaffInputs {
        let end = project.end_tick();
        let measure_starts = project.measure_starts(end);
        let mut keys: Vec<(Tick, KeySig)> = project
            .key_map
            .iter()
            .filter_map(|k| measure_starts.get(k.measure as usize).map(|t| (*t, k.key)))
            .collect();
        keys.sort_by_key(|(t, _)| *t);
        let mut clefs: Vec<(Tick, Clef)> = staff.clefs.iter().map(|c| (c.tick, c.clef)).collect();
        clefs.sort_by_key(|(t, _)| *t);
        let ottavas = staff
            .ottavas
            .iter()
            .map(|o| pitch_resolver::OttavaSpan {
                kind: o.kind,
                start: o.start,
                end: o.end,
            })
            .collect();
        let transposition = project
            .track_of_staff(staff.id)
            .map(|t| t.transposition)
            .unwrap_or(0);
        let notes = staff
            .notes
            .iter()
            .map(|n| NoteIn {
                id: n.id,
                start: n.start,
                len: n.len,
                spelling: n.spelling,
                tie_forward: n.tie_forward,
            })
            .collect();
        StaffInputs {
            notes,
            measure_starts,
            keys,
            clefs,
            ottavas,
            transposition,
        }
    }

    pub fn context(&self) -> StaffContext<'_> {
        StaffContext {
            measure_starts: &self.measure_starts,
            keys: &self.keys,
            clefs: &self.clefs,
            ottavas: &self.ottavas,
            transposition: self.transposition,
        }
    }

    pub fn resolve(&self) -> Vec<Resolved> {
        resolve_staff(&self.notes, &self.context())
    }
}

/// Resolved pitches of every note on a staff, by note id.
pub fn resolve_staff_by_id(project: &Project, staff: &Staff) -> HashMap<Id, Resolved> {
    StaffInputs::build(project, staff)
        .resolve()
        .into_iter()
        .map(|r| (r.id, r))
        .collect()
}

/// Resolved pitches of every note in the project, by note id.
pub fn resolve_all(project: &Project) -> HashMap<Id, Resolved> {
    project
        .staves()
        .flat_map(|s| resolve_staff_by_id(project, s))
        .collect()
}

/// Resolves a single note.
pub fn resolve_note(project: &Project, id: Id) -> Option<Resolved> {
    let (_, staff, _) = project.find_note(id)?;
    resolve_staff_by_id(project, staff).remove(&id)
}

/// Plain-language reason for a note's accidental, for the Inspector.
pub fn explain(project: &Project, id: Id) -> Option<String> {
    use pitch_resolver::Source;
    let r = resolve_note(project, id)?;
    let sym = match r.alteration {
        -2 => "double flat",
        -1 => "flat",
        1 => "sharp",
        2 => "double sharp",
        _ => "natural",
    };
    Some(match r.source {
        Source::Written => format!("Written {sym} on this note."),
        Source::Carried { from } => {
            let at = project
                .note(from)
                .map(|n| format!(" ({})", n.spelling.name()))
                .unwrap_or_default();
            format!(
                "{} from the accidental earlier in this bar{at}.",
                capitalise(sym)
            )
        }
        Source::Tied { .. } => format!(
            "{} kept from the tied note before the barline.",
            capitalise(sym)
        ),
        Source::KeySignature => format!("{} from the key signature.", capitalise(sym)),
        Source::Natural => "Natural: no accidental, and the key signature does not apply.".into(),
    })
}

fn capitalise(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
        .unwrap_or_default()
}
