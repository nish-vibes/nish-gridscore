use super::*;
use pitch_resolver::Spelling;
use score_model::examples::{canvas_sketch, stress};
use score_model::file::parse_spelling;

const Q: Tick = TICKS_PER_QUARTER;

#[test]
fn durations() {
    assert_eq!(duration_glyph(4 * Q), (Head::Whole, 0, 0));
    assert_eq!(duration_glyph(3 * Q), (Head::Half, 1, 0));
    assert_eq!(duration_glyph(2 * Q), (Head::Half, 0, 0));
    assert_eq!(duration_glyph(Q + Q / 2), (Head::Black, 1, 0));
    assert_eq!(duration_glyph(Q), (Head::Black, 0, 0));
    assert_eq!(duration_glyph(Q / 2), (Head::Black, 0, 1));
    assert_eq!(duration_glyph(Q / 2 + Q / 4), (Head::Black, 1, 1));
    assert_eq!(duration_glyph(Q / 4), (Head::Black, 0, 2));
    assert_eq!(duration_glyph(Q / 8), (Head::Black, 0, 3));
    assert_eq!(duration_glyph(Q + Q / 2 + Q / 4), (Head::Black, 2, 0));
    // Longer than a whole note: still a whole note (ties come with full notation).
    assert_eq!(duration_glyph(6 * Q).0, Head::Whole);
}

#[test]
fn stems_point_away_from_the_middle() {
    assert_eq!(
        stem_for(-1, Head::Black),
        Some(Stem {
            up: true,
            length: 7
        })
    );
    assert_eq!(
        stem_for(0, Head::Half),
        Some(Stem {
            up: false,
            length: 7
        })
    );
    assert!(!stem_for(4, Head::Black).unwrap().up);
    // Far below the staff: the stem reaches the middle line.
    assert_eq!(
        stem_for(-10, Head::Black),
        Some(Stem {
            up: true,
            length: 10
        })
    );
    assert_eq!(stem_for(3, Head::Whole), None);
}

#[test]
fn ledger_lines() {
    assert!(ledgers_for(4).is_empty());
    assert!(ledgers_for(5).is_empty());
    assert_eq!(ledgers_for(6), [6]);
    assert_eq!(ledgers_for(7), [6]);
    assert_eq!(ledgers_for(8), [6, 8]);
    assert!(ledgers_for(-5).is_empty());
    assert_eq!(ledgers_for(-6), [-6]); // middle C in treble
    assert_eq!(ledgers_for(-9), [-8, -6]);
}

#[test]
fn key_signatures_sit_where_engravers_put_them() {
    // E minor: F sharp on the top line in treble, on the fourth line in bass.
    assert_eq!(key_signature(1, Clef::TREBLE), [(Accidental::Sharp, 4)]);
    assert_eq!(key_signature(1, Clef::BASS), [(Accidental::Sharp, 2)]);
    // E-flat major: B, E, A flats.
    assert_eq!(
        key_signature(-3, Clef::TREBLE)
            .iter()
            .map(|x| x.1)
            .collect::<Vec<_>>(),
        [0, 3, -1]
    );
    assert_eq!(
        key_signature(-3, Clef::BASS)
            .iter()
            .map(|x| x.1)
            .collect::<Vec<_>>(),
        [-2, 1, -3]
    );
    // Alto sits one row below treble.
    assert_eq!(
        key_signature(2, Clef::ALTO)
            .iter()
            .map(|x| x.1)
            .collect::<Vec<_>>(),
        [3, 0]
    );
    assert!(key_signature(0, Clef::TREBLE).is_empty());
    assert_eq!(key_signature(7, Clef::TREBLE).len(), 7);
}

#[test]
fn bar_and_notehead_share_the_row() {
    // The rule the whole app rests on: the bar's row is the notehead's row, for every note.
    let p = canvas_sketch();
    let v = layout(&p, 4);
    for (staff, view) in p.staves().zip(&v.staves) {
        for (n, nv) in staff.notes.iter().zip(&view.notes) {
            assert_eq!(nv.id, n.id);
            assert_eq!(nv.position, staff.clef_at(n.start).position(n.spelling));
        }
    }
}

