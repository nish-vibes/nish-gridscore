//! The `.nishgrid` project file: readable JSON with a schema version.
//!
//! ```text
//! { "format": "nishgrid", "schema": 1, "project": { ... }, "snapshots": [ ... ] }
//! ```
//!
//! Notes are written compactly, one object per note, with the pitch as its spelling
//! (for example "F#5", "Bb4", "En4" for a written natural). Fields at their default value are left out.

use crate::history::Snapshot;
use crate::json::{int, num, obj, parse, string, Value};
use crate::model::*;
use std::collections::HashSet;
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadError {
    /// Where in the file, for example "project.tracks[0].staves[1].notes[12].pitch".
    pub path: String,
    pub message: String,
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.path.is_empty() {
            write!(f, "{}", self.message)
        } else {
            write!(f, "{}: {}", self.path, self.message)
        }
    }
}

impl std::error::Error for LoadError {}

/// A loaded file: the project and its saved snapshots.
#[derive(Debug, Clone, PartialEq)]
pub struct Document {
    pub project: Project,
    pub snapshots: Vec<Snapshot>,
}

pub fn save(project: &Project, snapshots: &[Snapshot]) -> String {
    obj(vec![
        ("format", string("nishgrid")),
        ("schema", int(SCHEMA_VERSION as i64)),
        ("project", project_to_json(project)),
        (
            "snapshots",
            Value::Array(
                snapshots
                    .iter()
                    .map(|s| {
                        obj(vec![
                            ("name", string(&s.name)),
                            ("time", int(s.time_ms)),
                            ("project", project_to_json(&s.project)),
                        ])
                    })
                    .collect(),
            ),
        ),
    ])
    .to_pretty()
}

pub fn load(text: &str) -> Result<Document, LoadError> {
    let root = parse(text).map_err(|e| LoadError {
        path: String::new(),
        message: e.to_string(),
    })?;
    let r = Reader {
        path: String::new(),
    };
    if r.field(&root, "format")?.as_str() != Some("nishgrid") {
        return Err(r.error("not a NiSH GridScore project file"));
    }
    let schema = r.int(&root, "schema")?;
    if schema > SCHEMA_VERSION as i64 {
        return Err(r.error(&format!(
            "made by a newer version of GridScore (file schema {schema}, this version reads up to {SCHEMA_VERSION})"
        )));
    }
    if schema < 1 {
        return Err(r.error(&format!("unknown schema {schema}")));
    }
    let project = project_from_json(r.field(&root, "project")?, &r.at("project"))?;
    let mut snapshots = Vec::new();
    if let Some(list) = root.get("snapshots") {
        let rs = r.at("snapshots");
        for (i, s) in rs.array(list)?.iter().enumerate() {
            let ri = rs.index(i);
            snapshots.push(Snapshot {
                name: ri.str(s, "name")?.to_string(),
                time_ms: ri.int(s, "time")?,
                project: project_from_json(ri.field(s, "project")?, &ri.at("project"))?,
            });
        }
    }
    Ok(Document { project, snapshots })
}

// Writing.

fn clef_to_json(c: Clef) -> Value {
    let named = [
        (Clef::TREBLE, "treble"),
        (Clef::BASS, "bass"),
        (Clef::ALTO, "alto"),
        (Clef::TENOR, "tenor"),
        (Clef::TREBLE_8VB, "treble8vb"),
    ];
    if let Some((_, name)) = named.iter().find(|(k, _)| *k == c) {
        return string(name);
    }
    let sign = match c.sign {
        ClefSign::G => "G",
        ClefSign::F => "F",
        ClefSign::C => "C",
    };
    obj(vec![
        ("sign", string(sign)),
        ("line", int(c.line as i64)),
        ("octave", int(c.octave_shift as i64)),
    ])
}

fn note_to_json(n: &Note) -> Value {
    let mut f = vec![
        ("id", int(n.id as i64)),
        ("start", int(n.start)),
        ("len", int(n.len)),
        ("pitch", string(&n.spelling.name())),
        ("vel", int(n.velocity as i64)),
    ];
    if n.voice != 1 {
        f.push(("voice", int(n.voice as i64)));
    }
    if n.tie_forward {
        f.push(("tie", Value::Bool(true)));
    }
    if n.courtesy {
        f.push(("courtesy", Value::Bool(true)));
    }
    if let Some(t) = n.tuplet {
        f.push(("tuplet", int(t as i64)));
    }
    if !n.articulations.is_empty() {
        f.push((
            "art",
            Value::Array(n.articulations.iter().map(|a| string(a.code())).collect()),
        ));
    }
    if let Some(p) = n.played {
        f.push(("played", Value::Array(vec![int(p.start), int(p.len)])));
    }
    obj(f)
}

