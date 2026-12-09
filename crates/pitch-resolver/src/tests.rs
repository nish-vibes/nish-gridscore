use super::*;

const Q: i64 = TICKS_PER_QUARTER;
const BAR: i64 = 4 * Q;

fn measures(n: usize) -> Vec<i64> {
    (0..n as i64).map(|i| i * BAR).collect()
}

/// Parses "F#5", "Bb4", "En4", "E4" into a spelling.
fn sp(s: &str) -> Spelling {
    let mut chars = s.chars();
    let step = Step::from_letter(chars.next().unwrap()).unwrap();
    let rest: String = chars.collect();
    let digits_at = rest.find(|c: char| c.is_ascii_digit() || c == '-').unwrap();
    let (acc, oct) = rest.split_at(digits_at);
    let accidental = if acc.is_empty() {
        None
    } else {
        Some(Accidental::from_code(acc).unwrap())
    };
    Spelling::new(step, oct.parse().unwrap(), accidental)
}

fn note(id: u64, start: i64, len: i64, s: &str) -> NoteIn {
    NoteIn {
        id,
        start,
        len,
        spelling: sp(s),
        tie_forward: false,
    }
}

fn tied(id: u64, start: i64, len: i64, s: &str) -> NoteIn {
    NoteIn {
        tie_forward: true,
        ..note(id, start, len, s)
    }
}

struct Fixture {
    measures: Vec<i64>,
    keys: Vec<(i64, KeySig)>,
    clefs: Vec<(i64, Clef)>,
    ottavas: Vec<OttavaSpan>,
    transposition: i8,
}

impl Fixture {
    fn new() -> Fixture {
        Fixture {
            measures: measures(8),
            keys: vec![],
            clefs: vec![],
            ottavas: vec![],
            transposition: 0,
        }
    }
    fn key(mut self, fifths: i8) -> Fixture {
        self.keys.push((0, KeySig::new(fifths)));
        self
    }
    fn run(&self, notes: &[NoteIn]) -> Vec<Resolved> {
        let ctx = StaffContext {
            measure_starts: &self.measures,
            keys: &self.keys,
            clefs: &self.clefs,
            ottavas: &self.ottavas,
            transposition: self.transposition,
        };
        resolve_staff(notes, &ctx)
    }
    fn midis(&self, notes: &[NoteIn]) -> Vec<i32> {
        self.run(notes).iter().map(|r| r.midi).collect()
    }
}

// Rule 1: the written accidental.

#[test]
fn plain_notes_in_c_major() {
    let f = Fixture::new();
    assert_eq!(
        f.midis(&[
            note(1, 0, Q, "C4"),
            note(2, Q, Q, "E4"),
            note(3, 2 * Q, Q, "G4")
        ]),
        [60, 64, 67]
    );
    assert_eq!(f.run(&[note(1, 0, Q, "C4")])[0].source, Source::Natural);
}

#[test]
fn written_accidentals() {
    let f = Fixture::new();
    let r = f.run(&[
        note(1, 0, Q, "F#4"),
        note(2, Q, Q, "Bb4"),
        note(3, 2 * Q, Q, "Cx4"),
        note(4, 3 * Q, Q, "Ebb4"),
    ]);
    assert_eq!(
        r.iter().map(|r| r.midi).collect::<Vec<_>>(),
        [66, 70, 62, 62]
    );
    assert!(r.iter().all(|r| r.source == Source::Written));
}

#[test]
fn written_natural_cancels_the_key() {
    let f = Fixture::new().key(1);
    let r = f.run(&[note(1, 0, Q, "Fn4")]);
    assert_eq!(r[0].midi, 65);
    assert_eq!(r[0].source, Source::Written);
}

// Rule 2: accidental carried through the measure.

#[test]
fn accidental_carries_to_later_notes_in_the_measure() {
    let f = Fixture::new();
    let r = f.run(&[
        note(1, 0, Q, "D#5"),
        note(2, Q, Q, "E5"),
        note(3, 2 * Q, Q, "D5"),
    ]);
    assert_eq!(r[2].midi, 75);
    assert_eq!(r[2].source, Source::Carried { from: 1 });
}

