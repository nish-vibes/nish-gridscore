//! Commands as JSON, the way the UI sends them.
//!
//! `{"cmd": "moveRows", "ids": [12, 13], "rows": 1}`

use crate::commands::Command;
use crate::file::parse_spelling;
use crate::json::Value;
use crate::model::*;

fn ids(v: &Value) -> Result<Vec<Id>, String> {
    let list = v.get("ids").and_then(|x| x.as_array()).ok_or("missing ids")?;
    list.iter()
        .map(|x| x.as_i64().filter(|n| *n >= 0).map(|n| n as Id).ok_or_else(|| "ids must be whole numbers".to_string()))
        .collect()
}

fn int(v: &Value, key: &str) -> Result<i64, String> {
    v.get(key).and_then(|x| x.as_i64()).ok_or_else(|| format!("missing whole number {key}"))
}

fn opt_int(v: &Value, key: &str) -> Result<Option<i64>, String> {
    match v.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(x) => x.as_i64().map(Some).ok_or_else(|| format!("{key} must be a whole number")),
    }
}

fn boolean(v: &Value, key: &str) -> Result<bool, String> {
    v.get(key).and_then(|x| x.as_bool()).ok_or_else(|| format!("missing true/false {key}"))
}

fn small<T: TryFrom<i64>>(n: i64, what: &str) -> Result<T, String> {
    T::try_from(n).map_err(|_| format!("{what} {n} is out of range"))
}

fn accidental(v: &Value) -> Result<Option<Accidental>, String> {
    match v.get("accidental") {
        None | Some(Value::Null) => Ok(None),
        Some(x) => {
            let code = x.as_str().ok_or("accidental must be text")?;
            Accidental::from_code(code).map(Some).ok_or_else(|| format!("unknown accidental {code}"))
        }
    }
}

