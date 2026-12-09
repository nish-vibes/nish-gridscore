//! Keyboard step input: type letters to write notes at a caret that moves forward.
//!
//! Keys (the UI maps keyboard keys to these):
//! - A to G: a note of that letter at the caret, in the octave nearest the previous note.
//!   With `chord`, the note is stacked above the previous one instead.
//! - Durations 2 to 7 (32nd to whole, like Dorico) and a dot toggle.
//! - Sharp, flat and natural apply to the next note.
//! - Up and Down move the last note by a row; with semitone or octave they move by those.
//! - Space advances the caret (a rest), Backspace removes the last note.

use crate::commands::Command;
use crate::edit::EditError;
use crate::history::History;
use crate::model::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepKey {
    Letter {
        step: Step,
        chord: bool,
    },
    Rest,
    /// Duration key 2 to 7: 2 = 32nd, 3 = 16th, 4 = eighth, 5 = quarter, 6 = half, 7 = whole.
    Duration(u8),
    ToggleDot,
    Accidental(Accidental),
    Up {
        semitone: bool,
        octave: bool,
    },
    Down {
        semitone: bool,
        octave: bool,
    },
    Backspace,
    Left,
    Right,
    NextStaff,
    PreviousStaff,
}

impl StepKey {
    /// Reads a key name from the UI: "C", "chord:E", "rest", "dur:5", "dot", "acc:#",
    /// "up", "up:semitone", "up:octave", "down…", "backspace", "left", "right", "staff:next", "staff:prev".
    pub fn parse(s: &str) -> Option<StepKey> {
        let (head, arg) = s.split_once(':').unwrap_or((s, ""));
        Some(match head {
            "chord" => StepKey::Letter { step: Step::from_letter(arg.chars().next()?)?, chord: true },
            "rest" => StepKey::Rest,
            "dur" => StepKey::Duration(arg.parse().ok().filter(|d| (2..=7).contains(d))?),
            "dot" => StepKey::ToggleDot,
            "acc" => StepKey::Accidental(Accidental::from_code(arg)?),
            "up" | "down" => {
                let (semitone, octave) = (arg == "semitone", arg == "octave");
                if head == "up" {
                    StepKey::Up { semitone, octave }
                } else {
                    StepKey::Down { semitone, octave }
                }
            }
            "backspace" => StepKey::Backspace,
            "left" => StepKey::Left,
            "right" => StepKey::Right,
            "staff" if arg == "next" => StepKey::NextStaff,
            "staff" if arg == "prev" => StepKey::PreviousStaff,
            letter if letter.len() == 1 => {
                StepKey::Letter { step: Step::from_letter(letter.chars().next()?)?, chord: false }
            }
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct StepInput {
    pub staff: Id,
    pub caret: Tick,
    /// Base duration in ticks (before the dot).
    pub duration: Tick,
    pub dotted: bool,
    /// Accidental for the next note.
    pub accidental: Option<Accidental>,
    /// The notes entered by the last key (a note or a chord), for Up, Down and Backspace.
    pub last: Vec<Id>,
    last_pitch: Option<Spelling>,
}

/// Duration in ticks for a Dorico-style duration key.
pub fn duration_for_key(k: u8) -> Tick {
    let q = TICKS_PER_QUARTER;
    match k {
        2 => q / 8,
        3 => q / 4,
        4 => q / 2,
        5 => q,
        6 => 2 * q,
        _ => 4 * q,
    }
}

impl StepInput {
    pub fn new(staff: Id, caret: Tick) -> StepInput {
        StepInput {
            staff,
            caret,
            duration: TICKS_PER_QUARTER,
            dotted: false,
            accidental: None,
            last: vec![],
            last_pitch: None,
        }
    }

    pub fn note_len(&self) -> Tick {
        if self.dotted {
            self.duration + self.duration / 2
        } else {
            self.duration
        }
    }

    /// The row nearest `reference` for a letter, or the staff's middle line when there is none.
    fn nearest(&self, project: &Project, step: Step, reference: Option<Spelling>, above: bool) -> Spelling {
        let reference = reference.unwrap_or_else(|| {
            let clef = project.staff(self.staff).map(|s| s.clef_at(self.caret)).unwrap_or(Clef::TREBLE);
            clef.spelling_at(0)
        });
        let r = reference.diatonic();
        let mut best = Spelling::new(step, reference.octave, None);
        let mut best_dist = i32::MAX;
        for octave in reference.octave as i32 - 1..=reference.octave as i32 + 1 {
            let candidate = Spelling::new(step, octave as i8, None);
            let d = candidate.diatonic() - r;
            let dist = if above {
                if d > 0 {
                    d
                } else {
                    i32::MAX
                }
            } else {
                d.abs()
            };
            if dist < best_dist {
                best = candidate;
                best_dist = dist;
            }
        }
        best
    }

    /// Handles one key. Returns the notes to select afterwards.
    pub fn key(&mut self, project: &mut Project, history: &mut History, key: StepKey) -> Result<Vec<Id>, EditError> {
        match key {
            StepKey::Letter { step, chord } => {
                let chord_on = chord && !self.last.is_empty();
                let (start, len) = if chord_on {
                    let n = project.note(self.last[0]).ok_or(EditError::NoSuchNote(self.last[0]))?;
                    (n.start, n.len)
                } else {
                    (self.caret, self.note_len())
                };
                let mut spelling = self.nearest(project, step, self.last_pitch, chord_on);
                spelling.accidental = self.accidental.take();
                let id = project.next_id;
                history
                    .execute(project, &Command::AddNote { staff: self.staff, start, len, spelling, velocity: 80 })?;
                if chord_on {
                    self.last.push(id);
                } else {
                    self.last = vec![id];
                    self.caret += len;
                }
                self.last_pitch = Some(spelling);
                Ok(self.last.clone())
            }
            StepKey::Rest => {
                self.caret += self.note_len();
                self.last.clear();
                Ok(vec![])
            }
            StepKey::Duration(k) => {
                self.duration = duration_for_key(k);
                Ok(self.last.clone())
            }
            StepKey::ToggleDot => {
                self.dotted = !self.dotted;
                Ok(self.last.clone())
            }
            StepKey::Accidental(a) => {
                self.accidental = if self.accidental == Some(a) { None } else { Some(a) };
                Ok(self.last.clone())
            }
            StepKey::Up { semitone, octave } | StepKey::Down { semitone, octave } => {
                if self.last.is_empty() {
                    return Ok(vec![]);
                }
                let sign = if matches!(key, StepKey::Up { .. }) { 1 } else { -1 };
                let ids = self.last.clone();
                let command = if semitone {
                    Command::MoveSemitones { ids: ids.clone(), semitones: sign }
                } else if octave {
                    Command::MoveOctaves { ids: ids.clone(), octaves: sign }
                } else {
                    Command::MoveRows { ids: ids.clone(), rows: sign }
                };
                history.execute(project, &command)?;
                self.last_pitch = ids.last().and_then(|id| project.note(*id)).map(|n| n.spelling);
                Ok(ids)
            }
            StepKey::Backspace => {
                if self.last.is_empty() {
                    return Ok(vec![]);
                }
                let first = project.note(self.last[0]).ok_or(EditError::NoSuchNote(self.last[0]))?.start;
                history.execute(project, &Command::DeleteNotes { ids: self.last.clone() })?;
                self.caret = first;
                self.last.clear();
                Ok(vec![])
            }
            StepKey::Left => {
                self.caret = (self.caret - self.note_len()).max(0);
                self.last.clear();
                Ok(vec![])
            }
            StepKey::Right => {
                self.caret += self.note_len();
                self.last.clear();
                Ok(vec![])
            }
            StepKey::NextStaff | StepKey::PreviousStaff => {
                let staves: Vec<Id> = project
                    .track_of_staff(self.staff)
                    .map(|t| t.staves.iter().map(|s| s.id).collect())
                    .unwrap_or_default();
                if let Some(i) = staves.iter().position(|s| *s == self.staff) {
                    let j = if matches!(key, StepKey::NextStaff) {
                        (i + 1).min(staves.len() - 1)
                    } else {
                        i.saturating_sub(1)
                    };
                    if j != i {
                        self.staff = staves[j];
                        self.last.clear();
                        self.last_pitch = None;
                    }
                }
                Ok(vec![])
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resolve::resolve_note;

    const Q: Tick = TICKS_PER_QUARTER;

    fn keys(p: &mut Project, h: &mut History, s: &mut StepInput, seq: &str) {
        for k in seq.split_whitespace() {
            s.key(p, h, StepKey::parse(k).unwrap_or_else(|| panic!("bad key {k}"))).unwrap();
        }
    }

    fn names(p: &Project, staff: Id) -> Vec<String> {
        p.staff(staff).unwrap().notes.iter().map(|n| n.spelling.name()).collect()
    }

    #[test]
    fn letters_go_to_the_nearest_octave() {
        let mut p = Project::new_piano("");
        let mut h = History::new();
        let mut s = StepInput::new(2, 0);
        keys(&mut p, &mut h, &mut s, "C D E F G A B C B G C");
        // Starts near the treble middle line (B4): C5, then steps up and down by the nearest way.
        assert_eq!(names(&p, 2), ["C5", "D5", "E5", "F5", "G5", "A5", "B5", "C6", "B5", "G5", "C6"]);
        assert_eq!(s.caret, 11 * Q);
    }

    #[test]
    fn durations_dots_and_rests() {
        let mut p = Project::new_piano("");
        let mut h = History::new();
        let mut s = StepInput::new(2, 0);
        keys(&mut p, &mut h, &mut s, "dur:6 C dur:4 D E dot dur:5 F dot rest G");
        let n = &p.staff(2).unwrap().notes;
        assert_eq!(
            n.iter().map(|n| (n.start, n.len)).collect::<Vec<_>>(),
            [(0, 2 * Q), (2 * Q, Q / 2), (5 * Q / 2, Q / 2), (3 * Q, 3 * Q / 2), (11 * Q / 2, Q)]
        );
    }

    #[test]
    fn accidentals_apply_to_the_next_note_and_respect_the_key() {
        let mut p = Project::new_piano("");
        let mut h = History::new();
        h.execute(&mut p, &Command::SetKey { measure: 0, key: Some(KeySig::new(1)) }).unwrap();
        let mut s = StepInput::new(2, 0);
        keys(&mut p, &mut h, &mut s, "F acc:n F F");
        let ids: Vec<Id> = p.staff(2).unwrap().notes.iter().map(|n| n.id).collect();
        let midis: Vec<i32> = ids.iter().map(|id| resolve_note(&p, *id).unwrap().midi).collect();
        // F4 is the nearest F to the middle line. F# from the key, then F natural written, then carried.
        assert_eq!(midis, [66, 65, 65]);
    }

    #[test]
    fn arrows_move_the_last_note() {
        let mut p = Project::new_piano("");
        let mut h = History::new();
        let mut s = StepInput::new(2, 0);
        keys(&mut p, &mut h, &mut s, "C up up:semitone down:octave");
        let n = &p.staff(2).unwrap().notes[0];
        assert_eq!(resolve_note(&p, n.id).unwrap().midi, 63); // C5 -> D5 -> D#5 -> D#4
                                                              // The next letter is near the moved note.
        keys(&mut p, &mut h, &mut s, "E");
        assert_eq!(p.staff(2).unwrap().notes[1].spelling.name(), "E4");
    }

    #[test]
    fn chords_stack_upwards() {
        let mut p = Project::new_piano("");
        let mut h = History::new();
        let mut s = StepInput::new(2, 0);
        keys(&mut p, &mut h, &mut s, "C chord:E chord:G D");
        let n = &p.staff(2).unwrap().notes;
        let got: Vec<(Tick, String)> = n.iter().map(|n| (n.start, n.spelling.name())).collect();
        let want: Vec<(Tick, String)> = vec![(0, "C5".into()), (0, "E5".into()), (0, "G5".into()), (Q, "D5".into())];
        assert_eq!(got, want, "the next note after a chord is near its top note");
        assert_eq!(s.caret, 2 * Q);
    }

    #[test]
    fn backspace_removes_and_steps_back() {
        let mut p = Project::new_piano("");
        let mut h = History::new();
        let mut s = StepInput::new(2, 0);
        keys(&mut p, &mut h, &mut s, "C D backspace");
        assert_eq!(names(&p, 2), ["C5"]);
        assert_eq!(s.caret, Q);
    }

    #[test]
    fn switching_staves() {
        let mut p = Project::new_piano("");
        let mut h = History::new();
        let mut s = StepInput::new(2, 0);
        keys(&mut p, &mut h, &mut s, "staff:next C staff:next E staff:prev staff:prev");
        assert_eq!(names(&p, 3), ["C3", "E3"]); // near the bass middle line (D3)
        assert_eq!(s.staff, 2);
    }

    #[test]
    fn parse_keys() {
        assert_eq!(StepKey::parse("g"), Some(StepKey::Letter { step: Step::G, chord: false }));
        assert_eq!(StepKey::parse("dur:9"), None);
        assert_eq!(StepKey::parse("acc:#"), Some(StepKey::Accidental(Accidental::Sharp)));
        assert_eq!(StepKey::parse("up:octave"), Some(StepKey::Up { semitone: false, octave: true }));
        assert_eq!(StepKey::parse("H"), None);
        assert_eq!(StepKey::parse("staff:sideways"), None);
    }

    /// Phase 3 gate: 16 measures entered with the keyboard only; every edit undoes and redoes cleanly.
    #[test]
    fn sixteen_measures_by_keyboard_with_clean_undo_and_redo() {
        let mut p = Project::new_piano("Keyboard only");
        let start = p.clone();
        let mut h = History::new();
        let mut s = StepInput::new(2, 0);
        // Right hand: a two-bar phrase in quarters and eighths, eight times.
        let phrase = "dur:5 E D C D dur:4 E E dur:5 E dur:4 D D dur:5 E";
        for _ in 0..8 {
            keys(&mut p, &mut h, &mut s, phrase);
        }
        // Left hand: whole notes.
        keys(&mut p, &mut h, &mut s, "staff:next");
        s.caret = 0;
        for _ in 0..8 {
            keys(&mut p, &mut h, &mut s, "dur:7 C G");
        }
        let starts = p.measure_starts(p.end_tick());
        let bars = pitch_resolver::measure_index(&starts, p.end_tick() - 1) + 1;
        assert_eq!(bars, 16);
        assert_eq!(p.staff(3).unwrap().notes.len(), 16);
        let finished = p.clone();
        let mut steps = 0;
        while h.undo(&mut p).is_some() {
            steps += 1;
        }
        assert_eq!(p, start, "undo all returns to the empty score");
        for _ in 0..steps {
            h.redo(&mut p).unwrap();
        }
        assert_eq!(p, finished, "redo all rebuilds the same score");
    }
}
