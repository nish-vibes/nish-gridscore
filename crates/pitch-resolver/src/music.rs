//! Music primitives shared by the whole core: steps, accidentals, spellings, keys, clefs.

/// Ticks per quarter note. Every time value in the core is in ticks.
pub const TICKS_PER_QUARTER: i64 = 960;

/// A white-key letter. Each step is one staff row (line or space).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Step {
    C,
    D,
    E,
    F,
    G,
    A,
    B,
}

impl Step {
    pub const ALL: [Step; 7] = [
        Step::C,
        Step::D,
        Step::E,
        Step::F,
        Step::G,
        Step::A,
        Step::B,
    ];

    /// Semitones above C.
    pub fn semitones(self) -> i32 {
        match self {
            Step::C => 0,
            Step::D => 2,
            Step::E => 4,
            Step::F => 5,
            Step::G => 7,
            Step::A => 9,
            Step::B => 11,
        }
    }

    /// 0 for C up to 6 for B.
    pub fn index(self) -> i32 {
        self as i32
    }

    pub fn from_index(i: i32) -> Step {
        Step::ALL[i.rem_euclid(7) as usize]
    }

    pub fn letter(self) -> char {
        ['C', 'D', 'E', 'F', 'G', 'A', 'B'][self as usize]
    }

    pub fn from_letter(c: char) -> Option<Step> {
        Step::ALL
            .into_iter()
            .find(|s| s.letter() == c.to_ascii_uppercase())
    }
}

/// A written accidental.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Accidental {
    DoubleFlat,
    Flat,
    Natural,
    Sharp,
    DoubleSharp,
}

impl Accidental {
    /// Semitone change from the natural step.
    pub fn alteration(self) -> i8 {
        match self {
            Accidental::DoubleFlat => -2,
            Accidental::Flat => -1,
            Accidental::Natural => 0,
            Accidental::Sharp => 1,
            Accidental::DoubleSharp => 2,
        }
    }

    pub fn from_alteration(a: i8) -> Option<Accidental> {
        Some(match a {
            -2 => Accidental::DoubleFlat,
            -1 => Accidental::Flat,
            0 => Accidental::Natural,
            1 => Accidental::Sharp,
            2 => Accidental::DoubleSharp,
            _ => return None,
        })
    }

    /// Short name used in the project file.
    pub fn code(self) -> &'static str {
        match self {
            Accidental::DoubleFlat => "bb",
            Accidental::Flat => "b",
            Accidental::Natural => "n",
            Accidental::Sharp => "#",
            Accidental::DoubleSharp => "x",
        }
    }

    pub fn from_code(s: &str) -> Option<Accidental> {
        Some(match s {
            "bb" => Accidental::DoubleFlat,
            "b" => Accidental::Flat,
            "n" => Accidental::Natural,
            "#" => Accidental::Sharp,
            "x" => Accidental::DoubleSharp,
            _ => return None,
        })
    }

    pub fn symbol(self) -> &'static str {
        match self {
            Accidental::DoubleFlat => "𝄫",
            Accidental::Flat => "♭",
            Accidental::Natural => "♮",
            Accidental::Sharp => "♯",
            Accidental::DoubleSharp => "𝄪",
        }
    }
}

/// How a note is written: its row (step and octave) and the accidental written on it, if any.
/// Octaves follow scientific pitch: C4 is middle C (MIDI 60).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Spelling {
    pub step: Step,
    pub octave: i8,
    pub accidental: Option<Accidental>,
}

impl Spelling {
    pub fn new(step: Step, octave: i8, accidental: Option<Accidental>) -> Spelling {
        Spelling {
            step,
            octave,
            accidental,
        }
    }

    /// Diatonic position counted in steps from C0. One per staff row.
    pub fn diatonic(self) -> i32 {
        self.octave as i32 * 7 + self.step.index()
    }

    /// The same accidental moved by a number of rows.
    pub fn moved_rows(self, rows: i32) -> Spelling {
        let d = self.diatonic() + rows;
        Spelling {
            step: Step::from_index(d),
            octave: d.div_euclid(7) as i8,
            accidental: self.accidental,
        }
    }