/// Reads a command from JSON.
pub fn command_from_json(v: &Value) -> Result<Command, String> {
    let cmd = v.get("cmd").and_then(|x| x.as_str()).ok_or("missing cmd")?;
    Ok(match cmd {
        "addNote" => {
            let pitch = v.get("pitch").and_then(|x| x.as_str()).ok_or("missing pitch")?;
            Command::AddNote {
                staff: small(int(v, "staff")?, "staff")?,
                start: int(v, "start")?,
                len: int(v, "len")?,
                spelling: parse_spelling(pitch).ok_or_else(|| format!("cannot read pitch {pitch}"))?,
                velocity: small(opt_int(v, "velocity")?.unwrap_or(80), "velocity")?,
            }
        }
        "deleteNotes" => Command::DeleteNotes { ids: ids(v)? },
        "moveRows" => Command::MoveRows { ids: ids(v)?, rows: small(int(v, "rows")?, "rows")? },
        "moveOctaves" => Command::MoveOctaves { ids: ids(v)?, octaves: small(int(v, "octaves")?, "octaves")? },
        "moveSemitones" => {
            Command::MoveSemitones { ids: ids(v)?, semitones: small(int(v, "semitones")?, "semitones")? }
        }
        "moveTime" => Command::MoveTime { ids: ids(v)?, ticks: int(v, "ticks")? },
        "setLength" => Command::SetLength { ids: ids(v)?, len: int(v, "len")? },
        "changeLength" => Command::ChangeLength { ids: ids(v)?, by: int(v, "by")? },
        "setVelocity" => Command::SetVelocity { ids: ids(v)?, velocity: small(int(v, "velocity")?, "velocity")? },
        "setAccidental" => Command::SetAccidental { ids: ids(v)?, accidental: accidental(v)? },
        "respell" => Command::Respell { ids: ids(v)? },
        "setTie" => Command::SetTie { ids: ids(v)?, tie: boolean(v, "tie")? },
        "setCourtesy" => Command::SetCourtesy { ids: ids(v)?, courtesy: boolean(v, "courtesy")? },
        "moveToStaff" => Command::MoveToStaff { ids: ids(v)?, staff: small(int(v, "staff")?, "staff")? },
        "setKey" => Command::SetKey {
            measure: small(int(v, "measure")?, "measure")?,
            key: opt_int(v, "fifths")?.map(|f| small::<i8>(f, "fifths").map(KeySig::new)).transpose()?,
        },
        "setMeter" => {
            let meter = match (opt_int(v, "numerator")?, opt_int(v, "denominator")?) {
                (Some(n), Some(d)) => Some((small(n, "numerator")?, small(d, "denominator")?)),
                _ => None,
            };
            Command::SetMeter { measure: small(int(v, "measure")?, "measure")?, meter }
        }
        "setTempo" => Command::SetTempo { tick: int(v, "tick")?, bpm: v.get("bpm").and_then(|x| x.as_f64()) },
        "setTitle" => Command::SetTitle(v.get("title").and_then(|x| x.as_str()).ok_or("missing title")?.to_string()),
        "batch" => {
            let list = v.get("commands").and_then(|x| x.as_array()).ok_or("missing commands")?;
            Command::Batch(list.iter().map(command_from_json).collect::<Result<_, _>>()?)
        }
        other => return Err(format!("unknown command {other}")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::parse;

    fn read(s: &str) -> Result<Command, String> {
        command_from_json(&parse(s).unwrap())
    }

    #[test]
    fn reads_every_command() {
        assert_eq!(
            read(r##"{"cmd":"addNote","staff":2,"start":960,"len":480,"pitch":"F#5"}"##).unwrap(),
            Command::AddNote { staff: 2, start: 960, len: 480, spelling: parse_spelling("F#5").unwrap(), velocity: 80 }
        );
        assert_eq!(
            read(r#"{"cmd":"moveRows","ids":[4,5],"rows":-1}"#).unwrap(),
            Command::MoveRows { ids: vec![4, 5], rows: -1 }
        );
        assert_eq!(
            read(r#"{"cmd":"setAccidental","ids":[4],"accidental":"b"}"#).unwrap(),
            Command::SetAccidental { ids: vec![4], accidental: Some(Accidental::Flat) }
        );
        assert_eq!(
            read(r#"{"cmd":"setAccidental","ids":[4],"accidental":null}"#).unwrap(),
            Command::SetAccidental { ids: vec![4], accidental: None }
        );
        assert_eq!(
            read(r#"{"cmd":"setKey","measure":2,"fifths":-3}"#).unwrap(),
            Command::SetKey { measure: 2, key: Some(KeySig::new(-3)) }
        );
        assert_eq!(read(r#"{"cmd":"setKey","measure":2}"#).unwrap(), Command::SetKey { measure: 2, key: None });
        assert_eq!(
            read(r#"{"cmd":"setMeter","measure":0,"numerator":6,"denominator":8}"#).unwrap(),
            Command::SetMeter { measure: 0, meter: Some((6, 8)) }
        );
        assert_eq!(
            read(r#"{"cmd":"setTempo","tick":0,"bpm":72.5}"#).unwrap(),
            Command::SetTempo { tick: 0, bpm: Some(72.5) }
        );
        for s in [
            r#"{"cmd":"deleteNotes","ids":[1]}"#,
            r#"{"cmd":"moveSemitones","ids":[1],"semitones":1}"#,
            r#"{"cmd":"moveTime","ids":[1],"ticks":-240}"#,
            r#"{"cmd":"setLength","ids":[1],"len":240}"#,
            r#"{"cmd":"changeLength","ids":[1],"by":-240}"#,
            r#"{"cmd":"setVelocity","ids":[1],"velocity":100}"#,
            r#"{"cmd":"respell","ids":[1]}"#,
            r#"{"cmd":"setTie","ids":[1],"tie":true}"#,
            r#"{"cmd":"setCourtesy","ids":[1],"courtesy":false}"#,
            r#"{"cmd":"moveToStaff","ids":[1],"staff":3}"#,
            r#"{"cmd":"setTitle","title":"x"}"#,
            r#"{"cmd":"batch","commands":[{"cmd":"moveTime","ids":[1],"ticks":480},{"cmd":"moveRows","ids":[1],"rows":2}]}"#,
        ] {
            assert!(read(s).is_ok(), "{s}");
        }
    }

    #[test]
    fn rejects_bad_commands() {
        for s in [
            r#"{}"#,
            r#"{"cmd":"fly"}"#,
            r#"{"cmd":"moveRows","ids":[1]}"#,
            r#"{"cmd":"moveRows","ids":[-1],"rows":1}"#,
            r#"{"cmd":"setVelocity","ids":[1],"velocity":900}"#,
            r#"{"cmd":"addNote","staff":2,"start":0,"len":1,"pitch":"H2"}"#,
            r#"{"cmd":"setAccidental","ids":[1],"accidental":"?"}"#,
        ] {
            assert!(read(s).is_err(), "{s}");
        }
    }
}