#[test]
fn canvas_sketch_layout() {
    let v = layout(&canvas_sketch(), 4);
    assert_eq!(v.measures.len(), 5); // four written bars plus one empty bar to write into
    assert_eq!(v.measures[0].meter, Some((4, 4)));
    assert_eq!(v.measures[0].key, Some(1));
    assert_eq!(v.measures[1].meter, None);
    let treble = &v.staves[0];
    // B4 sits on the middle line, stem down.
    assert_eq!(treble.notes[0].position, 0);
    assert!(!treble.notes[0].stem.unwrap().up);
    // F#5 (sharp from the key): no accidental drawn, but the bar carries the sharp mark.
    let f = &treble.notes[3];
    assert_eq!((f.position, f.mark, f.accidental), (4, "#", None));
    assert_eq!(f.flags, 1);
    // Written D#5 shows its sharp; the carried D#5 shows none but keeps the mark.
    assert_eq!(
        treble.notes[5].accidental,
        Some(ShownAccidental {
            accidental: Accidental::Sharp,
            courtesy: false
        })
    );
    assert_eq!(
        (treble.notes[7].accidental, treble.notes[7].mark),
        (None, "#")
    );
    // Written natural shows, and its bar has no mark.
    assert_eq!(
        treble.notes[12].accidental.unwrap().accidental,
        Accidental::Natural
    );
    assert_eq!(treble.notes[12].mark, "");
    // Half note C5 and whole note A2 in the bass.
    assert_eq!(treble.notes[8].head, Head::Half);
    let bass = &v.staves[1];
    assert_eq!(bass.notes[4].head, Head::Whole);
    assert_eq!(bass.notes[4].stem, None);
    assert_eq!(bass.clefs[0].1, Clef::BASS);
}

#[test]
fn courtesy_accidental_is_drawn_in_brackets() {
    let mut p = canvas_sketch();
    let id = p.staff(2).unwrap().notes[7].id;
    let staff = p.staff_mut(2).unwrap();
    staff
        .notes
        .iter_mut()
        .find(|n| n.id == id)
        .unwrap()
        .courtesy = true;
    let v = layout(&p, 4);
    let n = v.staves[0].notes.iter().find(|n| n.id == id).unwrap();
    assert_eq!(
        n.accidental,
        Some(ShownAccidental {
            accidental: Accidental::Sharp,
            courtesy: true
        })
    );
}

#[test]
fn clef_changes_move_rows_not_pitch() {
    let mut p = canvas_sketch();
    let s = p.staff_mut(2).unwrap();
    s.clefs.push(score_model::ClefChange {
        tick: 8 * Q,
        clef: Clef::ALTO,
    });
    let v = layout(&p, 4);
    let c5 = &v.staves[0].notes[8]; // C5 at beat 8, now in alto clef
    assert_eq!(
        c5.position,
        Clef::ALTO.position(Spelling::new(Step::C, 5, None))
    );
    assert_eq!(c5.position, 7);
    assert_eq!(c5.midi, 72);
}

#[test]
fn empty_project_still_has_bars_to_write_in() {
    let v = layout(&Project::new_piano(""), 8);
    assert_eq!(v.measures.len(), 8);
    assert_eq!(v.staves.len(), 2);
    assert!(
        v.measures[0].key.is_none(),
        "C major draws no key signature"
    );
}

#[test]
fn json_is_compact_and_complete() {
    let text = layout(&canvas_sketch(), 4).to_json().to_pretty();
    assert!(text.contains("\"tpq\": 960"));
    assert!(text.contains("\"keysig\": [\n"));
    assert!(text.contains("\"mark\": \"#\""));
    assert!(text.contains("\"acc\": \"n\""));
    let parsed = score_model::json::parse(&text).unwrap();
    let notes = parsed.get("staves").unwrap().as_array().unwrap()[0]
        .get("notes")
        .unwrap()
        .as_array()
        .unwrap()
        .len();
    assert_eq!(notes, 14);
}

#[test]
fn a_thousand_measures_lay_out_quickly() {
    let p = stress(1000);
    assert_eq!(p.staves().map(|s| s.notes.len()).sum::<usize>(), 12_000);
    let t = std::time::Instant::now();
    let v = layout(&p, 1);
    let elapsed = t.elapsed();
    assert_eq!(v.measures.len(), 1001);
    // Generous bound for debug builds on slow CI machines; release is far faster.
    assert!(elapsed.as_secs_f64() < 5.0, "layout took {elapsed:?}");
    // Accidentals in the stress score: A natural and B natural written in C minor.
    let a = v.staves[0]
        .notes
        .iter()
        .find(|n| n.start == 5 * Q / 2)
        .unwrap();
    assert_eq!(a.midi, parse_spelling("An5").unwrap().midi_with(0));
}

/// The UI's browser preview and render tests use this file. Regenerate with
/// `UPDATE_FIXTURES=1 cargo test -p layout-prop`.
#[test]
fn ui_fixture_is_current() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../apps/desktop/ui/src/views/edit/fixtures/sketch.view.json"
    );
    let text = layout(&canvas_sketch(), 8).to_json().to_pretty();
    if std::env::var_os("UPDATE_FIXTURES").is_some() {
        std::fs::write(path, &text).unwrap();
    }
    let current = std::fs::read_to_string(path)
        .unwrap_or_default()
        .replace("\r\n", "\n");
    assert!(
        current == text,
        "UI fixture is out of date: run UPDATE_FIXTURES=1 cargo test -p layout-prop"
    );
}
