//! Pitch resolver: turns written notes into MIDI pitches.
//!
//! A note stores only its spelling (step, octave, written accidental). Its pitch is
//! computed here, from these rules, in this order:
//!
//! 1. The note's own written accidental, if it has one.
//! 2. Otherwise an earlier written accidental on the same row (step and octave),
//!    on the same staff, in the same measure.
//! 3. Otherwise, if the note is tied from an earlier note (on the same row, ending where
//!    this one starts), it keeps that note's alteration. This is how an accidental
//!    crosses a barline.
//! 4. Otherwise the key signature in force at the note.
//!
//! Then the clef's octave shift, any ottava span (8va, 8vb, 15ma, 15mb) and the
//! instrument's transposition are added.
//!
//! Courtesy accidentals are display only. They are not an input here and never change pitch.
//! The resolver is a pure function: same input, same output.

pub mod music;

pub use music::*;

use std::collections::HashMap;

/// One note on a staff, as the resolver needs it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoteIn {
    pub id: u64,
    pub start: i64,
    pub len: i64,
    pub spelling: Spelling,
    pub tie_forward: bool,
}

/// An ottava span: notes starting in `start..end` are shifted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OttavaSpan {
    pub kind: Ottava,
    pub start: i64,
    pub end: i64,
}

/// Everything about a staff that affects pitch, apart from its notes.
#[derive(Debug, Clone, Copy)]
pub struct StaffContext<'a> {
    /// Start tick of every measure, ascending. The first is 0.
    pub measure_starts: &'a [i64],
    /// Key changes as (tick, key), ascending. Before the first change the key is C major.
    pub keys: &'a [(i64, KeySig)],
    /// Clef changes as (tick, clef), ascending. Before the first change the clef is treble.
    pub clefs: &'a [(i64, Clef)],
    pub ottavas: &'a [OttavaSpan],
    /// Semitones from written to sounding pitch (-2 for a B-flat clarinet). 0 for concert pitch.
    pub transposition: i8,
}

/// Where a note's alteration came from. The Inspector shows this as "why sharp".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// Written on the note itself.
    Written,
    /// Carried from an earlier written accidental in the same measure.
    Carried { from: u64 },
    /// Kept from the note it is tied from.
    Tied { from: u64 },
    /// Given by the key signature.
    KeySignature,
    /// No accidental applies: the plain white key.
    Natural,
}

/// The result for one note.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Resolved {
    pub id: u64,
    /// Sounding MIDI pitch. Can fall outside 0..=127 for extreme notes; see `in_midi_range`.
    pub midi: i32,
    /// Alteration in semitones applied to the step (-2 to +2).
    pub alteration: i8,
    pub source: Source,
    /// Semitones added by clef octave, ottava and transposition together.
    pub shift: i32,
}

impl Resolved {
    pub fn in_midi_range(&self) -> bool {
        (0..=127).contains(&self.midi)
    }
}

/// Index of the measure containing `tick`.
pub fn measure_index(measure_starts: &[i64], tick: i64) -> usize {
    match measure_starts.binary_search(&tick) {
        Ok(i) => i,
        Err(0) => 0,
        Err(i) => i - 1,
    }
}

/// The value in force at `tick` in an ascending list of changes.
fn at<T: Copy>(changes: &[(i64, T)], tick: i64, default: T) -> T {
    let i = changes.partition_point(|(t, _)| *t <= tick);
    if i == 0 {
        default
    } else {
        changes[i - 1].1
    }
}

/// Resolves every note on one staff. The result is in the same order as `notes`.
pub fn resolve_staff(notes: &[NoteIn], ctx: &StaffContext) -> Vec<Resolved> {
    // Visit notes in time order; ties and carried accidentals only look backwards.
    let mut order: Vec<usize> = (0..notes.len()).collect();
    order.sort_by_key(|&i| (notes[i].start, notes[i].id));

    let mut out: Vec<Option<Resolved>> = vec![None; notes.len()];
    // (measure, step, octave) -> (alteration, note id) of the latest earlier written accidental.
    type Row = (usize, Step, i8);
    type Mark = (i8, u64);
    let mut carried: HashMap<Row, Mark> = HashMap::new();
    // Written accidentals of the notes at the current start tick, added to `carried` once the tick is done,
    // so notes sharing a start do not affect each other.
    let mut pending: Vec<(Row, Mark)> = Vec::new();
    // (end tick, step, octave) -> (alteration, note id) for notes that tie forward.
    let mut ties: HashMap<(i64, Step, i8), Mark> = HashMap::new();
    let mut current_start = i64::MIN;

    for &i in &order {
        let n = notes[i];
        if n.start != current_start {
            carried.extend(pending.drain(..));
            current_start = n.start;
        }
        let measure = measure_index(ctx.measure_starts, n.start);
        let row = (measure, n.spelling.step, n.spelling.octave);

        let (alteration, source) = if let Some(acc) = n.spelling.accidental {
            pending.push((row, (acc.alteration(), n.id)));
            (acc.alteration(), Source::Written)
        } else if let Some(&(alt, from)) = carried.get(&row) {
            (alt, Source::Carried { from })
        } else if let Some(&(alt, from)) = ties.get(&(n.start, n.spelling.step, n.spelling.octave))
        {
            (alt, Source::Tied { from })
        } else {
            let key = at(ctx.keys, n.start, KeySig::default());
            match key.alteration(n.spelling.step) {
                0 => (0, Source::Natural),
                alt => (alt, Source::KeySignature),
            }
        };

        if n.tie_forward {
            ties.insert(
                (n.start + n.len, n.spelling.step, n.spelling.octave),
                (alteration, n.id),
            );
        }

        let clef = at(ctx.clefs, n.start, Clef::TREBLE);
        let ottava: i32 = ctx
            .ottavas
            .iter()
            .filter(|o| o.start <= n.start && n.start < o.end)
            .map(|o| o.kind.semitones())
            .sum();
        let shift = clef.octave_shift as i32 * 12 + ottava + ctx.transposition as i32;
        let midi = n.spelling.midi_with(alteration) + shift;
        out[i] = Some(Resolved {
            id: n.id,
            midi,
            alteration,
            source,
            shift,
        });
    }
    out.into_iter()
        .map(|r| r.expect("every note resolved"))
        .collect()
}

/// The alteration a note would get with no accidental of its own written on it.
/// Used to decide whether an accidental needs to be written.
pub fn implied_alteration(notes: &[NoteIn], index: usize, ctx: &StaffContext) -> i8 {
    let mut probe = notes.to_vec();
    probe[index].spelling.accidental = None;
    resolve_staff(&probe, ctx)[index].alteration
}

#[cfg(test)]
mod tests;
