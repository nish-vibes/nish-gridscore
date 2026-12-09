//! Primitive edits. Every change to a project is one of these (or a batch of them).
//! Applying an edit returns its inverse, which is how undo works.

use crate::model::*;
use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub enum Edit {
    InsertNote {
        staff: Id,
        note: Note,
    },
    DeleteNote {
        id: Id,
    },
    /// Replaces the note with the same id (on the same staff).
    ReplaceNote {
        note: Note,
    },
    MoveNoteToStaff {
        id: Id,
        staff: Id,
    },
    SetTitle(String),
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
    SetTransposition {
        track: Id,
        semitones: i8,
    },
    SetNextId(Id),
    ReplaceAll(Box<Project>),
    Batch(Vec<Edit>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditError {
    NoSuchNote(Id),
    NoSuchStaff(Id),
    NoSuchTrack(Id),
    DuplicateId(Id),
    Invalid(String),
}

impl fmt::Display for EditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EditError::NoSuchNote(id) => write!(f, "no note with id {id}"),
            EditError::NoSuchStaff(id) => write!(f, "no staff with id {id}"),
            EditError::NoSuchTrack(id) => write!(f, "no track with id {id}"),
            EditError::DuplicateId(id) => write!(f, "id {id} is already used"),
            EditError::Invalid(why) => write!(f, "invalid edit: {why}"),
        }
    }
}

impl std::error::Error for EditError {}

fn validate(note: &Note) -> Result<(), EditError> {
    if note.len <= 0 {
        return Err(EditError::Invalid(format!(
            "note {} has length {}",
            note.id, note.len
        )));
    }
    if note.start < 0 {
        return Err(EditError::Invalid(format!(
            "note {} starts before the piece",
            note.id
        )));
    }
    if !(1..=127).contains(&note.velocity) {
        return Err(EditError::Invalid(format!(
            "note {} has velocity {}",
            note.id, note.velocity
        )));
    }
    Ok(())
}

fn locate(project: &Project, id: Id) -> Option<(usize, usize, usize)> {
    for (ti, t) in project.tracks.iter().enumerate() {
        for (si, s) in t.staves.iter().enumerate() {
            if let Some(ni) = s.notes.iter().position(|n| n.id == id) {
                return Some((ti, si, ni));
            }
        }
    }
    None
}

fn id_in_use(project: &Project, id: Id) -> bool {
    project.tracks.iter().any(|t| {
        t.id == id
            || t.staves
                .iter()
                .any(|s| s.id == id || s.notes.iter().any(|n| n.id == id))
    }) || project.markers.iter().any(|m| m.id == id)
}

