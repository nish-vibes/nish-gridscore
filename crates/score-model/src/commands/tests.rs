use super::*;
use crate::examples::canvas_sketch;
use crate::file::parse_spelling;
use crate::history::History;

const Q: Tick = TICKS_PER_QUARTER;
const BAR: Tick = 4 * Q;

fn sp(s: &str) -> Spelling {
    parse_spelling(s).unwrap()
}

fn midi(p: &Project, id: Id) -> i32 {
    resolve_note(p, id).unwrap().midi
}

fn add(p: &mut Project, h: &mut History, staff: Id, start: Tick, pitch: &str) -> Id {
    let id = p.next_id;
    h.execute(
        p,
        &Command::AddNote {
            staff,
            start,
            len: Q,
            spelling: sp(pitch),
            velocity: 80,
        },
    )
    .unwrap();
    id
}

fn pitches(p: &Project) -> Vec<(Id, i32)> {
    let mut v: Vec<(Id, i32)> = resolve_all(p)
        .into_iter()
        .map(|(id, r)| (id, r.midi))
        .collect();
    v.sort();
    v
}

/// Every command, executed then undone, must give back the exact project; redo must give the same result again.
fn assert_undo_redo(p: &mut Project, cmd: Command) {
    let mut h = History::new();
    let before = p.clone();
    h.execute(p, &cmd).unwrap();
    let after = p.clone();
    assert!(h.undo(p).is_some() || after == before);
    assert_eq!(*p, before, "undo of {cmd:?}");
    if after != before {
        h.redo(p).unwrap();
        assert_eq!(*p, after, "redo of {cmd:?}");
        h.undo(p).unwrap();
    }
}

#[test]
fn canvas_sketch_pitches() {
    let p = canvas_sketch();
    let treble: Vec<i32> = p
        .staff(2)
        .unwrap()
        .notes
        .iter()
        .map(|n| midi(&p, n.id))
        .collect();
    // B4 E5 G5 F#5 | E5 D#5 E5 D#5 | C5 B4 Bb4 | A4 F4 G4
    assert_eq!(
        treble,
        [71, 76, 79, 78, 76, 75, 76, 75, 72, 71, 70, 69, 65, 67]
    );
    let bass: Vec<i32> = p
        .staff(3)
        .unwrap()
        .notes
        .iter()
        .map(|n| midi(&p, n.id))
        .collect();
    assert_eq!(bass, [52, 59, 48, 55, 45, 47, 52]);
}

#[test]
fn every_command_undoes_and_redoes_cleanly() {
    let base = canvas_sketch();
    let t: Vec<Id> = base.staff(2).unwrap().notes.iter().map(|n| n.id).collect();
    let cmds = vec![
        Command::AddNote {
            staff: 2,
            start: 3 * Q,
            len: Q,
            spelling: sp("C5"),
            velocity: 64,
        },
        Command::DeleteNotes { ids: vec![t[5]] },
        Command::MoveRows {
            ids: vec![t[0], t[1]],
            rows: 2,
        },
        Command::MoveRows {
            ids: vec![t[5]],
            rows: -1,
        },
        Command::MoveSemitones {
            ids: vec![t[2]],
            semitones: 1,
        },
        Command::MoveSemitones {
            ids: t.clone(),
            semitones: -3,
        },
        Command::MoveTime {
            ids: vec![t[7]],
            ticks: BAR,
        },
        Command::SetLength {
            ids: vec![t[0]],
            len: Q / 2,
        },
        Command::SetVelocity {
            ids: vec![t[0], t[1]],
            velocity: 110,
        },
        Command::SetAccidental {
            ids: vec![t[5]],
            accidental: None,
        },
        Command::SetAccidental {
            ids: vec![t[0]],
            accidental: Some(Accidental::Flat),
        },
        Command::Respell {
            ids: vec![t[5], t[10]],
        },
        Command::SetTie {
            ids: vec![t[0]],
            tie: true,
        },
        Command::SetCourtesy {
            ids: vec![t[7]],
            courtesy: true,
        },
        Command::MoveToStaff {
            ids: vec![t[13]],
            staff: 3,
        },
        Command::SetKey {
            measure: 0,
            key: Some(KeySig::new(-3)),
        },
        Command::SetKey {
            measure: 2,
            key: Some(KeySig::new(4)),
        },
        Command::SetMeter {
            measure: 1,
            meter: Some((3, 4)),
        },
        Command::SetTempo {
            tick: BAR,
            bpm: Some(60.0),
        },
        Command::SetClef {
            staff: 2,
            tick: 0,
            clef: Some(Clef::ALTO),
        },
        Command::SetTitle("Renamed".into()),
    ];
    for cmd in cmds {
        let mut p = base.clone();
        assert_undo_redo(&mut p, cmd);
    }
}

