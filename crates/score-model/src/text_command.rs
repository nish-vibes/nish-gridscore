//! Typed commands for the command palette and popovers: `key Eb`, `time 3/4`, `tempo 96`,
//! `velocity 90`, `transpose -2`, `octave up`, `length 1/8`, `title Night song`.

use crate::commands::Command;
use crate::model::*;

/// Where a typed command applies: the selected notes, and the bar and tick of the caret or selection.
#[derive(Debug, Clone, Default)]
pub struct TextContext {
    pub selection: Vec<Id>,
    pub measure: u32,
    pub tick: Tick,
}

/// One line of help for the palette: what to type and what it does.
pub const HELP: &[(&str, &str)] = &[
    ("key Eb · key F#m · key 2b", "Key signature from this bar"),
    ("time 3/4", "Time signature from this bar"),
    ("tempo 96", "Tempo from here, in quarter notes per minute"),
    ("velocity 90", "Velocity of the selected notes (1 to 127)"),
    ("transpose -2", "Move the selected notes by semitones"),
    ("octave up · octave down", "Move the selected notes by an octave"),
    ("length 1/8 · length 3/8", "Length of the selected notes"),
    ("title Night song", "Title of the score"),
];

const MAJOR: [&str; 15] = ["Cb", "Gb", "Db", "Ab", "Eb", "Bb", "F", "C", "G", "D", "A", "E", "B", "F#", "C#"];
const MINOR: [&str; 15] = ["Ab", "Eb", "Bb", "F", "C", "G", "D", "A", "E", "B", "F#", "C#", "G#", "D#", "A#"];

/// Reads a key: "Eb", "eb major", "F#m", "f# minor", "3#", "2b", "0", "-3".
pub fn parse_key(text: &str) -> Option<KeySig> {
    let t = text.trim().to_lowercase().replace('♯', "#").replace('♭', "b");
    let t = t.replace(" major", "").replace(" maj", "");
    if let Ok(n) = t.parse::<i8>() {
        return (-7..=7).contains(&n).then(|| KeySig::new(n));
    }
    if let Some(n) = t.strip_suffix('#').and_then(|n| n.parse::<i8>().ok()) {
        return (0..=7).contains(&n).then(|| KeySig::new(n));
    }
    if let Some(n) = t.strip_suffix('b').and_then(|n| n.trim().parse::<i8>().ok()) {
        return (0..=7).contains(&n).then(|| KeySig::new(-n));
    }
    let (name, minor) = if let Some(n) = t.strip_suffix(" minor").or_else(|| t.strip_suffix(" min")) {
        (n.trim().to_string(), true)
    } else if let Some(n) = t.strip_suffix('m').filter(|n| !n.is_empty()) {
        (n.to_string(), true)
    } else {
        (t.clone(), false)
    };
    let list = if minor { MINOR } else { MAJOR };
    list.iter().position(|k| k.to_lowercase() == name).map(|i| KeySig::new(i as i8 - 7))
}

/// Reads a note length: "1/8", "3/8", "1/4.", "1/2", "1" (a whole note).
pub fn parse_length(text: &str) -> Option<Tick> {
    let t = text.trim();
    let (t, dotted) = t.strip_suffix('.').map(|x| (x, true)).unwrap_or((t, false));
    let whole = 4 * TICKS_PER_QUARTER;
    let len = match t.split_once('/') {
        Some((n, d)) => {
            let (n, d): (i64, i64) = (n.trim().parse().ok()?, d.trim().parse().ok()?);
            if n <= 0 || d <= 0 || whole * n % d != 0 {
                return None;
            }
            whole * n / d
        }
        None => whole * t.parse::<i64>().ok().filter(|n| *n > 0)?,
    };
    Some(if dotted { len + len / 2 } else { len })
}