fn project_to_json(p: &Project) -> Value {
    let tracks = p
        .tracks
        .iter()
        .map(|t| {
            let staves = t
                .staves
                .iter()
                .map(|s| {
                    obj(vec![
                        ("id", int(s.id as i64)),
                        (
                            "clefs",
                            Value::Array(
                                s.clefs
                                    .iter()
                                    .map(|c| {
                                        obj(vec![
                                            ("tick", int(c.tick)),
                                            ("clef", clef_to_json(c.clef)),
                                        ])
                                    })
                                    .collect(),
                            ),
                        ),
                        (
                            "ottavas",
                            Value::Array(
                                s.ottavas
                                    .iter()
                                    .map(|o| {
                                        obj(vec![
                                            ("kind", string(o.kind.code())),
                                            ("start", int(o.start)),
                                            ("end", int(o.end)),
                                        ])
                                    })
                                    .collect(),
                            ),
                        ),
                        (
                            "notes",
                            Value::Array(s.notes.iter().map(note_to_json).collect()),
                        ),
                    ])
                })
                .collect();
            obj(vec![
                ("id", int(t.id as i64)),
                ("name", string(&t.name)),
                ("instrument", string(&t.instrument)),
                ("channel", int(t.midi_channel as i64)),
                ("transposition", int(t.transposition as i64)),
                ("staves", Value::Array(staves)),
            ])
        })
        .collect();
    obj(vec![
        ("title", string(&p.title)),
        ("nextId", int(p.next_id as i64)),
        (
            "tempo",
            Value::Array(
                p.tempo_map
                    .iter()
                    .map(|t| obj(vec![("tick", int(t.tick)), ("bpm", num(t.bpm))]))
                    .collect(),
            ),
        ),
        (
            "meter",
            Value::Array(
                p.meter_map
                    .iter()
                    .map(|m| {
                        obj(vec![
                            ("measure", int(m.measure as i64)),
                            (
                                "time",
                                string(&format!("{}/{}", m.numerator, m.denominator)),
                            ),
                        ])
                    })
                    .collect(),
            ),
        ),
        (
            "key",
            Value::Array(
                p.key_map
                    .iter()
                    .map(|k| {
                        obj(vec![
                            ("measure", int(k.measure as i64)),
                            ("fifths", int(k.key.fifths as i64)),
                        ])
                    })
                    .collect(),
            ),
        ),
        (
            "markers",
            Value::Array(
                p.markers
                    .iter()
                    .map(|m| {
                        obj(vec![
                            ("id", int(m.id as i64)),
                            ("tick", int(m.tick)),
                            ("name", string(&m.name)),
                        ])
                    })
                    .collect(),
            ),
        ),
        ("tracks", Value::Array(tracks)),
    ])
}

// Reading.

struct Reader {
    path: String,
}

impl Reader {
    fn at(&self, key: &str) -> Reader {
        Reader {
            path: if self.path.is_empty() {
                key.to_string()
            } else {
                format!("{}.{key}", self.path)
            },
        }
    }
    fn index(&self, i: usize) -> Reader {
        Reader {
            path: format!("{}[{i}]", self.path),
        }
    }
    fn error(&self, message: &str) -> LoadError {
        LoadError {
            path: self.path.clone(),
            message: message.to_string(),
        }
    }
    fn field<'v>(&self, v: &'v Value, key: &str) -> Result<&'v Value, LoadError> {
        v.get(key).ok_or_else(|| self.at(key).error("missing"))
    }
    fn int(&self, v: &Value, key: &str) -> Result<i64, LoadError> {
        self.field(v, key)?
            .as_i64()
            .ok_or_else(|| self.at(key).error("expected a whole number"))
    }
    fn int_in<T: TryFrom<i64>>(&self, v: &Value, key: &str) -> Result<T, LoadError> {
        let n = self.int(v, key)?;
        T::try_from(n).map_err(|_| self.at(key).error(&format!("{n} is out of range")))
    }
    fn opt_int_in<T: TryFrom<i64>>(
        &self,
        v: &Value,
        key: &str,
        default: T,
    ) -> Result<T, LoadError> {
        if v.get(key).is_some() {
            self.int_in(v, key)
        } else {
            Ok(default)
        }
    }
    fn str<'v>(&self, v: &'v Value, key: &str) -> Result<&'v str, LoadError> {
        self.field(v, key)?
            .as_str()
            .ok_or_else(|| self.at(key).error("expected text"))
    }
    fn opt_bool(&self, v: &Value, key: &str) -> Result<bool, LoadError> {
        match v.get(key) {
            None => Ok(false),
            Some(b) => b
                .as_bool()
                .ok_or_else(|| self.at(key).error("expected true or false")),
        }
    }
    fn array<'v>(&self, v: &'v Value) -> Result<&'v [Value], LoadError> {
        v.as_array().ok_or_else(|| self.error("expected a list"))
    }
    fn list<'v>(&self, v: &'v Value, key: &str) -> Result<&'v [Value], LoadError> {
        match v.get(key) {
            None => Ok(&[]),
            Some(l) => self.at(key).array(l),
        }
    }
}