#[test]
fn unknown_ids_are_errors_and_change_nothing() {
    let mut p = canvas_sketch();
    let before = p.clone();
    let mut h = History::new();
    assert_eq!(
        h.execute(
            &mut p,
            &Command::MoveRows {
                ids: vec![999],
                rows: 1
            }
        ),
        Err(EditError::NoSuchNote(999))
    );
    assert_eq!(
        h.execute(
            &mut p,
            &Command::MoveToStaff {
                ids: vec![4],
                staff: 999
            }
        ),
        Err(EditError::NoSuchStaff(999))
    );
    assert_eq!(p, before);
    assert!(!h.can_undo());
}

#[test]
fn add_note_takes_the_pitch_of_its_row_in_context() {
    let mut p = Project::new_piano("");
    let mut h = History::new();
    h.execute(
        &mut p,
        &Command::SetKey {
            measure: 0,
            key: Some(KeySig::new(1)),
        },
    )
    .unwrap();
    let f = add(&mut p, &mut h, 2, 0, "F5");
    assert_eq!(midi(&p, f), 78);
    assert_eq!(p.note(f).unwrap().spelling.accidental, None);
}

#[test]
fn deleting_a_note_keeps_the_pitch_of_notes_that_relied_on_its_accidental() {
    // D#5 written, then D5 that sounds D#5 by carry. Deleting the first keeps the second at D#5.
    let mut p = canvas_sketch();
    let t: Vec<Id> = p.staff(2).unwrap().notes.iter().map(|n| n.id).collect();
    let (written, carried) = (t[5], t[7]);
    assert_eq!(midi(&p, carried), 75);
    let mut h = History::new();
    h.execute(&mut p, &Command::DeleteNotes { ids: vec![written] })
        .unwrap();
    assert_eq!(midi(&p, carried), 75);
    assert_eq!(
        p.note(carried).unwrap().spelling.accidental,
        Some(Accidental::Sharp)
    );
    h.undo(&mut p);
    assert_eq!(p.note(carried).unwrap().spelling.accidental, None);
}

#[test]
fn removing_an_accidental_changes_only_that_note() {
    let mut p = canvas_sketch();
    let t: Vec<Id> = p.staff(2).unwrap().notes.iter().map(|n| n.id).collect();
    let before = pitches(&p);
    let mut h = History::new();
    h.execute(
        &mut p,
        &Command::SetAccidental {
            ids: vec![t[5]],
            accidental: None,
        },
    )
    .unwrap();
    assert_eq!(midi(&p, t[5]), 74);
    assert_eq!(midi(&p, t[7]), 75, "the carried D# keeps its pitch");
    let after = pitches(&p);
    let changed: Vec<Id> = before
        .iter()
        .zip(&after)
        .filter(|(a, b)| a.1 != b.1)
        .map(|(a, _)| a.0)
        .collect();
    assert_eq!(changed, [t[5]]);
}

