//! User-level commands. Each one builds a primitive [`Edit`] from the current project.
//!
//! The rule that ties the score to the MIDI: editing one note never silently changes
//! another note's pitch. After a command is planned, every other note whose pitch would
//! change (because an accidental it relied on moved or went away) gets the accidental
//! written on it that keeps its pitch.

use crate::edit::{Edit, EditError};
use crate::model::*;
use crate::resolve::{resolve_all, resolve_note, StaffInputs};
use pitch_resolver::{implied_alteration, Resolved};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// Adds a note. With no accidental in the spelling it takes the pitch its row has in context.
    AddNote {
        staff: Id,
        start: Tick,
        len: Tick,
        spelling: Spelling,
        velocity: u8,
    },
    DeleteNotes {
        ids: Vec<Id>,
    },
    /// Moves notes by staff rows (lines and spaces). Their written accidentals are removed,
    /// so the new pitch follows the key and the bar.
    MoveRows {
        ids: Vec<Id>,
        rows: i32,
    },
    /// Moves notes by octaves. Each note keeps its accidental (sharp stays sharp).
    MoveOctaves {
        ids: Vec<Id>,
        octaves: i32,
    },
    /// Moves notes by semitones, choosing a spelling that fits the key.
    MoveSemitones {
        ids: Vec<Id>,
        semitones: i32,
    },
    /// Moves notes in time. Their pitches are kept.
    MoveTime {
        ids: Vec<Id>,
        ticks: Tick,
    },
    SetLength {
        ids: Vec<Id>,
        len: Tick,
    },
    /// Lengthens (or with a negative amount shortens) each note, keeping at least a 32nd.
    ChangeLength {
        ids: Vec<Id>,
        by: Tick,
    },
    SetVelocity {
        ids: Vec<Id>,
        velocity: u8,
    },
    /// Writes (or with None removes) an accidental on the notes.
    SetAccidental {
        ids: Vec<Id>,
        accidental: Option<Accidental>,
    },
    /// Enharmonic flip: C# becomes Db and back. Pitch is kept.
    Respell {
        ids: Vec<Id>,
    },
    SetTie {
        ids: Vec<Id>,
        tie: bool,
    },
    SetCourtesy {
        ids: Vec<Id>,
        courtesy: bool,
    },
    /// Moves notes to another staff (treble to bass). Pitch is kept.
    MoveToStaff {
        ids: Vec<Id>,
        staff: Id,
    },
    /// Sets or removes a key change. Existing pitches are kept.
    SetKey {
        measure: u32,
        key: Option<KeySig>,
    },
    SetMeter {
        measure: u32,
        meter: Option<(u8, u8)>,
    },
    SetTempo {
        tick: Tick,
        bpm: Option<f64>,
    },
    SetClef {
        staff: Id,
        tick: Tick,
        clef: Option<Clef>,
    },
    SetTitle(String),
    /// Several commands as one undo step (a drag that moves pitch and time together).
    Batch(Vec<Command>),
}

