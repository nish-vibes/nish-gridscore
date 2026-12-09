//! Proportional layout for the Edit view.
//!
//! Time runs left to right at a constant rate (x = tick × zoom, applied by the renderer). This
//! crate decides everything vertical and every glyph: which staff row each note sits on, the
//! notehead, stem, flags, dots and ledger lines, which accidental is drawn, and the ♯/♭ mark
//! on the MIDI bar. The bar and the notehead share the same row, so they can never disagree.
//!
//! Staff positions: 0 is the middle line, +1 is one row (a space) up, +2 the next line.
//! The five lines are at -4, -2, 0, 2 and 4.

use pitch_resolver::{Accidental, Clef, ClefSign, Step};
use score_model::json::{int, obj, string, Value};
use score_model::resolve::resolve_staff_by_id;
use score_model::{Note, Project, Staff, Tick, TICKS_PER_QUARTER};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Head {
    Black,
    Half,
    Whole,
}

impl Head {
    fn code(self) -> &'static str {
        match self {
            Head::Black => "black",
            Head::Half => "half",
            Head::Whole => "whole",
        }
    }
}

/// A drawn accidental: the glyph and whether it is a courtesy (bracketed) one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShownAccidental {
    pub accidental: Accidental,
    pub courtesy: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stem {
    pub up: bool,
    /// From the notehead centre to the stem end, in staff positions (2 per space).
    pub length: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NoteView {
    pub id: u64,
    /// Display name of the sounding spelling, for example "D♯5" (carried and key accidentals included).
    pub name: String,
    pub start: Tick,
    pub len: Tick,
    pub position: i32,
    pub midi: i32,
    pub alteration: i8,
    /// The mark on the MIDI bar: "#", "b", "x" or "bb". Empty for a natural pitch.
    pub mark: &'static str,
    pub accidental: Option<ShownAccidental>,
    pub head: Head,
    pub dots: u8,
    pub flags: u8,
    pub stem: Option<Stem>,
    /// Positions of the ledger lines this note needs (outside the five staff lines).
    pub ledgers: Vec<i32>,
    pub velocity: u8,
    pub tie: bool,
    /// Played start and length offsets in ticks, when the note was recorded or imported.
    pub played: Option<(Tick, Tick)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StaffView {
    pub id: u64,
    pub track: u64,
    /// Clef changes as (tick, clef).
    pub clefs: Vec<(Tick, Clef)>,
    pub notes: Vec<NoteView>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MeasureView {
    pub index: usize,
    pub start: Tick,
    pub len: Tick,
    /// Time signature drawn at this measure, when it changes here (always on the first).
    pub meter: Option<(u8, u8)>,
    /// Key drawn at this measure, when it changes here.
    pub key: Option<i8>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct View {
    pub title: String,
    pub end_tick: Tick,
    pub measures: Vec<MeasureView>,
    pub staves: Vec<StaffView>,
}

/// Duration glyph for a length in ticks: notehead, dots and flags. Lengths that are not a plain
/// or dotted value get the nearest shorter one (full notation with ties comes later).
pub fn duration_glyph(len: Tick) -> (Head, u8, u8) {
    let q = TICKS_PER_QUARTER;
    // (base length, head, flags), longest first.
    let bases: [(Tick, Head, u8); 6] = [
        (4 * q, Head::Whole, 0),
        (2 * q, Head::Half, 0),
        (q, Head::Black, 0),
        (q / 2, Head::Black, 1),
        (q / 4, Head::Black, 2),
        (q / 8, Head::Black, 3),
    ];
    for (base, head, flags) in bases {
        if len >= base + base / 2 + base / 4 && len < 2 * base {
            return (head, 2, flags);
        }
        if len >= base + base / 2 && len < 2 * base {
            return (head, 1, flags);
        }
        if len >= base {
            return (head, 0, flags);
        }
    }
    (Head::Black, 0, 4)
}

/// Stem direction and length: notes on or above the middle line get stems down. A note far
/// outside the staff gets a stem long enough to reach the middle line.
pub fn stem_for(position: i32, head: Head) -> Option<Stem> {
    if head == Head::Whole {
        return None;
    }
    let up = position < 0;
    let reach_middle = position.abs();
    Some(Stem {
        up,
        length: reach_middle.max(7),
    })
}

/// Ledger line positions for a note at `position`.
pub fn ledgers_for(position: i32) -> Vec<i32> {
    if position >= 6 {
        (6..=position).step_by(2).collect()
    } else if position <= -6 {
        (position..=-6).filter(|p| p % 2 == 0).collect()
    } else {
        Vec::new()
    }
}

/// Bar mark for an alteration.
pub fn mark_for(alteration: i8) -> &'static str {
    match alteration {
        2 => "x",
        1 => "#",
        -1 => "b",
        -2 => "bb",
        _ => "",
    }
}

/// Positions of the key signature accidentals on a staff with this clef.
pub fn key_signature(fifths: i8, clef: Clef) -> Vec<(Accidental, i32)> {
    // Treble positions in the conventional order.
    const SHARPS: [i32; 7] = [4, 1, 5, 2, -1, 3, 0];
    const FLATS: [i32; 7] = [0, 3, -1, 2, -2, 1, -3];
    let f5 = pitch_resolver::Spelling::new(Step::F, 5, None);
    let diff = clef.position(f5) - Clef::TREBLE.position(f5);
    let shift = (diff + 3).rem_euclid(7) - 3;
    let n = fifths.unsigned_abs().min(7) as usize;
    if fifths > 0 {
        SHARPS[..n]
            .iter()
            .map(|p| (Accidental::Sharp, p + shift))
            .collect()
    } else {
        FLATS[..n]
            .iter()
            .map(|p| (Accidental::Flat, p + shift))
            .collect()
    }
}

fn note_view(n: &Note, clef: Clef, midi: i32, alteration: i8) -> NoteView {
    let position = clef.position(n.spelling);
    let (head, dots, flags) = duration_glyph(n.len);
    let accidental = match (n.spelling.accidental, n.courtesy) {
        (Some(a), _) => Some(ShownAccidental {
            accidental: a,
            courtesy: false,
        }),
        (None, true) => Accidental::from_alteration(alteration).map(|a| ShownAccidental {
            accidental: a,
            courtesy: true,
        }),
        (None, false) => None,
    };
    let shown = Accidental::from_alteration(alteration)
        .filter(|a| *a != Accidental::Natural)
        .map(|a| a.symbol())
        .unwrap_or("");
    NoteView {
        id: n.id,
        name: format!("{}{}{}", n.spelling.step.letter(), shown, n.spelling.octave),
        start: n.start,
        len: n.len,
        position,
        midi,
        alteration,
        mark: mark_for(alteration),
        accidental,
        head,
        dots,
        flags,
        stem: stem_for(position, head),
        ledgers: ledgers_for(position),
        velocity: n.velocity,
        tie: n.tie_forward,
        played: n.played.map(|p| (p.start, p.len)),
    }
}

fn staff_view(project: &Project, track: u64, staff: &Staff) -> StaffView {
    let resolved = resolve_staff_by_id(project, staff);
    let notes = staff
        .notes
        .iter()
        .map(|n| {
            let r = resolved[&n.id];
            note_view(n, staff.clef_at(n.start), r.midi, r.alteration)
        })
        .collect();
    let mut clefs: Vec<(Tick, Clef)> = staff.clefs.iter().map(|c| (c.tick, c.clef)).collect();
    clefs.sort_by_key(|(t, _)| *t);
    if clefs.first().map(|(t, _)| *t) != Some(0) {
        clefs.insert(0, (0, Clef::TREBLE));
    }
    StaffView {
        id: staff.id,
        track,
        clefs,
        notes,
    }
}

/// Lays out the whole project. `min_measures` pads an empty or short score so there is room to write.
pub fn layout(project: &Project, min_measures: usize) -> View {
    let end_tick = project.end_tick();
    let mut starts = project.measure_starts(end_tick);
    while starts.len() < min_measures + 1 {
        let last = *starts.last().expect("at least one start");
        starts = project.measure_starts(last);
    }
    let mut measures = Vec::new();
    let mut last_meter = None;
    let mut last_key = None;
    for (i, w) in starts.windows(2).enumerate() {
        let (start, next) = (w[0], w[1]);
        let meter = project
            .meter_map
            .iter()
            .filter(|m| m.measure as usize <= i)
            .max_by_key(|m| m.measure);
        let meter = meter
            .map(|m| (m.numerator, m.denominator))
            .unwrap_or((4, 4));
        let key = project.key_at(start).fifths;
        measures.push(MeasureView {
            index: i,
            start,
            len: next - start,
            meter: (last_meter != Some(meter)).then_some(meter),
            key: (last_key != Some(key) && (i > 0 || key != 0)).then_some(key),
        });
        last_meter = Some(meter);
        last_key = Some(key);
    }
    let staves = project
        .tracks
        .iter()
        .flat_map(|t| t.staves.iter().map(move |s| (t.id, s)))
        .map(|(t, s)| staff_view(project, t, s))
        .collect();
    View {
        title: project.title.clone(),
        end_tick,
        measures,
        staves,
    }
}

// JSON for the UI.

fn acc_code(a: Accidental) -> &'static str {
    a.code()
}

fn clef_json(c: Clef) -> Value {
    let sign = match c.sign {
        ClefSign::G => "G",
        ClefSign::F => "F",
        ClefSign::C => "C",
    };
    obj(vec![
        ("sign", string(sign)),
        ("line", int(c.line as i64)),
        ("octave", int(c.octave_shift as i64)),
    ])
}

impl View {
    /// Compact JSON for the renderer. Field names are short because a long score has many notes.
    pub fn to_json(&self) -> Value {
        let measures = self
            .measures
            .iter()
            .map(|m| {
                let mut f = vec![("start", int(m.start)), ("len", int(m.len))];
                if let Some((n, d)) = m.meter {
                    f.push(("meter", Value::Array(vec![int(n as i64), int(d as i64)])));
                }
                if let Some(k) = m.key {
                    f.push(("key", int(k as i64)));
                }
                obj(f)
            })
            .collect();
        let staves = self
            .staves
            .iter()
            .map(|s| {
                let clef0 = s.clefs.first().map(|(_, c)| *c).unwrap_or(Clef::TREBLE);
                let keysig: Vec<Value> = self
                    .measures
                    .first()
                    .and_then(|m| m.key)
                    .map(|k| key_signature(k, clef0))
                    .unwrap_or_default()
                    .into_iter()
                    .map(|(a, p)| Value::Array(vec![string(acc_code(a)), int(p as i64)]))
                    .collect();
                let notes = s
                    .notes
                    .iter()
                    .map(|n| {
                        let mut f = vec![
                            ("id", int(n.id as i64)),
                            ("name", string(&n.name)),
                            ("t", int(n.start)),
                            ("len", int(n.len)),
                            ("pos", int(n.position as i64)),
                            ("midi", int(n.midi as i64)),
                            ("vel", int(n.velocity as i64)),
                            ("head", string(n.head.code())),
                        ];
                        if !n.mark.is_empty() {
                            f.push(("mark", string(n.mark)));
                        }
                        if let Some(a) = n.accidental {
                            f.push(("acc", string(acc_code(a.accidental))));
                            if a.courtesy {
                                f.push(("courtesy", Value::Bool(true)));
                            }
                        }
                        if n.dots > 0 {
                            f.push(("dots", int(n.dots as i64)));
                        }
                        if n.flags > 0 {
                            f.push(("flags", int(n.flags as i64)));
                        }
                        if let Some(st) = n.stem {
                            f.push((
                                "stem",
                                int(if st.up {
                                    st.length as i64
                                } else {
                                    -(st.length as i64)
                                }),
                            ));
                        }
                        if !n.ledgers.is_empty() {
                            f.push((
                                "ledgers",
                                Value::Array(n.ledgers.iter().map(|p| int(*p as i64)).collect()),
                            ));
                        }
                        if n.tie {
                            f.push(("tie", Value::Bool(true)));
                        }
                        if let Some((s, l)) = n.played {
                            f.push(("played", Value::Array(vec![int(s), int(l)])));
                        }
                        obj(f)
                    })
                    .collect();
                obj(vec![
                    ("id", int(s.id as i64)),
                    ("track", int(s.track as i64)),
                    (
                        "clefs",
                        Value::Array(
                            s.clefs
                                .iter()
                                .map(|(t, c)| obj(vec![("t", int(*t)), ("clef", clef_json(*c))]))
                                .collect(),
                        ),
                    ),
                    ("keysig", Value::Array(keysig)),
                    ("notes", Value::Array(notes)),
                ])
            })
            .collect();
        obj(vec![
            ("title", string(&self.title)),
            ("tpq", int(TICKS_PER_QUARTER)),
            ("end", int(self.end_tick)),
            ("measures", Value::Array(measures)),
            ("staves", Value::Array(staves)),
        ])
    }
}

#[cfg(test)]
mod tests;