#[test]
fn move_rows_is_diatonic_and_follows_the_key() {
    let mut p = Project::new_piano("");
    let mut h = History::new();
    h.execute(
        &mut p,
        &Command::SetKey {
            measure: 0,
            key: Some(KeySig::new(1)),
        },
    )
    .unwrap();
    let e = add(&mut p, &mut h, 2, 0, "E5");
    h.execute(
        &mut p,
        &Command::MoveRows {
            ids: vec![e],
            rows: 1,
        },
    )
    .unwrap();
    assert_eq!(p.note(e).unwrap().spelling, sp("F5"));
    assert_eq!(midi(&p, e), 78, "F is sharp in E minor");
    h.execute(
        &mut p,
        &Command::MoveRows {
            ids: vec![e],
            rows: -8,
        },
    )
    .unwrap();
    assert_eq!(p.note(e).unwrap().spelling, sp("E4"));
}

#[test]
fn move_rows_drops_the_written_accidental() {
    let mut p = Project::new_piano("");
    let mut h = History::new();
    let d = add(&mut p, &mut h, 2, 0, "D#5");
    h.execute(
        &mut p,
        &Command::MoveRows {
            ids: vec![d],
            rows: 1,
        },
    )
    .unwrap();
    assert_eq!(p.note(d).unwrap().spelling, sp("E5"));
}

#[test]
fn move_semitones_spells_by_key_and_direction() {
    let mut p = Project::new_piano("");
    let mut h = History::new();
    let n = add(&mut p, &mut h, 2, 0, "C5");
    h.execute(
        &mut p,
        &Command::MoveSemitones {
            ids: vec![n],
            semitones: 1,
        },
    )
    .unwrap();
    assert_eq!(
        p.note(n).unwrap().spelling,
        sp("C#5"),
        "up in C major spells a sharp"
    );
    assert_eq!(midi(&p, n), 73);
    h.execute(
        &mut p,
        &Command::MoveSemitones {
            ids: vec![n],
            semitones: 1,
        },
    )
    .unwrap();
    assert_eq!(
        p.note(n).unwrap().spelling,
        sp("D5"),
        "a white key needs no accidental"
    );
    h.execute(
        &mut p,
        &Command::MoveSemitones {
            ids: vec![n],
            semitones: -1,
        },
    )
    .unwrap();
    assert_eq!(midi(&p, n), 73);
    assert_eq!(p.note(n).unwrap().spelling, sp("Db5"), "down spells a flat");

    // In F major, Bb needs no accidental.
    let mut p = Project::new_piano("");
    let mut h = History::new();
    h.execute(
        &mut p,
        &Command::SetKey {
            measure: 0,
            key: Some(KeySig::new(-1)),
        },
    )
    .unwrap();
    let a = add(&mut p, &mut h, 2, 0, "A4");
    h.execute(
        &mut p,
        &Command::MoveSemitones {
            ids: vec![a],
            semitones: 1,
        },
    )
    .unwrap();
    assert_eq!(p.note(a).unwrap().spelling, sp("B4"));
    assert_eq!(midi(&p, a), 70);
}

#[test]
fn move_semitones_writes_a_natural_when_the_key_would_alter_the_row() {
    // E minor: moving F#5 down a semitone gives F natural, which needs a written natural.
    let mut p = Project::new_piano("");
    let mut h = History::new();
    h.execute(
        &mut p,
        &Command::SetKey {
            measure: 0,
            key: Some(KeySig::new(1)),
        },
    )
    .unwrap();
    let f = add(&mut p, &mut h, 2, 0, "F5");
    h.execute(
        &mut p,
        &Command::MoveSemitones {
            ids: vec![f],
            semitones: -1,
        },
    )
    .unwrap();
    assert_eq!(midi(&p, f), 77);
    assert_eq!(p.note(f).unwrap().spelling, sp("Fn5"));
}

