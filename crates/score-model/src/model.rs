//! The entities of a score. Everything is measured in ticks (960 per quarter note).
//!
//! A note stores its spelling, never its MIDI pitch: the pitch is computed by the
//! pitch resolver (see [`crate::resolve`]).

pub use pitch_resolver::{
    Accidental, Clef, ClefSign, KeySig, Ottava, Spelling, Step, TICKS_PER_QUARTER,
};

pub type Tick = i64;
pub type Id = u64;

/// Current version of the project file format.
pub const SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq)]
pub struct Project {
    pub title: String,
    pub tracks: Vec<Track>,
    pub tempo_map: Vec<TempoPoint>,
    pub meter_map: Vec<MeterChange>,
    pub key_map: Vec<KeyChange>,
    pub markers: Vec<Marker>,
    /// The next id to hand out. Ids are never reused.
    pub next_id: Id,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    pub id: Id,
    pub name: String,
    pub instrument: String,
    pub midi_channel: u8,
    /// Semitones from written to sounding pitch. 0 for concert-pitch instruments.
    pub transposition: i8,
    pub staves: Vec<Staff>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Staff {
    pub id: Id,
    pub clefs: Vec<ClefChange>,
    pub ottavas: Vec<OttavaSpan>,
    /// Kept sorted by (start, id).
    pub notes: Vec<Note>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Note {
    pub id: Id,
    pub start: Tick,
    pub len: Tick,
    pub spelling: Spelling,
    /// Show the resolved accidental in brackets. Display only: never changes pitch.
    pub courtesy: bool,
    pub velocity: u8,
    pub voice: u8,
    pub tie_forward: bool,
    pub tuplet: Option<Id>,
    pub articulations: Vec<Articulation>,
    /// Present only after a recording or import: how the note was actually played.
    pub played: Option<PlayedOffset>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Articulation {
    Staccato,
    Tenuto,
    Accent,
    Marcato,
}

impl Articulation {
    pub fn code(self) -> &'static str {
        match self {
            Articulation::Staccato => "staccato",
            Articulation::Tenuto => "tenuto",
            Articulation::Accent => "accent",
            Articulation::Marcato => "marcato",
        }
    }
    pub fn from_code(s: &str) -> Option<Articulation> {
        Some(match s {
            "staccato" => Articulation::Staccato,
            "tenuto" => Articulation::Tenuto,
            "accent" => Articulation::Accent,
            "marcato" => Articulation::Marcato,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayedOffset {
    pub start: Tick,
    pub len: Tick,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TempoPoint {
    pub tick: Tick,
    /// Quarter notes per minute.
    pub bpm: f64,
}

/// A meter change at the start of a measure (0-based).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MeterChange {
    pub measure: u32,
    pub numerator: u8,
    pub denominator: u8,
}

impl MeterChange {
    pub fn measure_ticks(&self) -> Tick {
        TICKS_PER_QUARTER * 4 * self.numerator as Tick / self.denominator as Tick
    }
}

/// A key change at the start of a measure (0-based).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyChange {
    pub measure: u32,
    pub key: KeySig,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClefChange {
    pub tick: Tick,
    pub clef: Clef,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OttavaSpan {
    pub kind: Ottava,
    pub start: Tick,
    pub end: Tick,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Marker {
    pub id: Id,
    pub tick: Tick,
    pub name: String,
}

impl Project {
    /// An empty piano project: one track with a grand staff, 4/4, C major, 120 bpm.
    pub fn new_piano(title: &str) -> Project {
        let track = Track {
            id: 1,
            name: "Piano".into(),
            instrument: "piano".into(),
            midi_channel: 0,
            transposition: 0,
            staves: vec![
                Staff {
                    id: 2,
                    clefs: vec![ClefChange {
                        tick: 0,
                        clef: Clef::TREBLE,
                    }],
                    ottavas: vec![],
                    notes: vec![],
                },
                Staff {
                    id: 3,
                    clefs: vec![ClefChange {
                        tick: 0,
                        clef: Clef::BASS,
                    }],
                    ottavas: vec![],
                    notes: vec![],
                },
            ],
        };
        Project {
            title: title.into(),
            tracks: vec![track],
            tempo_map: vec![TempoPoint {
                tick: 0,
                bpm: 120.0,
            }],
            meter_map: vec![MeterChange {
                measure: 0,
                numerator: 4,
                denominator: 4,
            }],
            key_map: vec![KeyChange {
                measure: 0,
                key: KeySig::new(0),
            }],
            markers: vec![],
            next_id: 4,
        }
    }

    /// Start ticks of measures from 0 until at least `until`, plus one more measure.
    pub fn measure_starts(&self, until: Tick) -> Vec<Tick> {
        let mut starts = vec![0];
        let mut tick = 0;
        let mut measure = 0u32;
        let mut meter = self.meter_at_measure(0);
        while tick <= until {
            if let Some(m) = self.meter_map.iter().find(|m| m.measure == measure) {
                meter = *m;
            }
            tick += meter.measure_ticks();
            measure += 1;
            starts.push(tick);
        }
        starts
    }

    fn meter_at_measure(&self, measure: u32) -> MeterChange {
        self.meter_map
            .iter()
            .filter(|m| m.measure <= measure)
            .max_by_key(|m| m.measure)
            .copied()
            .unwrap_or(MeterChange {
                measure: 0,
                numerator: 4,
                denominator: 4,
            })
    }

    /// Tick just after the last note ends (0 for an empty project).
    pub fn end_tick(&self) -> Tick {
        self.staves()
            .flat_map(|s| s.notes.iter())
            .map(|n| n.start + n.len)
            .max()
            .unwrap_or(0)
    }

    pub fn staves(&self) -> impl Iterator<Item = &Staff> {
        self.tracks.iter().flat_map(|t| t.staves.iter())
    }

    pub fn staff(&self, id: Id) -> Option<&Staff> {
        self.staves().find(|s| s.id == id)
    }

    pub fn staff_mut(&mut self, id: Id) -> Option<&mut Staff> {
        self.tracks
            .iter_mut()
            .flat_map(|t| t.staves.iter_mut())
            .find(|s| s.id == id)
    }

    /// The track and staff that hold a note.
    pub fn find_note(&self, id: Id) -> Option<(&Track, &Staff, &Note)> {
        self.tracks.iter().find_map(|t| {
            t.staves
                .iter()
                .find_map(|s| s.notes.iter().find(|n| n.id == id).map(|n| (t, s, n)))
        })
    }

    pub fn note(&self, id: Id) -> Option<&Note> {
        self.find_note(id).map(|(_, _, n)| n)
    }

    /// The track that owns a staff.
    pub fn track_of_staff(&self, staff_id: Id) -> Option<&Track> {
        self.tracks
            .iter()
            .find(|t| t.staves.iter().any(|s| s.id == staff_id))
    }

    /// The key in force at a tick.
    pub fn key_at(&self, tick: Tick) -> KeySig {
        let starts = self.measure_starts(tick);
        let measure = pitch_resolver::measure_index(&starts, tick) as u32;
        self.key_map
            .iter()
            .filter(|k| k.measure <= measure)
            .max_by_key(|k| k.measure)
            .map(|k| k.key)
            .unwrap_or_default()
    }
}

impl Staff {
    pub fn sort_notes(&mut self) {
        self.notes.sort_by_key(|n| (n.start, n.id));
    }

    pub fn clef_at(&self, tick: Tick) -> Clef {
        self.clefs
            .iter()
            .filter(|c| c.tick <= tick)
            .max_by_key(|c| c.tick)
            .map(|c| c.clef)
            .unwrap_or(Clef::TREBLE)
    }
}

impl Note {
    /// A plain note with default velocity 80, voice 1, nothing attached.
    pub fn new(id: Id, start: Tick, len: Tick, spelling: Spelling) -> Note {
        Note {
            id,
            start,
            len,
            spelling,
            courtesy: false,
            velocity: 80,
            voice: 1,
            tie_forward: false,
            tuplet: None,
            articulations: vec![],
            played: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const Q: Tick = TICKS_PER_QUARTER;

    #[test]
    fn new_piano_has_a_grand_staff() {
        let p = Project::new_piano("Sketch");
        assert_eq!(p.tracks.len(), 1);
        assert_eq!(p.tracks[0].staves.len(), 2);
        assert_eq!(p.staff(2).unwrap().clef_at(0), Clef::TREBLE);
        assert_eq!(p.staff(3).unwrap().clef_at(0), Clef::BASS);
        assert!(p.next_id > 3);
    }

    #[test]
    fn measure_starts_follow_the_meter_map() {
        let mut p = Project::new_piano("");
        assert_eq!(p.measure_starts(5 * Q)[..3], [0, 4 * Q, 8 * Q]);
        p.meter_map.push(MeterChange {
            measure: 1,
            numerator: 3,
            denominator: 4,
        });
        p.meter_map.push(MeterChange {
            measure: 2,
            numerator: 6,
            denominator: 8,
        });
        let s = p.measure_starts(12 * Q);
        assert_eq!(s[..5], [0, 4 * Q, 7 * Q, 10 * Q, 13 * Q]);
        assert!(*s.last().unwrap() > 12 * Q);
    }

    #[test]
    fn key_lookup_by_measure() {
        let mut p = Project::new_piano("");
        p.key_map.push(KeyChange {
            measure: 2,
            key: KeySig::new(-1),
        });
        assert_eq!(p.key_at(0).fifths, 0);
        assert_eq!(p.key_at(8 * Q - 1).fifths, 0);
        assert_eq!(p.key_at(8 * Q).fifths, -1);
        assert_eq!(p.key_at(100 * Q).fifths, -1);
    }
}