impl Edit {
    /// Applies the edit and returns the edit that undoes it.
    /// On error the project is left unchanged.
    pub fn apply(self, project: &mut Project) -> Result<Edit, EditError> {
        match self {
            Edit::InsertNote { staff, note } => {
                validate(&note)?;
                if id_in_use(project, note.id) {
                    return Err(EditError::DuplicateId(note.id));
                }
                let id = note.id;
                let old_next = project.next_id;
                let s = project
                    .staff_mut(staff)
                    .ok_or(EditError::NoSuchStaff(staff))?;
                s.notes.push(note);
                s.sort_notes();
                if id >= old_next {
                    project.next_id = id + 1;
                    Ok(Edit::Batch(vec![
                        Edit::DeleteNote { id },
                        Edit::SetNextId(old_next),
                    ]))
                } else {
                    Ok(Edit::DeleteNote { id })
                }
            }
            Edit::DeleteNote { id } => {
                let (ti, si, ni) = locate(project, id).ok_or(EditError::NoSuchNote(id))?;
                let staff = &mut project.tracks[ti].staves[si];
                let note = staff.notes.remove(ni);
                Ok(Edit::InsertNote {
                    staff: staff.id,
                    note,
                })
            }
            Edit::ReplaceNote { note } => {
                validate(&note)?;
                let (ti, si, ni) =
                    locate(project, note.id).ok_or(EditError::NoSuchNote(note.id))?;
                let staff = &mut project.tracks[ti].staves[si];
                let old = std::mem::replace(&mut staff.notes[ni], note);
                staff.sort_notes();
                Ok(Edit::ReplaceNote { note: old })
            }
            Edit::MoveNoteToStaff { id, staff } => {
                if project.staff(staff).is_none() {
                    return Err(EditError::NoSuchStaff(staff));
                }
                let (ti, si, ni) = locate(project, id).ok_or(EditError::NoSuchNote(id))?;
                let from = project.tracks[ti].staves[si].id;
                let note = project.tracks[ti].staves[si].notes.remove(ni);
                let target = project.staff_mut(staff).expect("checked above");
                target.notes.push(note);
                target.sort_notes();
                Ok(Edit::MoveNoteToStaff { id, staff: from })
            }
            Edit::SetTitle(title) => {
                Ok(Edit::SetTitle(std::mem::replace(&mut project.title, title)))
            }
            Edit::SetKey { measure, key } => {
                let old = project
                    .key_map
                    .iter()
                    .find(|k| k.measure == measure)
                    .map(|k| k.key);
                project.key_map.retain(|k| k.measure != measure);
                if let Some(key) = key {
                    project.key_map.push(KeyChange { measure, key });
                    project.key_map.sort_by_key(|k| k.measure);
                }
                Ok(Edit::SetKey { measure, key: old })
            }
            Edit::SetMeter { measure, meter } => {
                if let Some((n, d)) = meter {
                    if n == 0 || !matches!(d, 1 | 2 | 4 | 8 | 16 | 32) {
                        return Err(EditError::Invalid(format!("meter {n}/{d}")));
                    }
                }
                let old = project
                    .meter_map
                    .iter()
                    .find(|m| m.measure == measure)
                    .map(|m| (m.numerator, m.denominator));
                project.meter_map.retain(|m| m.measure != measure);
                if let Some((numerator, denominator)) = meter {
                    project.meter_map.push(MeterChange {
                        measure,
                        numerator,
                        denominator,
                    });
                    project.meter_map.sort_by_key(|m| m.measure);
                }
                Ok(Edit::SetMeter {
                    measure,
                    meter: old,
                })
            }
            Edit::SetTempo { tick, bpm } => {
                if let Some(b) = bpm {
                    if !(b.is_finite() && b > 0.0) {
                        return Err(EditError::Invalid(format!("tempo {b}")));
                    }
                }
                let old = project
                    .tempo_map
                    .iter()
                    .find(|t| t.tick == tick)
                    .map(|t| t.bpm);
                project.tempo_map.retain(|t| t.tick != tick);
                if let Some(bpm) = bpm {
                    project.tempo_map.push(TempoPoint { tick, bpm });
                    project.tempo_map.sort_by_key(|t| t.tick);
                }
                Ok(Edit::SetTempo { tick, bpm: old })
            }
            Edit::SetClef { staff, tick, clef } => {
                let s = project
                    .staff_mut(staff)
                    .ok_or(EditError::NoSuchStaff(staff))?;
                let old = s.clefs.iter().find(|c| c.tick == tick).map(|c| c.clef);
                s.clefs.retain(|c| c.tick != tick);
                if let Some(clef) = clef {
                    s.clefs.push(ClefChange { tick, clef });
                    s.clefs.sort_by_key(|c| c.tick);
                }
                Ok(Edit::SetClef {
                    staff,
                    tick,
                    clef: old,
                })
            }
            Edit::SetTransposition { track, semitones } => {
                let t = project
                    .tracks
                    .iter_mut()
                    .find(|t| t.id == track)
                    .ok_or(EditError::NoSuchTrack(track))?;
                let old = std::mem::replace(&mut t.transposition, semitones);
                Ok(Edit::SetTransposition {
                    track,
                    semitones: old,
                })
            }
            Edit::SetNextId(id) => Ok(Edit::SetNextId(std::mem::replace(&mut project.next_id, id))),
            Edit::ReplaceAll(new) => {
                Ok(Edit::ReplaceAll(Box::new(std::mem::replace(project, *new))))
            }
            Edit::Batch(edits) => {
                let mut inverses = Vec::with_capacity(edits.len());
                for e in edits {
                    match e.apply(project) {
                        Ok(inv) => inverses.push(inv),
                        Err(err) => {
                            // Roll back what was applied so the project is unchanged.
                            for inv in inverses.into_iter().rev() {
                                inv.apply(project).expect("an inverse always applies");
                            }
                            return Err(err);
                        }
                    }
                }
                inverses.reverse();
                Ok(Edit::Batch(inverses))
            }
        }
    }