impl Command {
    pub fn label(&self) -> &'static str {
        match self {
            Command::AddNote { .. } => "Add note",
            Command::DeleteNotes { .. } => "Delete notes",
            Command::MoveRows { .. } => "Move notes",
            Command::MoveOctaves { .. } => "Move by octave",
            Command::MoveSemitones { .. } => "Move by semitone",
            Command::MoveTime { .. } => "Move in time",
            Command::SetLength { .. } | Command::ChangeLength { .. } => "Change length",
            Command::SetVelocity { .. } => "Change velocity",
            Command::SetAccidental { .. } => "Set accidental",
            Command::Respell { .. } => "Respell",
            Command::SetTie { .. } => "Tie",
            Command::SetCourtesy { .. } => "Courtesy accidental",
            Command::MoveToStaff { .. } => "Move to staff",
            Command::SetKey { .. } => "Key signature",
            Command::SetMeter { .. } => "Time signature",
            Command::SetTempo { .. } => "Tempo",
            Command::SetClef { .. } => "Clef",
            Command::SetTitle(_) => "Title",
            Command::Batch(list) => list.first().map(|c| c.label()).unwrap_or("Edit"),
        }
    }

    pub fn build(&self, project: &Project) -> Result<Edit, EditError> {
        match self {
            Command::AddNote { staff, start, len, spelling, velocity } => {
                let note = Note { velocity: *velocity, ..Note::new(project.next_id, *start, *len, *spelling) };
                let id = note.id;
                keep_pitches(project, &HashSet::from([id]), Edit::InsertNote { staff: *staff, note })
            }
            Command::DeleteNotes { ids } => {
                let mut edits = Vec::new();
                for id in unique(ids) {
                    project.note(id).ok_or(EditError::NoSuchNote(id))?;
                    edits.push(Edit::DeleteNote { id });
                }
                keep_pitches(project, &unique(ids).into_iter().collect(), Edit::Batch(edits))
            }
            Command::MoveRows { ids, rows } => {
                let edits = map_notes(project, ids, |n| {
                    let mut s = n.spelling.moved_rows(*rows);
                    s.accidental = None;
                    Note { spelling: s, ..n.clone() }
                })?;
                keep_pitches(project, &unique(ids).into_iter().collect(), edits)
            }
            Command::MoveOctaves { ids, octaves } => move_octaves(project, ids, *octaves),
            Command::MoveSemitones { ids, semitones } => move_semitones(project, ids, *semitones),
            Command::MoveTime { ids, ticks } => {
                let edits = map_notes(project, ids, |n| Note { start: n.start + ticks, ..n.clone() })?;
                if let Edit::Batch(list) = &edits {
                    for e in list {
                        if let Edit::ReplaceNote { note } = e {
                            if note.start < 0 {
                                return Err(EditError::Invalid("a note would start before the piece".into()));
                            }
                        }
                    }
                }
                keep_pitches(project, &HashSet::new(), edits)
            }
            Command::SetLength { ids, len } => {
                if *len <= 0 {
                    return Err(EditError::Invalid(format!("length {len}")));
                }
                // A length change can make a tie stop touching the next note, so pitches are checked.
                let edits = map_notes(project, ids, |n| Note { len: *len, ..n.clone() })?;
                keep_pitches(project, &HashSet::new(), edits)
            }
            Command::ChangeLength { ids, by } => {
                let shortest = TICKS_PER_QUARTER / 8;
                let edits = map_notes(project, ids, |n| Note { len: (n.len + by).max(shortest), ..n.clone() })?;
                keep_pitches(project, &HashSet::new(), edits)
            }
            Command::SetVelocity { ids, velocity } => {
                if !(1..=127).contains(velocity) {
                    return Err(EditError::Invalid(format!("velocity {velocity}")));
                }
                map_notes(project, ids, |n| Note { velocity: *velocity, ..n.clone() })
            }
            Command::SetAccidental { ids, accidental } => {
                let edits = map_notes(project, ids, |n| Note {
                    spelling: Spelling { accidental: *accidental, ..n.spelling },
                    ..n.clone()
                })?;
                keep_pitches(project, &unique(ids).into_iter().collect(), edits)
            }
            Command::Respell { ids } => respell(project, ids),
            Command::SetTie { ids, tie } => {
                let edits = map_notes(project, ids, |n| Note { tie_forward: *tie, ..n.clone() })?;
                keep_pitches(project, &HashSet::new(), edits)
            }
            Command::SetCourtesy { ids, courtesy } => {
                map_notes(project, ids, |n| Note { courtesy: *courtesy, ..n.clone() })
            }
            Command::MoveToStaff { ids, staff } => {
                project.staff(*staff).ok_or(EditError::NoSuchStaff(*staff))?;
                let mut edits = Vec::new();
                for id in unique(ids) {
                    project.note(id).ok_or(EditError::NoSuchNote(id))?;
                    edits.push(Edit::MoveNoteToStaff { id, staff: *staff });
                }
                keep_pitches(project, &HashSet::new(), Edit::Batch(edits))
            }
            Command::SetKey { measure, key } => {
                keep_pitches(project, &HashSet::new(), Edit::SetKey { measure: *measure, key: *key })
            }
            Command::SetMeter { measure, meter } => {
                // Barlines move, so carried accidentals can change: pitches are kept.
                keep_pitches(project, &HashSet::new(), Edit::SetMeter { measure: *measure, meter: *meter })
            }
            Command::SetTempo { tick, bpm } => Ok(Edit::SetTempo { tick: *tick, bpm: *bpm }),
            Command::SetClef { staff, tick, clef } => Ok(Edit::SetClef { staff: *staff, tick: *tick, clef: *clef }),
            Command::SetTitle(t) => Ok(Edit::SetTitle(t.clone())),
            Command::Batch(list) => {
                // Each command is planned on the result of the ones before it.
                let mut scratch = project.clone();
                let mut edits = Vec::new();
                for c in list {
                    let e = c.build(&scratch)?;
                    e.clone().apply(&mut scratch)?;
                    edits.push(e);
                }
                Ok(Edit::Batch(edits))
            }
        }
    }
}

fn unique(ids: &[Id]) -> Vec<Id> {
    let mut seen = HashSet::new();
    ids.iter().copied().filter(|id| seen.insert(*id)).collect()
}