    /// MIDI pitch of the step and octave with a given alteration, before clef, ottava and transposition.
    pub fn midi_with(self, alteration: i8) -> i32 {
        (self.octave as i32 + 1) * 12 + self.step.semitones() + alteration as i32
    }

    /// "F#5", "Bb4", "E5": the name with the written accidental, if any.
    pub fn name(self) -> String {
        let acc = self.accidental.map(|a| a.code()).unwrap_or("");
        format!("{}{}{}", self.step.letter(), acc, self.octave)
    }
}

/// A key signature as a position on the circle of fifths: +1 is one sharp (G major / E minor), -1 one flat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct KeySig {
    pub fifths: i8,
}

impl KeySig {
    pub const SHARP_ORDER: [Step; 7] = [
        Step::F,
        Step::C,
        Step::G,
        Step::D,
        Step::A,
        Step::E,
        Step::B,
    ];
    pub const FLAT_ORDER: [Step; 7] = [
        Step::B,
        Step::E,
        Step::A,
        Step::D,
        Step::G,
        Step::C,
        Step::F,
    ];

    pub fn new(fifths: i8) -> KeySig {
        KeySig {
            fifths: fifths.clamp(-7, 7),
        }
    }

    /// The alteration the key gives to a step: +1, -1 or 0.
    pub fn alteration(self, step: Step) -> i8 {
        let n = self.fifths.unsigned_abs() as usize;
        if self.fifths > 0 && KeySig::SHARP_ORDER[..n].contains(&step) {
            1
        } else if self.fifths < 0 && KeySig::FLAT_ORDER[..n].contains(&step) {
            -1
        } else {
            0
        }
    }
}

/// Clef sign.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ClefSign {
    G,
    F,
    C,
}

/// A clef: the sign, the staff line it sits on (1 = bottom line) and its octave shift
/// (-1 for the tenor "treble 8vb" clef). Only the octave shift changes the sounding pitch;
/// the sign and line only change which row a note is drawn on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Clef {
    pub sign: ClefSign,
    pub line: i8,
    pub octave_shift: i8,
}

impl Clef {
    pub const TREBLE: Clef = Clef {
        sign: ClefSign::G,
        line: 2,
        octave_shift: 0,
    };
    pub const BASS: Clef = Clef {
        sign: ClefSign::F,
        line: 4,
        octave_shift: 0,
    };
    pub const ALTO: Clef = Clef {
        sign: ClefSign::C,
        line: 3,
        octave_shift: 0,
    };
    pub const TENOR: Clef = Clef {
        sign: ClefSign::C,
        line: 4,
        octave_shift: 0,
    };
    pub const TREBLE_8VB: Clef = Clef {
        sign: ClefSign::G,
        line: 2,
        octave_shift: -1,
    };

    /// Diatonic position (see [`Spelling::diatonic`]) of the note on the clef's line.
    fn reference(self) -> i32 {
        match self.sign {
            ClefSign::G => 4 * 7 + Step::G.index(),
            ClefSign::F => 3 * 7 + Step::F.index(),
            ClefSign::C => 4 * 7,
        }
    }

    /// Staff position of a written note: 0 is the middle line, +1 one row up (a space), +2 the next line.
    /// Lines are the even positions -4, -2, 0, 2, 4.
    pub fn position(self, spelling: Spelling) -> i32 {
        let line_pos = (self.line as i32 - 3) * 2;
        spelling.diatonic() - self.reference() + line_pos
    }

    /// The inverse of [`Clef::position`]: which step and octave sit at a staff position.
    pub fn spelling_at(self, position: i32) -> Spelling {
        let line_pos = (self.line as i32 - 3) * 2;
        let d = position - line_pos + self.reference();
        Spelling {
            step: Step::from_index(d),
            octave: d.div_euclid(7) as i8,
            accidental: None,
        }
    }
}

/// An 8va/8vb/15ma/15mb span on one staff. It shifts the pitch, never the row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Ottava {
    Up8,
    Down8,
    Up15,
    Down15,
}

impl Ottava {
    pub fn semitones(self) -> i32 {
        match self {
            Ottava::Up8 => 12,
            Ottava::Down8 => -12,
            Ottava::Up15 => 24,
            Ottava::Down15 => -24,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Ottava::Up8 => "8va",
            Ottava::Down8 => "8vb",
            Ottava::Up15 => "15ma",
            Ottava::Down15 => "15mb",
        }
    }