/// Turns a typed line into a command.
pub fn parse_text_command(text: &str, ctx: &TextContext) -> Result<Command, String> {
    let text = text.trim();
    let (word, rest) = text.split_once(char::is_whitespace).map(|(w, r)| (w, r.trim())).unwrap_or((text, ""));
    let needs_selection = || {
        if ctx.selection.is_empty() {
            Err("select some notes first".to_string())
        } else {
            Ok(ctx.selection.clone())
        }
    };
    match word.to_lowercase().as_str() {
        "key" => {
            if rest.is_empty() || rest == "none" {
                return Ok(Command::SetKey { measure: ctx.measure, key: None });
            }
            let key = parse_key(rest).ok_or_else(|| format!("cannot read the key \u{201c}{rest}\u{201d}"))?;
            Ok(Command::SetKey { measure: ctx.measure, key: Some(key) })
        }
        "time" | "meter" => {
            let (n, d) = rest.split_once('/').ok_or("type the time signature like 3/4")?;
            let n: u8 = n.trim().parse().map_err(|_| "the top number must be 1 to 255".to_string())?;
            let d: u8 = d.trim().parse().map_err(|_| "the bottom number must be 1, 2, 4, 8, 16 or 32".to_string())?;
            Ok(Command::SetMeter { measure: ctx.measure, meter: Some((n, d)) })
        }
        "tempo" | "bpm" => {
            let bpm: f64 =
                rest.trim_end_matches("bpm").trim().parse().map_err(|_| "type the tempo like 96".to_string())?;
            if !(10.0..=400.0).contains(&bpm) {
                return Err("tempo must be 10 to 400".into());
            }
            Ok(Command::SetTempo { tick: ctx.tick, bpm: Some(bpm) })
        }
        "velocity" | "vel" => {
            let v: u8 = rest.parse().ok().filter(|v| (1..=127).contains(v)).ok_or("velocity must be 1 to 127")?;
            Ok(Command::SetVelocity { ids: needs_selection()?, velocity: v })
        }
        "transpose" => {
            let s: i32 =
                rest.trim_start_matches('+').parse().map_err(|_| "type semitones like +2 or -3".to_string())?;
            Ok(Command::MoveSemitones { ids: needs_selection()?, semitones: s })
        }
        "octave" => {
            let o = match rest {
                "up" | "+1" | "1" => 1,
                "down" | "-1" => -1,
                _ => return Err("type octave up or octave down".into()),
            };
            Ok(Command::MoveOctaves { ids: needs_selection()?, octaves: o })
        }
        "length" | "len" => {
            let len = parse_length(rest).ok_or("type the length like 1/8 or 3/8")?;
            Ok(Command::SetLength { ids: needs_selection()?, len })
        }
        "title" => {
            if rest.is_empty() {
                Err("type the title after the word title".into())
            } else {
                Ok(Command::SetTitle(rest.to_string()))
            }
        }
        "" => Err("type a command".into()),
        other => Err(format!("unknown command \u{201c}{other}\u{201d}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const Q: Tick = TICKS_PER_QUARTER;

    fn ctx() -> TextContext {
        TextContext { selection: vec![4, 5], measure: 2, tick: 8 * Q }
    }

    #[test]
    fn keys() {
        for (text, fifths) in [
            ("C", 0),
            ("Eb", -3),
            ("eb major", -3),
            ("F#", 6),
            ("F#m", 3),
            ("f# minor", 3),
            ("Em", 1),
            ("Am", 0),
            ("Bbm", -5),
            ("3#", 3),
            ("2b", -2),
            ("-4", -4),
            ("C#", 7),
            ("Cb", -7),
            ("E♭", -3),
        ] {
            assert_eq!(parse_key(text), Some(KeySig::new(fifths)), "{text}");
        }
        for bad in ["H", "8#", "x minor", "", "m"] {
            assert_eq!(parse_key(bad), None, "{bad}");
        }
    }

    #[test]
    fn lengths() {
        assert_eq!(parse_length("1/4"), Some(Q));
        assert_eq!(parse_length("1/8"), Some(Q / 2));
        assert_eq!(parse_length("3/8"), Some(3 * Q / 2));
        assert_eq!(parse_length("1/4."), Some(3 * Q / 2));
        assert_eq!(parse_length("1"), Some(4 * Q));
        assert_eq!(parse_length("1/7"), None);
        assert_eq!(parse_length("0/4"), None);
        assert_eq!(parse_length("x"), None);
    }

    #[test]
    fn commands() {
        let c = ctx();
        assert_eq!(
            parse_text_command("key Eb", &c).unwrap(),
            Command::SetKey { measure: 2, key: Some(KeySig::new(-3)) }
        );
        assert_eq!(parse_text_command("key none", &c).unwrap(), Command::SetKey { measure: 2, key: None });
        assert_eq!(parse_text_command("time 6/8", &c).unwrap(), Command::SetMeter { measure: 2, meter: Some((6, 8)) });
        assert_eq!(parse_text_command("tempo 96", &c).unwrap(), Command::SetTempo { tick: 8 * Q, bpm: Some(96.0) });
        assert_eq!(
            parse_text_command("velocity 90", &c).unwrap(),
            Command::SetVelocity { ids: vec![4, 5], velocity: 90 }
        );
        assert_eq!(
            parse_text_command("transpose +2", &c).unwrap(),
            Command::MoveSemitones { ids: vec![4, 5], semitones: 2 }
        );
        assert_eq!(
            parse_text_command("octave down", &c).unwrap(),
            Command::MoveOctaves { ids: vec![4, 5], octaves: -1 }
        );
        assert_eq!(parse_text_command("length 1/8", &c).unwrap(), Command::SetLength { ids: vec![4, 5], len: Q / 2 });
        assert_eq!(parse_text_command("  title   Night song ", &c).unwrap(), Command::SetTitle("Night song".into()));
    }

    #[test]
    fn helpful_errors() {
        let empty = TextContext::default();
        assert_eq!(parse_text_command("velocity 90", &empty).unwrap_err(), "select some notes first");
        assert!(parse_text_command("velocity 900", &ctx()).unwrap_err().contains("1 to 127"));
        assert!(parse_text_command("key H", &ctx()).unwrap_err().contains("H"));
        assert!(parse_text_command("fly", &ctx()).unwrap_err().contains("unknown"));
        assert!(parse_text_command("tempo 1000", &ctx()).is_err());
        assert!(parse_text_command("", &ctx()).is_err());
    }
}
