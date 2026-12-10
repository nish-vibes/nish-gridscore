use super::*;
use score_model::examples::{canvas_sketch, stress};
use score_model::file::parse_spelling;
use score_model::{MeterChange, Note, PlayedOffset};

const Q: Tick = TICKS_PER_QUARTER;

fn piano(notes: &[(Tick, Tick, &str)]) -> Project {
    let mut p = Project::new_piano("");
    for (i, (start, len, pitch)) in notes.iter().enumerate() {
        p.staff_mut(2).unwrap().notes.push(Note::new(100 + i as Id, *start, *len, parse_spelling(pitch).unwrap()));
    }
    p.staff_mut(2).unwrap().sort_notes();
    p
}

fn ons(perf: &Performance) -> Vec<(f64, u8)> {
    perf.events
        .iter()
        .filter_map(|e| match e.kind {
            EventKind::NoteOn { pitch, .. } => Some(((e.seconds * 1000.0).round() / 1000.0, pitch)),
            _ => None,
        })
        .collect()
}

#[test]
fn tempo_map_converts_both_ways() {
    let map = TempoMap::new(&[TempoPoint { tick: 0, bpm: 120.0 }, TempoPoint { tick: 4 * Q, bpm: 60.0 }]);
    assert_eq!(map.seconds(0), 0.0);
    assert_eq!(map.seconds(Q), 0.5);
    assert_eq!(map.seconds(4 * Q), 2.0);
    assert_eq!(map.seconds(5 * Q), 3.0);
    for t in [0, 480, 3840, 4320, 9999] {
        assert!((map.tick(map.seconds(t)) - t as f64).abs() < 1e-6);
    }
    // No tempo points: 120 bpm.
    assert_eq!(TempoMap::new(&[]).seconds(Q), 0.5);
}

#[test]
fn notes_become_on_and_off_events() {
    let p = piano(&[(0, Q, "C4"), (Q, Q, "E4")]);
    let perf = render(&p, Options::default());
    assert_eq!(ons(&perf), [(0.0, 60), (0.5, 64)]);
    assert_eq!(perf.events.len(), 4);
    // At 0.5 s the C4 ends before the E4 starts.
    assert!(matches!(perf.events[1].kind, EventKind::NoteOff { pitch: 60 }));
    assert!(matches!(perf.events[2].kind, EventKind::NoteOn { pitch: 64, .. }));
}

#[test]
fn pitches_come_from_the_resolver() {
    // The canvas sketch: carried sharp, key sharp, written flat and natural all sound right.
    let perf = render(&canvas_sketch(), Options::default());
    let pitches: Vec<u8> = ons(&perf).into_iter().map(|(_, p)| p).collect();
    for expected in [75, 78, 70, 65] {
        assert!(pitches.contains(&expected), "missing MIDI {expected}");
    }
}

#[test]
fn tied_notes_sound_once() {
    let mut p = piano(&[(3 * Q, Q, "F#4"), (4 * Q, Q, "F4"), (5 * Q, Q, "G4")]);
    p.staff_mut(2).unwrap().notes[0].tie_forward = true;
    let perf = render(&p, Options::default());
    assert_eq!(ons(&perf), [(1.5, 66), (2.5, 67)]);
    let off = perf.events.iter().find(|e| matches!(e.kind, EventKind::NoteOff { pitch: 66 })).unwrap();
    assert_eq!(off.seconds, 2.5);
}

#[test]
fn staccato_plays_half() {
    let mut p = piano(&[(0, Q, "C4")]);
    p.staff_mut(2).unwrap().notes[0].articulations = vec![Articulation::Staccato];
    let perf = render(&p, Options::default());
    assert_eq!(perf.events[1].seconds, 0.25);
}

#[test]
fn played_timing_replaces_notated_timing_only_when_asked() {
    let mut p = piano(&[(Q, Q, "C4")]);
    p.staff_mut(2).unwrap().notes[0].played = Some(PlayedOffset { start: 96, len: -48 });
    assert_eq!(render(&p, Options::default()).events[0].seconds, 0.5);
    let perf = render(&p, Options { played_timing: true });
    assert_eq!(perf.events[0].seconds, 0.55);
    assert!((perf.events[1].seconds - (0.55 + 0.475)).abs() < 1e-9);
}

#[test]
fn transposition_sounds() {
    let mut p = piano(&[(0, Q, "D5")]);
    p.tracks[0].transposition = -2;
    assert_eq!(ons(&render(&p, Options::default())), [(0.0, 72)]);
}

#[test]
fn clicks_on_every_beat_accented_on_the_downbeat() {
    let p = piano(&[(0, 8 * Q, "C4")]);
    let perf = render(&p, Options::default());
    assert_eq!(perf.clicks.len(), 8);
    assert!(perf.clicks[0].downbeat && perf.clicks[4].downbeat && !perf.clicks[1].downbeat);
    assert_eq!(perf.clicks[1].seconds, 0.5);
    // 6/8 clicks in eighths.
    let mut p = piano(&[(0, 3 * Q, "C4")]);
    p.meter_map = vec![MeterChange { measure: 0, numerator: 6, denominator: 8 }];
    assert_eq!(render(&p, Options::default()).clicks.len(), 6);
}

#[test]
fn no_drift_over_ten_minutes() {
    // Phase 4 gate, the part the core decides: beat times are computed, never accumulated.
    let mut p = Project::new_piano("");
    p.tempo_map = vec![TempoPoint { tick: 0, bpm: 97.0 }];
    let bars = (10.0 * 97.0 / 4.0) as Tick + 1;
    p.staff_mut(2).unwrap().notes.push(Note::new(100, 0, bars * 4 * Q, parse_spelling("C4").unwrap()));
    let perf = render(&p, Options::default());
    let last = perf.clicks.last().unwrap();
    let beats = (perf.clicks.len() - 1) as f64;
    assert!((last.seconds - beats * 60.0 / 97.0).abs() < 1e-9, "drift {}", last.seconds - beats * 60.0 / 97.0);
    assert!(last.seconds >= 600.0);
}

#[test]
fn a_thousand_bars_render_quickly() {
    let p = stress(1000);
    let t = std::time::Instant::now();
    let perf = render(&p, Options::default());
    assert_eq!(perf.events.len(), 24_000);
    assert!(t.elapsed().as_secs_f64() < 5.0);
    assert!(perf.events.windows(2).all(|w| w[0].seconds <= w[1].seconds));
}