/// One ReplaceNote per note, built by `f`. Unknown ids are an error.
fn map_notes(project: &Project, ids: &[Id], f: impl Fn(&Note) -> Note) -> Result<Edit, EditError> {
    let mut edits = Vec::new();
    for id in unique(ids) {
        let n = project.note(id).ok_or(EditError::NoSuchNote(id))?;
        let new = f(n);
        if new != *n {
            edits.push(Edit::ReplaceNote { note: new });
        }
    }
    Ok(Edit::Batch(edits))
}

/// Plans `edit`, then writes accidentals on every note outside `changing` whose pitch the edit
/// would otherwise change. Returns the edit with those fixes added.
pub fn keep_pitches(project: &Project, changing: &HashSet<Id>, edit: Edit) -> Result<Edit, EditError> {
    let before = resolve_all(project);
    let mut scratch = project.clone();
    edit.clone().apply(&mut scratch)?;
    let mut fixes: HashMap<Id, Note> = HashMap::new();

    // Each fix can change later notes (a new written accidental carries), so repeat until stable.
    for _ in 0..16 {
        let after = resolve_all(&scratch);
        let mut round = Vec::new();
        for (id, old) in &before {
            if changing.contains(id) {
                continue;
            }
            let Some(new) = after.get(id) else { continue };
            if new.midi != old.midi {
                round.push(fix_for(&scratch, *id, old, new)?);
            }
        }
        if round.is_empty() {
            break;
        }
        for note in round {
            Edit::ReplaceNote { note: note.clone() }.apply(&mut scratch)?;
            fixes.insert(note.id, note);
        }
    }

    if fixes.is_empty() {
        return Ok(edit);
    }
    let mut list = vec![edit];
    let mut fixed: Vec<Note> = fixes.into_values().collect();
    fixed.sort_by_key(|n| n.id);
    list.extend(fixed.into_iter().map(|note| Edit::ReplaceNote { note }));
    Ok(Edit::Batch(list))
}

/// The note with an accidental written on it that restores its old pitch.
fn fix_for(scratch: &Project, id: Id, old: &Resolved, new: &Resolved) -> Result<Note, EditError> {
    let note = scratch.note(id).ok_or(EditError::NoSuchNote(id))?;
    // The pitch is restored by alteration; the shift (clef, ottava, transposition) may differ too.
    let wanted = old.midi - new.shift - note.spelling.midi_with(0);
    let mut fixed = note.clone();
    match Accidental::from_alteration(wanted as i8).filter(|_| (-2..=2).contains(&wanted)) {
        Some(acc) => fixed.spelling.accidental = Some(acc),
        None => fixed.spelling = spell_for(old.midi - new.shift, note.spelling.step, 0),
    }
    Ok(fixed)
}

/// A spelling for a written MIDI pitch: the candidate nearest to `near_step`, preferring
/// small alterations and the direction given by `prefer` (+1 sharps, -1 flats, 0 either).
fn spell_for(written_midi: i32, near_step: Step, prefer: i32) -> Spelling {
    candidates(written_midi)
        .into_iter()
        .min_by_key(|s| {
            let alt = s.accidental.map(|a| a.alteration() as i32).unwrap_or(0);
            let wrong_way = (prefer != 0 && alt != 0 && alt.signum() != prefer) as i32;
            (alt.abs() * 4 + wrong_way * 2, (s.step.index() - near_step.index()).abs())
        })
        .expect("every pitch has a spelling")
}

/// Every spelling of a written MIDI pitch with at most a double accidental.
fn candidates(written_midi: i32) -> Vec<Spelling> {
    let mut out = Vec::new();
    for step in Step::ALL {
        for alt in -2..=2 {
            let base = written_midi - alt - step.semitones();
            if base.rem_euclid(12) == 0 {
                let octave = base / 12 - 1;
                if let Ok(octave) = i8::try_from(octave) {
                    out.push(Spelling::new(step, octave, Accidental::from_alteration(alt as i8)));
                }
            }
        }
    }
    out
}

/// Writes the accidental only when the context would not already give that alteration.
fn with_needed_accidental(project: &Project, note: &Note, alteration: i8) -> Note {
    let mut out = note.clone();
    out.spelling.accidental = None;
    let mut probe = project.clone();
    Edit::ReplaceNote { note: out.clone() }.apply(&mut probe).expect("the note exists");
    let (_, staff, _) = probe.find_note(note.id).expect("the note exists");
    let inputs = StaffInputs::build(&probe, staff);
    let index = inputs.notes.iter().position(|n| n.id == note.id).expect("the note is on its staff");
    if implied_alteration(&inputs.notes, index, &inputs.context()) != alteration {
        out.spelling.accidental = Accidental::from_alteration(alteration);
    }
    out
}