#[test]
fn move_semitones_keeps_other_notes_in_the_bar() {
    // C#5 then C5 (carried, sounds C#). Moving the first up a semitone must not change the second.
    let mut p = Project::new_piano("");
    let mut h = History::new();
    let a = add(&mut p, &mut h, 2, 0, "C#5");
    let b = add(&mut p, &mut h, 2, Q, "C5");
    assert_eq!(midi(&p, b), 73);
    h.execute(
        &mut p,
        &Command::MoveSemitones {
            ids: vec![a],
            semitones: 1,
        },
    )
    .unwrap();
    assert_eq!(midi(&p, a), 74);
    assert_eq!(midi(&p, b), 73);
}

#[test]
fn move_time_keeps_every_pitch() {
    // Moving the written D#5 into the next bar: it keeps its pitch, and so does the D5 that relied on it.
    let mut p = canvas_sketch();
    let before = pitches(&p);
    let t: Vec<Id> = p.staff(2).unwrap().notes.iter().map(|n| n.id).collect();
    let mut h = History::new();
    h.execute(
        &mut p,
        &Command::MoveTime {
            ids: vec![t[5]],
            ticks: 3 * BAR,
        },
    )
    .unwrap();
    assert_eq!(pitches(&p), before);
    // A carried note moved to a new bar gets its accidental written.
    let mut p = canvas_sketch();
    h.execute(
        &mut p,
        &Command::MoveTime {
            ids: vec![t[7]],
            ticks: BAR,
        },
    )
    .unwrap();
    assert_eq!(midi(&p, t[7]), 75);
    assert_eq!(
        p.note(t[7]).unwrap().spelling.accidental,
        Some(Accidental::Sharp)
    );
}

#[test]
fn move_time_refuses_negative_starts() {
    let mut p = canvas_sketch();
    let first = p.staff(2).unwrap().notes[0].id;
    assert!(matches!(
        History::new().execute(
            &mut p,
            &Command::MoveTime {
                ids: vec![first],
                ticks: -Q
            }
        ),
        Err(EditError::Invalid(_))
    ));
}

#[test]
fn respell_flips_and_keeps_pitch() {
    let mut p = canvas_sketch();
    let t: Vec<Id> = p.staff(2).unwrap().notes.iter().map(|n| n.id).collect();
    let before = pitches(&p);
    let mut h = History::new();
    h.execute(&mut p, &Command::Respell { ids: vec![t[5]] })
        .unwrap();
    assert_eq!(p.note(t[5]).unwrap().spelling, sp("Eb5"));
    assert_eq!(pitches(&p), before, "no pitch changes anywhere");
    // The D5 that was carried from the D# now needs its own sharp.
    assert_eq!(
        p.note(t[7]).unwrap().spelling.accidental,
        Some(Accidental::Sharp)
    );
    // And back again.
    h.execute(&mut p, &Command::Respell { ids: vec![t[5]] })
        .unwrap();
    assert_eq!(p.note(t[5]).unwrap().spelling, sp("D#5"));
    assert_eq!(pitches(&p), before);
}

#[test]
fn respell_flat_and_natural() {
    let mut p = canvas_sketch();
    let t: Vec<Id> = p.staff(2).unwrap().notes.iter().map(|n| n.id).collect();
    let before = pitches(&p);
    let mut h = History::new();
    h.execute(&mut p, &Command::Respell { ids: vec![t[10]] })
        .unwrap();
    assert_eq!(p.note(t[10]).unwrap().spelling, sp("A#4"));
    h.execute(&mut p, &Command::Respell { ids: vec![t[12]] })
        .unwrap(); // F natural to E#
    assert_eq!(p.note(t[12]).unwrap().spelling, sp("E#4"));
    assert_eq!(pitches(&p), before);
}

#[test]
fn key_change_keeps_pitches() {
    let mut p = canvas_sketch();
    let before = pitches(&p);
    let mut h = History::new();
    h.execute(
        &mut p,
        &Command::SetKey {
            measure: 0,
            key: Some(KeySig::new(-4)),
        },
    )
    .unwrap();
    assert_eq!(pitches(&p), before);
    h.execute(
        &mut p,
        &Command::SetKey {
            measure: 0,
            key: None,
        },
    )
    .unwrap();
    assert_eq!(pitches(&p), before);
}