#[test]
fn carry_stops_at_the_barline() {
    let f = Fixture::new();
    assert_eq!(
        f.midis(&[note(1, 3 * Q, Q, "D#5"), note(2, BAR, Q, "D5")]),
        [75, 74]
    );
}

#[test]
fn carry_is_per_octave() {
    let f = Fixture::new();
    assert_eq!(
        f.midis(&[
            note(1, 0, Q, "F#4"),
            note(2, Q, Q, "F5"),
            note(3, 2 * Q, Q, "F4")
        ]),
        [66, 77, 66]
    );
}

#[test]
fn carry_uses_the_latest_earlier_accidental() {
    let f = Fixture::new();
    let r = f.run(&[
        note(1, 0, Q, "F#4"),
        note(2, Q, Q, "Fn4"),
        note(3, 2 * Q, Q, "F4"),
    ]);
    assert_eq!(r[2].midi, 65);
    assert_eq!(r[2].source, Source::Carried { from: 2 });
}

#[test]
fn carry_beats_the_key() {
    // E minor (F#), F natural written, later F stays natural.
    let f = Fixture::new().key(1);
    assert_eq!(
        f.midis(&[note(1, 0, Q, "Fn4"), note(2, 2 * Q, Q, "F4")]),
        [65, 65]
    );
}

#[test]
fn notes_at_the_same_start_do_not_carry_to_each_other() {
    let f = Fixture::new();
    // A chord with F#4 and an F4 on the same tick: the F4 has no earlier accidental.
    let r = f.run(&[note(1, 0, Q, "F#4"), note(2, 0, Q, "F4")]);
    assert_eq!(r[1].midi, 65);
    // But a later note picks it up.
    let r = f.run(&[
        note(1, 0, Q, "F#4"),
        note(2, 0, Q, "A4"),
        note(3, Q, Q, "F4"),
    ]);
    assert_eq!(r[2].midi, 66);
}

#[test]
fn input_order_does_not_matter() {
    let f = Fixture::new();
    let forwards = [
        note(1, 0, Q, "C#5"),
        note(2, Q, Q, "C5"),
        note(3, BAR, Q, "C5"),
    ];
    let mut backwards = forwards;
    backwards.reverse();
    let a = f.midis(&forwards);
    let mut b = f.midis(&backwards);
    b.reverse();
    assert_eq!(a, b);
    assert_eq!(a, [73, 73, 72]);
}

#[test]
fn measures_of_different_lengths() {
    // A 3/4 bar then a 4/4 bar.
    let mut f = Fixture::new();
    f.measures = vec![0, 3 * Q, 7 * Q];
    assert_eq!(
        f.midis(&[
            note(1, 2 * Q, Q, "G#4"),
            note(2, 3 * Q, Q, "G4"),
            note(3, 6 * Q, Q, "G4")
        ]),
        [68, 67, 67]
    );
}

// Rule 3: ties across the barline.

#[test]
fn tie_keeps_the_accidental_across_the_barline() {
    let f = Fixture::new();
    let r = f.run(&[
        tied(1, 3 * Q, Q, "F#4"),
        note(2, BAR, Q, "F4"),
        note(3, BAR + Q, Q, "F4"),
    ]);
    assert_eq!(r[1].midi, 66);
    assert_eq!(r[1].source, Source::Tied { from: 1 });
    // The tie does not carry on to the next untied note in the new measure.
    assert_eq!(r[2].midi, 65);
}

#[test]
fn chain_of_ties_keeps_the_accidental() {
    let f = Fixture::new();
    let r = f.run(&[
        tied(1, 3 * Q, Q, "Bb4"),
        tied(2, BAR, 2 * Q, "B4"),
        note(3, BAR + 2 * Q, Q, "B4"),
    ]);
    assert_eq!(r.iter().map(|r| r.midi).collect::<Vec<_>>(), [70, 70, 70]);
    assert_eq!(r[2].source, Source::Tied { from: 2 });
}

#[test]
fn tie_keeps_a_key_or_carried_alteration_too() {
    // The tied-from note got its sharp by carry; the tied-to note keeps it.
    let f = Fixture::new();
    let r = f.run(&[
        note(1, 0, Q, "C#5"),
        tied(2, 3 * Q, Q, "C5"),
        note(3, BAR, Q, "C5"),
    ]);
    assert_eq!(r[2].midi, 73);
}