    /// True for an empty batch (an edit that changes nothing).
    pub fn is_empty(&self) -> bool {
        matches!(self, Edit::Batch(v) if v.iter().all(|e| e.is_empty()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const Q: Tick = TICKS_PER_QUARTER;

    fn c4(id: Id, start: Tick) -> Note {
        Note::new(id, start, Q, Spelling::new(Step::C, 4, None))
    }

    #[test]
    fn insert_then_undo_restores_the_project_exactly() {
        let mut p = Project::new_piano("");
        let before = p.clone();
        let inv = Edit::InsertNote {
            staff: 2,
            note: c4(10, 0),
        }
        .apply(&mut p)
        .unwrap();
        assert_eq!(p.next_id, 11);
        assert!(p.note(10).is_some());
        inv.apply(&mut p).unwrap();
        assert_eq!(p, before);
    }

    #[test]
    fn every_edit_round_trips() {
        let mut p = Project::new_piano("Before");
        Edit::InsertNote {
            staff: 2,
            note: c4(10, 0),
        }
        .apply(&mut p)
        .unwrap();
        let edits = vec![
            Edit::DeleteNote { id: 10 },
            Edit::ReplaceNote {
                note: Note {
                    velocity: 100,
                    ..c4(10, Q)
                },
            },
            Edit::MoveNoteToStaff { id: 10, staff: 3 },
            Edit::SetTitle("After".into()),
            Edit::SetKey {
                measure: 0,
                key: Some(KeySig::new(3)),
            },
            Edit::SetKey {
                measure: 4,
                key: Some(KeySig::new(-2)),
            },
            Edit::SetKey {
                measure: 0,
                key: None,
            },
            Edit::SetMeter {
                measure: 2,
                meter: Some((3, 4)),
            },
            Edit::SetTempo {
                tick: 4 * Q,
                bpm: Some(90.0),
            },
            Edit::SetClef {
                staff: 2,
                tick: 8 * Q,
                clef: Some(Clef::ALTO),
            },
            Edit::SetTransposition {
                track: 1,
                semitones: -2,
            },
            Edit::SetNextId(99),
            Edit::ReplaceAll(Box::new(Project::new_piano("Other"))),
        ];
        for e in edits {
            let before = p.clone();
            let label = format!("{e:?}");
            let inv = e.apply(&mut p).unwrap();
            assert_ne!(p, before, "{label} changed nothing");
            inv.apply(&mut p).unwrap();
            assert_eq!(p, before, "{label} did not undo cleanly");
        }
    }

    #[test]
    fn failed_batch_leaves_the_project_unchanged() {
        let mut p = Project::new_piano("");
        let before = p.clone();
        let batch = Edit::Batch(vec![
            Edit::InsertNote {
                staff: 2,
                note: c4(10, 0),
            },
            Edit::SetTitle("x".into()),
            Edit::DeleteNote { id: 999 },
        ]);
        assert_eq!(batch.apply(&mut p), Err(EditError::NoSuchNote(999)));
        assert_eq!(p, before);
    }

    #[test]
    fn rejects_bad_notes_and_duplicate_ids() {
        let mut p = Project::new_piano("");
        let zero = Note {
            len: 0,
            ..c4(10, 0)
        };
        assert!(matches!(
            Edit::InsertNote {
                staff: 2,
                note: zero
            }
            .apply(&mut p),
            Err(EditError::Invalid(_))
        ));
        let loud = Note {
            velocity: 0,
            ..c4(10, 0)
        };
        assert!(matches!(
            Edit::InsertNote {
                staff: 2,
                note: loud
            }
            .apply(&mut p),
            Err(EditError::Invalid(_))
        ));
        // Id 2 is the treble staff.
        assert_eq!(
            Edit::InsertNote {
                staff: 2,
                note: c4(2, 0)
            }
            .apply(&mut p),
            Err(EditError::DuplicateId(2))
        );
        assert_eq!(
            Edit::InsertNote {
                staff: 77,
                note: c4(10, 0)
            }
            .apply(&mut p),
            Err(EditError::NoSuchStaff(77))
        );
        assert!(matches!(
            Edit::SetMeter {
                measure: 0,
                meter: Some((3, 5))
            }
            .apply(&mut p),
            Err(EditError::Invalid(_))
        ));
    }

    #[test]
    fn notes_stay_sorted() {
        let mut p = Project::new_piano("");
        for (id, start) in [(10, 2 * Q), (11, 0), (12, Q)] {
            Edit::InsertNote {
                staff: 2,
                note: c4(id, start),
            }
            .apply(&mut p)
            .unwrap();
        }
        let ids: Vec<Id> = p.staff(2).unwrap().notes.iter().map(|n| n.id).collect();
        assert_eq!(ids, [11, 12, 10]);
        Edit::ReplaceNote {
            note: c4(11, 3 * Q),
        }
        .apply(&mut p)
        .unwrap();
        let ids: Vec<Id> = p.staff(2).unwrap().notes.iter().map(|n| n.id).collect();
        assert_eq!(ids, [12, 10, 11]);
    }
}