    pub fn from_code(s: &str) -> Option<Ottava> {
        Some(match s {
            "8va" => Ottava::Up8,
            "8vb" => Ottava::Down8,
            "15ma" => Ottava::Up15,
            "15mb" => Ottava::Down15,
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn middle_c_is_60() {
        assert_eq!(Spelling::new(Step::C, 4, None).midi_with(0), 60);
        assert_eq!(Spelling::new(Step::A, 4, None).midi_with(0), 69);
        assert_eq!(Spelling::new(Step::B, 3, None).midi_with(1), 60);
        assert_eq!(Spelling::new(Step::C, 4, None).midi_with(-1), 59);
    }

    #[test]
    fn key_alterations() {
        let e_minor = KeySig::new(1);
        assert_eq!(e_minor.alteration(Step::F), 1);
        assert_eq!(e_minor.alteration(Step::C), 0);
        let b_flat = KeySig::new(-2);
        assert_eq!(b_flat.alteration(Step::B), -1);
        assert_eq!(b_flat.alteration(Step::E), -1);
        assert_eq!(b_flat.alteration(Step::A), 0);
        let c_sharp = KeySig::new(7);
        assert!(Step::ALL.iter().all(|s| c_sharp.alteration(*s) == 1));
        assert_eq!(KeySig::new(9).fifths, 7);
    }

    #[test]
    fn clef_positions() {
        // Treble: bottom line E4 is -4, middle line B4 is 0, top line F5 is +4.
        let t = Clef::TREBLE;
        assert_eq!(t.position(Spelling::new(Step::E, 4, None)), -4);
        assert_eq!(t.position(Spelling::new(Step::B, 4, None)), 0);
        assert_eq!(t.position(Spelling::new(Step::F, 5, None)), 4);
        assert_eq!(t.position(Spelling::new(Step::C, 4, None)), -6);
        // Bass: middle line D3, top line A3, bottom line G2.
        let b = Clef::BASS;
        assert_eq!(b.position(Spelling::new(Step::D, 3, None)), 0);
        assert_eq!(b.position(Spelling::new(Step::A, 3, None)), 4);
        assert_eq!(b.position(Spelling::new(Step::G, 2, None)), -4);
        assert_eq!(b.position(Spelling::new(Step::C, 4, None)), 6);
        // Alto: middle line is C4.
        assert_eq!(Clef::ALTO.position(Spelling::new(Step::C, 4, None)), 0);
        assert_eq!(Clef::TENOR.position(Spelling::new(Step::A, 3, None)), 0);
    }

    #[test]
    fn clef_position_round_trip() {
        for clef in [
            Clef::TREBLE,
            Clef::BASS,
            Clef::ALTO,
            Clef::TENOR,
            Clef::TREBLE_8VB,
        ] {
            for pos in -20..20 {
                assert_eq!(clef.position(clef.spelling_at(pos)), pos);
            }
        }
    }

    #[test]
    fn moving_rows_crosses_octaves() {
        let b4 = Spelling::new(Step::B, 4, Some(Accidental::Flat));
        let c5 = b4.moved_rows(1);
        assert_eq!((c5.step, c5.octave), (Step::C, 5));
        assert_eq!(c5.accidental, Some(Accidental::Flat));
        let a3 = Spelling::new(Step::C, 4, None).moved_rows(-2);
        assert_eq!((a3.step, a3.octave), (Step::A, 3));
    }

    #[test]
    fn codes_round_trip() {
        for a in [-2, -1, 0, 1, 2] {
            let acc = Accidental::from_alteration(a).unwrap();
            assert_eq!(Accidental::from_code(acc.code()), Some(acc));
            assert_eq!(acc.alteration(), a);
        }
        for o in [Ottava::Up8, Ottava::Down8, Ottava::Up15, Ottava::Down15] {
            assert_eq!(Ottava::from_code(o.code()), Some(o));
        }
        assert_eq!(
            Spelling::new(Step::F, 5, Some(Accidental::Sharp)).name(),
            "F#5"
        );
    }
}