#[test]
fn tie_needs_the_same_row_and_touching_notes() {
    let f = Fixture::new();
    // Different octave: not a tie.
    assert_eq!(
        f.midis(&[tied(1, 3 * Q, Q, "F#4"), note(2, BAR, Q, "F5")])[1],
        77
    );
    // A gap between the notes: not a tie.
    assert_eq!(
        f.midis(&[tied(1, 2 * Q, Q, "F#4"), note(2, BAR, Q, "F4")])[1],
        65
    );
}

#[test]
fn a_written_accidental_on_the_tied_note_wins() {
    let f = Fixture::new();
    assert_eq!(
        f.midis(&[tied(1, 3 * Q, Q, "F#4"), note(2, BAR, Q, "Fn4")])[1],
        65
    );
}

#[test]
fn carry_in_the_new_measure_beats_the_tie() {
    // Doc order: an earlier accidental in the same measure comes before the tie.
    let f = Fixture::new();
    let notes = [
        note(1, BAR, Q / 2, "Fn4"),
        tied(2, 3 * Q, Q + Q / 2, "F#4"),
        note(3, BAR + Q / 2, Q, "F4"),
    ];
    // Note 2 ends at BAR + Q/2, where note 3 starts; note 1 (F natural) is earlier in measure 2.
    assert_eq!(f.midis(&notes)[2], 65);
}

// Rule 4: the key signature.

#[test]
fn key_signature_applies_when_nothing_else_does() {
    let f = Fixture::new().key(1);
    let r = f.run(&[
        note(1, 0, Q, "F#4"),
        note(2, BAR, Q, "F5"),
        note(3, BAR + Q, Q, "C5"),
    ]);
    assert_eq!(r[1].midi, 78);
    assert_eq!(r[1].source, Source::KeySignature);
    assert_eq!(r[2].source, Source::Natural);
}

#[test]
fn flat_keys() {
    let f = Fixture::new().key(-3); // E-flat major: Bb Eb Ab
    assert_eq!(
        f.midis(&[
            note(1, 0, Q, "B4"),
            note(2, Q, Q, "E4"),
            note(3, 2 * Q, Q, "A4"),
            note(4, 3 * Q, Q, "D4")
        ]),
        [70, 63, 68, 62]
    );
}

#[test]
fn key_change_mid_piece() {
    let mut f = Fixture::new();
    f.keys = vec![(0, KeySig::new(0)), (2 * BAR, KeySig::new(2))];
    assert_eq!(
        f.midis(&[note(1, BAR, Q, "C5"), note(2, 2 * BAR, Q, "C5")]),
        [72, 73]
    );
}

#[test]
fn every_key_and_step() {
    let f0 = Fixture::new();
    for fifths in -7..=7 {
        let mut f = Fixture::new();
        f.keys = vec![(0, KeySig::new(fifths))];
        for step in Step::ALL {
            let s = Spelling::new(step, 4, None);
            let got = f.midis(&[NoteIn {
                id: 1,
                start: 0,
                len: Q,
                spelling: s,
                tie_forward: false,
            }])[0];
            let base = f0.midis(&[NoteIn {
                id: 1,
                start: 0,
                len: Q,
                spelling: s,
                tie_forward: false,
            }])[0];
            assert_eq!(
                got - base,
                KeySig::new(fifths).alteration(step) as i32,
                "key {fifths} step {step:?}"
            );
        }
    }
}

// Clef, ottava and transposition.

#[test]
fn clef_changes_row_not_pitch() {
    let mut f = Fixture::new();
    f.clefs = vec![(0, Clef::BASS)];
    assert_eq!(f.midis(&[note(1, 0, Q, "C4")]), [60]);
}

#[test]
fn octave_clef_shifts_pitch() {
    let mut f = Fixture::new();
    f.clefs = vec![(0, Clef::TREBLE), (BAR, Clef::TREBLE_8VB)];
    assert_eq!(
        f.midis(&[note(1, 0, Q, "C5"), note(2, BAR, Q, "C5")]),
        [72, 60]
    );
}