fn move_octaves(project: &Project, ids: &[Id], octaves: i32) -> Result<Edit, EditError> {
    let mut scratch = project.clone();
    let mut order: Vec<Note> = Vec::new();
    for id in unique(ids) {
        order.push(project.note(id).ok_or(EditError::NoSuchNote(id))?.clone());
    }
    order.sort_by_key(|n| (n.start, n.id));
    let mut edits = Vec::new();
    for n in order {
        let alteration = resolve_note(&scratch, n.id).expect("the note exists").alteration;
        let mut spelling = n.spelling.moved_rows(7 * octaves);
        spelling.accidental = None;
        let moved = with_needed_accidental(&scratch, &Note { spelling, ..n }, alteration);
        Edit::ReplaceNote { note: moved.clone() }.apply(&mut scratch)?;
        edits.push(Edit::ReplaceNote { note: moved });
    }
    keep_pitches(project, &unique(ids).into_iter().collect(), Edit::Batch(edits))
}

fn move_semitones(project: &Project, ids: &[Id], semitones: i32) -> Result<Edit, EditError> {
    let mut scratch = project.clone();
    let mut order: Vec<&Note> = Vec::new();
    for id in unique(ids) {
        order.push(project.note(id).ok_or(EditError::NoSuchNote(id))?);
    }
    order.sort_by_key(|n| (n.start, n.id));
    let mut edits = Vec::new();
    for n in order {
        let r = resolve_note(&scratch, n.id).expect("the note exists");
        let written = r.midi - r.shift + semitones;
        let key = scratch.key_at(n.start);
        // Prefer the spelling the key gives without an accidental, then the direction of the move.
        let prefer = semitones.signum();
        let current = scratch.note(n.id).expect("the note exists").clone();
        let natural_in_key = candidates(written).into_iter().find(|s| {
            let alt = s.accidental.map(|a| a.alteration()).unwrap_or(0);
            alt == key.alteration(s.step)
        });
        let mut spelling = natural_in_key.unwrap_or_else(|| spell_for(written, current.spelling.step, prefer));
        let alteration = spelling.accidental.map(|a| a.alteration()).unwrap_or(0);
        spelling.accidental = None;
        let moved = with_needed_accidental(&scratch, &Note { spelling, ..current }, alteration);
        Edit::ReplaceNote { note: moved.clone() }.apply(&mut scratch)?;
        edits.push(Edit::ReplaceNote { note: moved });
    }
    keep_pitches(project, &unique(ids).into_iter().collect(), Edit::Batch(edits))
}

/// The other spelling of a resolved note: sharps flip to the flat a row up, flats to the sharp
/// a row down, naturals to the nearest simple alternative (E to Fb, B to Cb, F to E#, C to B#).
fn respelled(spelling: Spelling, alteration: i8, written_midi: i32) -> Spelling {
    let current_row = spelling.diatonic();
    candidates(written_midi)
        .into_iter()
        .filter(|s| s.diatonic() != current_row)
        .min_by_key(|s| {
            let alt = s.accidental.map(|a| a.alteration()).unwrap_or(0) as i32;
            let up = (s.diatonic() > current_row) as i32;
            // Sharps go up a row, flats go down; naturals go wherever the alteration is smallest.
            let direction = match alteration.signum() {
                1 => 1 - up,
                -1 => up,
                _ => 0,
            };
            (alt.abs(), direction, 1 - up)
        })
        .unwrap_or(spelling)
}

fn respell(project: &Project, ids: &[Id]) -> Result<Edit, EditError> {
    let mut scratch = project.clone();
    let mut order: Vec<Note> = Vec::new();
    for id in unique(ids) {
        order.push(project.note(id).ok_or(EditError::NoSuchNote(id))?.clone());
    }
    order.sort_by_key(|n| (n.start, n.id));
    let mut edits = Vec::new();
    for n in order {
        let r = resolve_note(&scratch, n.id).expect("the note exists");
        let written = r.midi - r.shift;
        let new = respelled(n.spelling, r.alteration, written);
        let alteration = new.accidental.map(|a| a.alteration()).unwrap_or(0);
        let note = scratch.note(n.id).expect("the note exists").clone();
        let mut out = Note { spelling: Spelling { accidental: None, ..new }, ..note };
        out = with_needed_accidental(&scratch, &out, alteration);
        Edit::ReplaceNote { note: out.clone() }.apply(&mut scratch)?;
        edits.push(Edit::ReplaceNote { note: out });
    }
    // Pitch is kept for the respelled notes too.
    keep_pitches(project, &HashSet::new(), Edit::Batch(edits))
}

#[cfg(test)]
mod tests;