#[test]
fn meter_change_keeps_pitches() {
    let mut p = canvas_sketch();
    let before = pitches(&p);
    History::new()
        .execute(
            &mut p,
            &Command::SetMeter {
                measure: 0,
                meter: Some((3, 4)),
            },
        )
        .unwrap();
    assert_eq!(pitches(&p), before);
}

#[test]
fn move_to_bass_staff_keeps_pitch() {
    let mut p = canvas_sketch();
    let g4 = p.staff(2).unwrap().notes[13].id;
    let before = midi(&p, g4);
    History::new()
        .execute(
            &mut p,
            &Command::MoveToStaff {
                ids: vec![g4],
                staff: 3,
            },
        )
        .unwrap();
    assert_eq!(midi(&p, g4), before);
    assert!(p.staff(3).unwrap().notes.iter().any(|n| n.id == g4));
}

#[test]
fn courtesy_accidentals_never_change_pitch() {
    let mut p = canvas_sketch();
    let before = pitches(&p);
    let ids: Vec<Id> = p
        .staves()
        .flat_map(|s| s.notes.iter().map(|n| n.id))
        .collect();
    History::new()
        .execute(
            &mut p,
            &Command::SetCourtesy {
                ids,
                courtesy: true,
            },
        )
        .unwrap();
    assert_eq!(pitches(&p), before);
}

#[test]
fn a_command_that_changes_nothing_is_not_recorded() {
    let mut p = canvas_sketch();
    let first = p.staff(2).unwrap().notes[0].clone();
    let mut h = History::new();
    h.execute(
        &mut p,
        &Command::SetVelocity {
            ids: vec![first.id],
            velocity: first.velocity,
        },
    )
    .unwrap();
    assert!(!h.can_undo());
}

#[test]
fn undo_history_is_unlimited_and_labelled() {
    let mut p = Project::new_piano("");
    let mut h = History::new();
    let start = p.clone();
    for i in 0..200 {
        add(&mut p, &mut h, 2, i * Q, "C5");
    }
    assert_eq!(h.undo_label(), Some("Add note"));
    while h.undo(&mut p).is_some() {}
    assert_eq!(p, start);
    for _ in 0..200 {
        h.redo(&mut p).unwrap();
    }
    assert_eq!(p.staff(2).unwrap().notes.len(), 200);
    // A new command clears the redo list.
    h.undo(&mut p);
    add(&mut p, &mut h, 2, 0, "D5");
    assert!(!h.can_redo());
}

#[test]
fn snapshots_restore_as_an_undoable_step() {
    let mut p = canvas_sketch();
    let mut h = History::new();
    h.take_snapshot(&p, "Before edits", 1_700_000_000_000);
    let original = p.clone();
    let first = p.staff(2).unwrap().notes[0].id;
    h.execute(&mut p, &Command::DeleteNotes { ids: vec![first] })
        .unwrap();
    let edited = p.clone();
    h.restore_snapshot(&mut p, 0).unwrap();
    assert_eq!(p, original);
    assert_eq!(h.undo_label(), Some("Restore \u{201c}Before edits\u{201d}"));
    h.undo(&mut p);
    assert_eq!(p, edited);
    assert!(h.restore_snapshot(&mut p, 5).is_err());
}

#[test]
fn explain_gives_the_reason() {
    let p = canvas_sketch();
    let t: Vec<Id> = p.staff(2).unwrap().notes.iter().map(|n| n.id).collect();
    assert_eq!(
        crate::resolve::explain(&p, t[5]).unwrap(),
        "Written sharp on this note."
    );
    assert!(crate::resolve::explain(&p, t[7])
        .unwrap()
        .starts_with("Sharp from the accidental earlier in this bar"));
    assert_eq!(
        crate::resolve::explain(&p, t[3]).unwrap(),
        "Sharp from the key signature."
    );
    assert!(crate::resolve::explain(&p, t[0])
        .unwrap()
        .starts_with("Natural"));
}