#[test]
fn ottava_spans() {
    let mut f = Fixture::new();
    f.ottavas = vec![
        OttavaSpan {
            kind: Ottava::Up8,
            start: Q,
            end: 2 * Q,
        },
        OttavaSpan {
            kind: Ottava::Down15,
            start: BAR,
            end: 2 * BAR,
        },
    ];
    let r = f.run(&[
        note(1, 0, Q, "C5"),
        note(2, Q, Q, "C5"),
        note(3, 2 * Q, Q, "C5"),
        note(4, BAR, Q, "C5"),
    ]);
    assert_eq!(
        r.iter().map(|r| r.midi).collect::<Vec<_>>(),
        [72, 84, 72, 48]
    );
    assert_eq!(r[1].shift, 12);
}

#[test]
fn ottava_does_not_change_accidental_rules() {
    let mut f = Fixture::new();
    f.ottavas = vec![OttavaSpan {
        kind: Ottava::Up8,
        start: Q,
        end: BAR,
    }];
    // The written F# carries to the F under the 8va, which then sounds an octave up.
    assert_eq!(
        f.midis(&[note(1, 0, Q, "F#5"), note(2, Q, Q, "F5")]),
        [78, 90]
    );
}

#[test]
fn transposition_is_added_last() {
    let mut f = Fixture::new().key(2);
    f.transposition = -2; // B-flat clarinet: written D sounds C
    let r = f.run(&[note(1, 0, Q, "D5"), note(2, Q, Q, "F5")]);
    assert_eq!(r[0].midi, 72);
    assert_eq!(r[1].midi, 76); // written F# (key) sounds E
    assert_eq!(r[1].shift, -2);
}

#[test]
fn all_shifts_together() {
    let mut f = Fixture::new();
    f.clefs = vec![(0, Clef::TREBLE_8VB)];
    f.ottavas = vec![OttavaSpan {
        kind: Ottava::Up15,
        start: 0,
        end: BAR,
    }];
    f.transposition = 7;
    let r = f.run(&[note(1, 0, Q, "C4")]);
    assert_eq!(r[0].shift, -12 + 24 + 7);
    assert_eq!(r[0].midi, 60 + 19);
}

#[test]
fn range_flag() {
    let f = Fixture::new();
    assert!(f.run(&[note(1, 0, Q, "G9")])[0].in_midi_range());
    assert!(!f.run(&[note(1, 0, Q, "A9")])[0].in_midi_range());
    assert!(!f.run(&[note(1, 0, Q, "Cb-1")])[0].in_midi_range());
}

// Helpers.

#[test]
fn implied_alteration_ignores_the_notes_own_accidental() {
    let fx = Fixture::new().key(1);
    let notes = [
        note(1, 0, Q, "D#5"),
        note(2, Q, Q, "D#5"),
        note(3, 2 * Q, Q, "Fn4"),
    ];
    let ctx = StaffContext {
        measure_starts: &fx.measures,
        keys: &fx.keys,
        clefs: &fx.clefs,
        ottavas: &fx.ottavas,
        transposition: 0,
    };
    assert_eq!(implied_alteration(&notes, 0, &ctx), 0);
    assert_eq!(implied_alteration(&notes, 1, &ctx), 1); // carried from note 1: the sharp is redundant
    assert_eq!(implied_alteration(&notes, 2, &ctx), 1); // key gives F#
}

#[test]
fn measure_index_lookup() {
    let m = measures(4);
    assert_eq!(measure_index(&m, 0), 0);
    assert_eq!(measure_index(&m, BAR - 1), 0);
    assert_eq!(measure_index(&m, BAR), 1);
    assert_eq!(measure_index(&m, 10 * BAR), 3);
    assert_eq!(measure_index(&m, -5), 0);
}

#[test]
fn canvas_example_bar_two() {
    // The design canvas: E minor, bar 2 has D#5 written, E5, then D5 that sounds D#5 by carry.
    let f = Fixture::new().key(1);
    let r = f.run(&[
        note(1, BAR, Q, "E5"),
        note(2, BAR + Q, Q, "D#5"),
        note(3, BAR + 2 * Q, Q, "E5"),
        note(4, BAR + 3 * Q, Q, "D5"),
    ]);
    assert_eq!(
        r.iter().map(|r| r.midi).collect::<Vec<_>>(),
        [76, 75, 76, 75]
    );
    assert_eq!(r[3].source, Source::Carried { from: 2 });
}
