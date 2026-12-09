use super::*;
use crate::commands::Command;
use crate::examples::canvas_sketch;
use crate::history::History;

const Q: Tick = TICKS_PER_QUARTER;

fn rich_project() -> Project {
    let mut p = canvas_sketch();
    p.title = "Prélude \"No. 1\" — test\nline two".into();
    p.meter_map.push(MeterChange {
        measure: 2,
        numerator: 6,
        denominator: 8,
    });
    p.key_map.push(KeyChange {
        measure: 3,
        key: KeySig::new(-6),
    });
    p.tempo_map.push(TempoPoint {
        tick: 4 * Q,
        bpm: 72.5,
    });
    p.markers.push(Marker {
        id: 900,
        tick: 8 * Q,
        name: "Chorus".into(),
    });
    p.next_id = 901;
    p.tracks[0].transposition = -2;
    p.tracks[0].midi_channel = 3;
    let s = p.staff_mut(2).unwrap();
    s.clefs.push(ClefChange {
        tick: 8 * Q,
        clef: Clef::TREBLE_8VB,
    });
    s.clefs.push(ClefChange {
        tick: 12 * Q,
        clef: Clef {
            sign: ClefSign::C,
            line: 1,
            octave_shift: 0,
        },
    });
    s.ottavas.push(OttavaSpan {
        kind: Ottava::Up8,
        start: 0,
        end: 2 * Q,
    });
    let n = &mut s.notes[0];
    n.voice = 2;
    n.tie_forward = true;
    n.courtesy = true;
    n.tuplet = Some(77);
    n.articulations = vec![Articulation::Staccato, Articulation::Accent];
    n.spelling = Spelling::new(Step::B, 4, Some(Accidental::DoubleFlat));
    s.notes[1].spelling = Spelling::new(Step::E, 5, Some(Accidental::DoubleSharp));
    s.notes[2].played = None;
    p
}

#[test]
fn save_then_load_gives_an_identical_model() {
    let p = rich_project();
    let doc = load(&save(&p, &[])).unwrap();
    assert_eq!(doc.project, p);
    assert!(doc.snapshots.is_empty());
}

#[test]
fn snapshots_are_saved() {
    let p = rich_project();
    let mut h = History::new();
    h.take_snapshot(&p, "First take", 1_765_300_000_000);
    let mut q = p.clone();
    h.execute(&mut q, &Command::SetTitle("Second".into()))
        .unwrap();
    h.take_snapshot(&q, "Renamed", 1_765_300_060_000);
    let doc = load(&save(&q, &h.snapshots)).unwrap();
    assert_eq!(doc.project, q);
    assert_eq!(doc.snapshots, h.snapshots);
}

#[test]
fn saving_is_deterministic_and_stable() {
    let p = rich_project();
    let a = save(&p, &[]);
    let b = save(&load(&a).unwrap().project, &[]);
    assert_eq!(a, b, "load then save must not reorder or reformat anything");
}

#[test]
fn file_is_readable() {
    let text = save(&canvas_sketch(), &[]);
    assert!(text.starts_with("{\n  \"format\": \"nishgrid\",\n  \"schema\": 1,"));
    assert!(text.contains("\"pitch\": \"D#5\""));
    assert!(text.contains("\"pitch\": \"Fn4\""));
    assert!(text.contains("\"time\": \"4/4\""));
    assert!(text.contains("\"clef\": \"treble\""));
    // Defaults are left out to keep notes short.
    assert!(!text.contains("\"voice\""));
    assert!(!text.contains("\"tie\""));
}

#[test]
fn reads_windows_line_endings_and_a_bom() {
    let p = canvas_sketch();
    let text = "\u{feff}".to_string() + &save(&p, &[]).replace('\n', "\r\n");
    assert_eq!(load(&text).unwrap().project, p);
}

#[test]
fn refuses_newer_schemas_and_other_files() {
    let text = save(&canvas_sketch(), &[]);
    let newer = text.replacen("\"schema\": 1", "\"schema\": 99", 1);
    let err = load(&newer).unwrap_err();
    assert!(err.message.contains("newer version"), "{err}");
    let other = text.replacen("\"nishgrid\"", "\"something\"", 1);
    assert!(load(&other).is_err());
    assert!(load("not json").is_err());
}

#[test]
fn errors_say_where() {
    let text = save(&canvas_sketch(), &[]);
    let bad_pitch = text.replacen("\"pitch\": \"E5\"", "\"pitch\": \"H5\"", 1);
    let err = load(&bad_pitch).unwrap_err();
    assert_eq!(err.path, "project.tracks[0].staves[0].notes[1].pitch");
    assert!(err.message.contains("H5"));

    let bad_len = text.replacen("\"len\": 960", "\"len\": 0", 1);
    assert!(load(&bad_len).unwrap_err().path.ends_with(".len"));

    let bad_vel = text.replacen("\"vel\": 84", "\"vel\": 300", 1);
    assert!(load(&bad_vel).unwrap_err().path.ends_with(".vel"));

    let bad_meter = text.replacen("\"4/4\"", "\"4/5\"", 1);
    assert!(load(&bad_meter)
        .unwrap_err()
        .path
        .ends_with("meter[0].time"));
}

#[test]
fn duplicate_ids_are_refused() {
    let text = save(&canvas_sketch(), &[]);
    // Give the second note the id of the first.
    let first = canvas_sketch().staff(2).unwrap().notes[0].id;
    let second = canvas_sketch().staff(2).unwrap().notes[1].id;
    let dup = text.replacen(
        &format!("\"id\": {second},"),
        &format!("\"id\": {first},"),
        1,
    );
    let err = load(&dup).unwrap_err();
    assert!(err.message.contains("used twice"), "{err}");
}

#[test]
fn next_id_is_never_below_the_ids_in_the_file() {
    let text = save(&canvas_sketch(), &[]);
    let p = canvas_sketch();
    let hand_edited = text.replacen(&format!("\"nextId\": {}", p.next_id), "\"nextId\": 1", 1);
    let loaded = load(&hand_edited).unwrap().project;
    assert_eq!(loaded.next_id, p.next_id);
}

#[test]
fn parse_spelling_cases() {
    assert_eq!(parse_spelling("C4"), Some(Spelling::new(Step::C, 4, None)));
    assert_eq!(
        parse_spelling("Bbb3"),
        Some(Spelling::new(Step::B, 3, Some(Accidental::DoubleFlat)))
    );
    assert_eq!(
        parse_spelling("Fx5"),
        Some(Spelling::new(Step::F, 5, Some(Accidental::DoubleSharp)))
    );
    assert_eq!(
        parse_spelling("Cn-1"),
        Some(Spelling::new(Step::C, -1, Some(Accidental::Natural)))
    );
    assert_eq!(parse_spelling("H4"), None);
    assert_eq!(parse_spelling("C"), None);
    assert_eq!(parse_spelling("C?4"), None);
    for s in ["C4", "D#5", "Ebb2", "Gx7", "An0", "B-1"] {
        assert_eq!(parse_spelling(s).unwrap().name(), s);
    }
}