/// Parses "F#5", "Bbb4", "En4", "C-1".
pub fn parse_spelling(s: &str) -> Option<Spelling> {
    let mut chars = s.chars();
    let step = Step::from_letter(chars.next()?)?;
    let rest = chars.as_str();
    let split = rest.find(|c: char| c.is_ascii_digit() || c == '-')?;
    let (acc, oct) = rest.split_at(split);
    let accidental = if acc.is_empty() {
        None
    } else {
        Some(Accidental::from_code(acc)?)
    };
    let octave: i8 = oct.parse().ok()?;
    Some(Spelling::new(step, octave, accidental))
}

fn clef_from_json(v: &Value, r: &Reader) -> Result<Clef, LoadError> {
    if let Some(name) = v.as_str() {
        return Ok(match name {
            "treble" => Clef::TREBLE,
            "bass" => Clef::BASS,
            "alto" => Clef::ALTO,
            "tenor" => Clef::TENOR,
            "treble8vb" => Clef::TREBLE_8VB,
            _ => return Err(r.error(&format!("unknown clef \"{name}\""))),
        });
    }
    let sign = match r.str(v, "sign")? {
        "G" => ClefSign::G,
        "F" => ClefSign::F,
        "C" => ClefSign::C,
        other => {
            return Err(r
                .at("sign")
                .error(&format!("unknown clef sign \"{other}\"")))
        }
    };
    let line: i8 = r.int_in(v, "line")?;
    if !(1..=5).contains(&line) {
        return Err(r.at("line").error("clef line must be 1 to 5"));
    }
    Ok(Clef {
        sign,
        line,
        octave_shift: r.opt_int_in(v, "octave", 0)?,
    })
}

fn note_from_json(v: &Value, r: &Reader) -> Result<Note, LoadError> {
    let pitch = r.str(v, "pitch")?;
    let spelling = parse_spelling(pitch).ok_or_else(|| {
        r.at("pitch")
            .error(&format!("cannot read pitch \"{pitch}\""))
    })?;
    let len = r.int(v, "len")?;
    if len <= 0 {
        return Err(r.at("len").error("must be more than 0"));
    }
    let start = r.int(v, "start")?;
    if start < 0 {
        return Err(r.at("start").error("must not be negative"));
    }
    let velocity: u8 = r.int_in(v, "vel")?;
    if !(1..=127).contains(&velocity) {
        return Err(r.at("vel").error("must be 1 to 127"));
    }
    let mut articulations = Vec::new();
    let ra = r.at("art");
    for (i, a) in r.list(v, "art")?.iter().enumerate() {
        let code = a
            .as_str()
            .ok_or_else(|| ra.index(i).error("expected text"))?;
        articulations.push(Articulation::from_code(code).ok_or_else(|| {
            ra.index(i)
                .error(&format!("unknown articulation \"{code}\""))
        })?);
    }
    let played = match v.get("played") {
        None => None,
        Some(p) => {
            let rp = r.at("played");
            let a = rp.array(p)?;
            match a {
                [s, l] => Some(PlayedOffset {
                    start: s
                        .as_i64()
                        .ok_or_else(|| rp.error("expected whole numbers"))?,
                    len: l
                        .as_i64()
                        .ok_or_else(|| rp.error("expected whole numbers"))?,
                }),
                _ => return Err(rp.error("expected [start offset, length offset]")),
            }
        }
    };
    Ok(Note {
        id: r.int_in(v, "id")?,
        start,
        len,
        spelling,
        courtesy: r.opt_bool(v, "courtesy")?,
        velocity,
        voice: r.opt_int_in(v, "voice", 1)?,
        tie_forward: r.opt_bool(v, "tie")?,
        tuplet: if v.get("tuplet").is_some() {
            Some(r.int_in(v, "tuplet")?)
        } else {
            None
        },
        articulations,
        played,
    })
}

