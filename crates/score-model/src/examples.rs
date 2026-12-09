//! Example projects, used by tests and as the demo score in the app.

use crate::file::parse_spelling;
use crate::model::*;

const Q: Tick = TICKS_PER_QUARTER;

/// The four-bar sketch from the design canvas: E minor, 4/4, grand staff, with a written sharp,
/// a carried sharp, a key-signature sharp, a flat and a natural, and played offsets on every note.
pub fn canvas_sketch() -> Project {
    let mut p = Project::new_piano("Untitled sketch");
    p.key_map = vec![KeyChange {
        measure: 0,
        key: KeySig::new(1),
    }];
    p.tempo_map = vec![TempoPoint { tick: 0, bpm: 96.0 }];
    // (pitch, start in beats, length in beats, velocity, played start offset in ticks)
    let treble: [(&str, f64, f64, u8, i64); 14] = [
        ("B4", 0.0, 1.0, 84, 72),
        ("E5", 1.0, 1.0, 78, -48),
        ("G5", 2.0, 1.5, 92, 120),
        ("F5", 3.5, 0.5, 70, 90),
        ("E5", 4.0, 1.0, 80, 36),
        ("D#5", 5.0, 1.0, 78, 108),
        ("E5", 6.0, 1.0, 74, -24),
        ("D5", 7.0, 1.0, 72, -60),
        ("C5", 8.0, 2.0, 66, 144),
        ("B4", 10.0, 1.0, 70, 30),
        ("Bb4", 11.0, 1.0, 68, 60),
        ("A4", 12.0, 1.0, 72, -36),
        ("Fn4", 13.0, 1.0, 70, 48),
        ("G4", 14.0, 2.0, 76, 18),
    ];
    let bass: [(&str, f64, f64, u8, i64); 7] = [
        ("E3", 0.0, 2.0, 60, 24),
        ("B3", 2.0, 2.0, 56, -36),
        ("C3", 4.0, 2.0, 58, 54),
        ("G3", 6.0, 2.0, 54, 12),
        ("A2", 8.0, 4.0, 62, -18),
        ("B2", 12.0, 2.0, 60, 42),
        ("E3", 14.0, 2.0, 58, -30),
    ];
    for (staff, notes) in [(2, &treble[..]), (3, &bass[..])] {
        for &(pitch, beat, beats, velocity, offset) in notes {
            let id = p.next_id;
            p.next_id += 1;
            let mut n = Note::new(
                id,
                (beat * Q as f64) as Tick,
                (beats * Q as f64) as Tick,
                parse_spelling(pitch).expect("valid pitch"),
            );
            n.velocity = velocity;
            n.played = Some(PlayedOffset {
                start: offset,
                len: 0,
            });
            p.staff_mut(staff).expect("grand staff").notes.push(n);
        }
        p.staff_mut(staff).expect("grand staff").sort_notes();
    }
    p
}

/// A long piano score for performance tests: `measures` bars of 4/4 in C minor, eighth notes in
/// the right hand (with accidentals) and quarter notes in the left.
pub fn stress(measures: usize) -> Project {
    let mut p = Project::new_piano("Stress test");
    p.key_map = vec![KeyChange {
        measure: 0,
        key: KeySig::new(-3),
    }];
    let right = ["C5", "D5", "Eb5", "F5", "G5", "An5", "Bn5", "C6"];
    let left = ["C3", "G2", "Ab2", "G2"];
    let mut treble = Vec::with_capacity(measures * 8);
    let mut bass = Vec::with_capacity(measures * 4);
    for m in 0..measures as Tick {
        for (i, pitch) in right.iter().enumerate() {
            let id = p.next_id;
            p.next_id += 1;
            let mut n = Note::new(
                id,
                m * 4 * Q + i as Tick * Q / 2,
                Q / 2,
                parse_spelling(pitch).expect("valid pitch"),
            );
            n.velocity = 60 + (i as u8 * 7) % 40;
            treble.push(n);
        }
        for (i, pitch) in left.iter().enumerate() {
            let id = p.next_id;
            p.next_id += 1;
            bass.push(Note::new(
                id,
                m * 4 * Q + i as Tick * Q,
                Q,
                parse_spelling(pitch).expect("valid pitch"),
            ));
        }
    }
    p.staff_mut(2).expect("treble").notes = treble;
    p.staff_mut(3).expect("bass").notes = bass;
    p
}