fn project_from_json(v: &Value, r: &Reader) -> Result<Project, LoadError> {
    let mut ids = HashSet::new();
    let mut claim = |id: Id, r: &Reader| -> Result<Id, LoadError> {
        if ids.insert(id) {
            Ok(id)
        } else {
            Err(r.error(&format!("id {id} is used twice")))
        }
    };

    let mut tempo_map = Vec::new();
    let rt = r.at("tempo");
    for (i, t) in r.list(v, "tempo")?.iter().enumerate() {
        let ri = rt.index(i);
        let bpm = ri
            .field(t, "bpm")?
            .as_f64()
            .filter(|b| b.is_finite() && *b > 0.0)
            .ok_or_else(|| ri.at("bpm").error("must be above 0"))?;
        tempo_map.push(TempoPoint {
            tick: ri.int(t, "tick")?,
            bpm,
        });
    }

    let mut meter_map = Vec::new();
    let rm = r.at("meter");
    for (i, m) in r.list(v, "meter")?.iter().enumerate() {
        let ri = rm.index(i);
        let time = ri.str(m, "time")?;
        let parsed = time
            .split_once('/')
            .and_then(|(n, d)| Some((n.parse::<u8>().ok()?, d.parse::<u8>().ok()?)));
        let (numerator, denominator) = parsed
            .filter(|(n, d)| *n > 0 && matches!(d, 1 | 2 | 4 | 8 | 16 | 32))
            .ok_or_else(|| {
                ri.at("time")
                    .error(&format!("cannot read time signature \"{time}\""))
            })?;
        meter_map.push(MeterChange {
            measure: ri.int_in(m, "measure")?,
            numerator,
            denominator,
        });
    }

    let mut key_map = Vec::new();
    let rk = r.at("key");
    for (i, k) in r.list(v, "key")?.iter().enumerate() {
        let ri = rk.index(i);
        let fifths: i8 = ri.int_in(k, "fifths")?;
        if !(-7..=7).contains(&fifths) {
            return Err(ri.at("fifths").error("must be -7 to 7"));
        }
        key_map.push(KeyChange {
            measure: ri.int_in(k, "measure")?,
            key: KeySig::new(fifths),
        });
    }

    let mut markers = Vec::new();
    let rmk = r.at("markers");
    for (i, m) in r.list(v, "markers")?.iter().enumerate() {
        let ri = rmk.index(i);
        markers.push(Marker {
            id: claim(ri.int_in(m, "id")?, &ri)?,
            tick: ri.int(m, "tick")?,
            name: ri.str(m, "name")?.to_string(),
        });
    }

    let mut tracks = Vec::new();
    let rtr = r.at("tracks");
    for (ti, t) in r.list(v, "tracks")?.iter().enumerate() {
        let rti = rtr.index(ti);
        let mut staves = Vec::new();
        let rs = rti.at("staves");
        for (si, s) in rti.list(t, "staves")?.iter().enumerate() {
            let rsi = rs.index(si);
            let mut clefs = Vec::new();
            let rc = rsi.at("clefs");
            for (ci, c) in rsi.list(s, "clefs")?.iter().enumerate() {
                let rci = rc.index(ci);
                clefs.push(ClefChange {
                    tick: rci.int(c, "tick")?,
                    clef: clef_from_json(rci.field(c, "clef")?, &rci.at("clef"))?,
                });
            }
            let mut ottavas = Vec::new();
            let ro = rsi.at("ottavas");
            for (oi, o) in rsi.list(s, "ottavas")?.iter().enumerate() {
                let roi = ro.index(oi);
                let code = roi.str(o, "kind")?;
                let kind = Ottava::from_code(code)
                    .ok_or_else(|| roi.at("kind").error(&format!("unknown ottava \"{code}\"")))?;
                ottavas.push(OttavaSpan {
                    kind,
                    start: roi.int(o, "start")?,
                    end: roi.int(o, "end")?,
                });
            }
            let mut notes = Vec::new();
            let rn = rsi.at("notes");
            for (ni, n) in rsi.list(s, "notes")?.iter().enumerate() {
                let rni = rn.index(ni);
                let note = note_from_json(n, &rni)?;
                claim(note.id, &rni.at("id"))?;
                notes.push(note);
            }
            let mut staff = Staff {
                id: claim(rsi.int_in(s, "id")?, &rsi.at("id"))?,
                clefs,
                ottavas,
                notes,
            };
            staff.sort_notes();
            staves.push(staff);
        }
        tracks.push(Track {
            id: claim(rti.int_in(t, "id")?, &rti.at("id"))?,
            name: rti.str(t, "name")?.to_string(),
            instrument: rti.str(t, "instrument")?.to_string(),
            midi_channel: rti.opt_int_in(t, "channel", 0)?,
            transposition: rti.opt_int_in(t, "transposition", 0)?,
            staves,
        });
    }

    let max_id = ids.iter().copied().max().unwrap_or(0);
    let next_id: Id = r.int_in(v, "nextId")?;
    Ok(Project {
        title: r.str(v, "title")?.to_string(),
        tracks,
        tempo_map,
        meter_map,
        key_map,
        markers,
        // Never hand out an id that is already in the file, even if nextId was edited by hand.
        next_id: next_id.max(max_id + 1),
    })
}

#[cfg(test)]
mod tests;
