//! Performance renderer: turns the score into timed MIDI events for the audio engine.
//!
//! - Ticks become seconds through the tempo map.
//! - Tied notes sound as one note (no retrigger).
//! - Staccato plays 50% of the length; tenuto and plain notes play their full length.
//! - With `played` timing on, recorded or imported offsets replace the notated timing.
//! - Metronome clicks fall on every beat, accented on the downbeat.
//!
//! A pure function of the project: same score, same events.

use score_model::resolve::resolve_all;
use score_model::{Articulation, Id, Project, TempoPoint, Tick, TICKS_PER_QUARTER};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EventKind {
    NoteOn { pitch: u8, velocity: u8 },
    NoteOff { pitch: u8 },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PerfEvent {
    pub seconds: f64,
    pub channel: u8,
    pub kind: EventKind,
    /// The note this event belongs to, for the playhead's onset glow.
    pub note: Id,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Click {
    pub seconds: f64,
    pub downbeat: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Performance {
    /// Sorted by time; at equal times note-offs come before note-ons.
    pub events: Vec<PerfEvent>,
    pub clicks: Vec<Click>,
    pub length_seconds: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Options {
    /// Use recorded or imported timing where a note has it.
    pub played_timing: bool,
}

/// Converts ticks to seconds with a tempo map of constant-tempo segments.
#[derive(Debug, Clone)]
pub struct TempoMap {
    /// (tick, seconds at that tick, bpm from that tick on), ascending.
    segments: Vec<(Tick, f64, f64)>,
}

impl TempoMap {
    pub fn new(points: &[TempoPoint]) -> TempoMap {
        let mut points: Vec<TempoPoint> = points.iter().copied().filter(|p| p.bpm > 0.0 && p.tick >= 0).collect();
        points.sort_by_key(|p| p.tick);
        if points.first().map(|p| p.tick) != Some(0) {
            points.insert(0, TempoPoint { tick: 0, bpm: points.first().map(|p| p.bpm).unwrap_or(120.0) });
        }
        let mut segments = Vec::with_capacity(points.len());
        let mut seconds = 0.0;
        for (i, p) in points.iter().enumerate() {
            if i > 0 {
                let prev = points[i - 1];
                seconds += Self::span(p.tick - prev.tick, prev.bpm);
            }
            segments.push((p.tick, seconds, p.bpm));
        }
        TempoMap { segments }
    }

    fn span(ticks: Tick, bpm: f64) -> f64 {
        ticks as f64 / TICKS_PER_QUARTER as f64 * 60.0 / bpm
    }

    pub fn seconds(&self, tick: Tick) -> f64 {
        let i = self.segments.partition_point(|s| s.0 <= tick).max(1) - 1;
        let (t0, s0, bpm) = self.segments[i];
        s0 + Self::span(tick - t0, bpm)
    }

    /// The tick at a time, for the playhead.
    pub fn tick(&self, seconds: f64) -> f64 {
        let i = self.segments.partition_point(|s| s.1 <= seconds).max(1) - 1;
        let (t0, s0, bpm) = self.segments[i];
        t0 as f64 + (seconds - s0) * bpm / 60.0 * TICKS_PER_QUARTER as f64
    }
}

pub fn render(project: &Project, options: Options) -> Performance {
    let tempo = TempoMap::new(&project.tempo_map);
    let pitches = resolve_all(project);
    let mut events = Vec::new();
    let mut last_end = 0.0f64;

    for track in &project.tracks {
        let channel = track.midi_channel.min(15);
        for staff in &track.staves {
            // Notes absorbed into an earlier tied note.
            let mut absorbed = std::collections::HashSet::new();
            for (i, n) in staff.notes.iter().enumerate() {
                if absorbed.contains(&n.id) {
                    continue;
                }
                let Some(r) = pitches.get(&n.id) else { continue };
                if !r.in_midi_range() {
                    continue;
                }
                let pitch = r.midi as u8;
                // Follow ties forward to the end of the tied chain.
                let mut end_tick = n.start + n.len;
                let mut cur = n;
                while cur.tie_forward {
                    let next = staff.notes[i..].iter().find(|m| {
                        m.start == cur.start + cur.len
                            && pitches.get(&m.id).map(|x| x.midi) == Some(r.midi)
                            && m.id != cur.id
                    });
                    match next {
                        Some(m) => {
                            absorbed.insert(m.id);
                            end_tick = m.start + m.len;
                            cur = m;
                        }
                        None => break,
                    }
                }
                let (mut start, mut end) = (n.start, end_tick);
                if options.played_timing {
                    if let Some(p) = n.played {
                        start += p.start;
                        end += p.start + p.len;
                    }
                }
                let staccato = n.articulations.contains(&Articulation::Staccato);
                let on = tempo.seconds(start.max(0));
                let mut off = tempo.seconds(end.max(start + 1));
                if staccato {
                    off = on + (off - on) * 0.5;
                }
                events.push(PerfEvent {
                    seconds: on,
                    channel,
                    kind: EventKind::NoteOn { pitch, velocity: n.velocity },
                    note: n.id,
                });
                events.push(PerfEvent { seconds: off, channel, kind: EventKind::NoteOff { pitch }, note: n.id });
                last_end = last_end.max(off);
            }
        }
    }
    events.sort_by(|a, b| {
        a.seconds.total_cmp(&b.seconds).then_with(|| {
            let rank = |e: &PerfEvent| matches!(e.kind, EventKind::NoteOn { .. }) as u8;
            rank(a).cmp(&rank(b))
        })
    });

    // A click on every beat of every bar up to the end of the music (at least one bar).
    let end_tick = project.end_tick().max(1);
    let starts = project.measure_starts(end_tick);
    let mut clicks = Vec::new();
    for w in starts.windows(2) {
        let (bar, next) = (w[0], w[1]);
        if bar >= end_tick && !clicks.is_empty() {
            break;
        }
        let meter = project
            .meter_map
            .iter()
            .filter(|m| m.measure as usize <= clicks_bar_index(&starts, bar))
            .max_by_key(|m| m.measure)
            .map(|m| m.denominator)
            .unwrap_or(4);
        let beat = 4 * TICKS_PER_QUARTER / meter as Tick;
        let mut t = bar;
        while t < next {
            clicks.push(Click { seconds: tempo.seconds(t), downbeat: t == bar });
            t += beat;
        }
    }
    let length_seconds = last_end.max(clicks.last().map(|c| c.seconds).unwrap_or(0.0));
    Performance { events, clicks, length_seconds }
}

fn clicks_bar_index(starts: &[Tick], bar: Tick) -> usize {
    starts.iter().position(|s| *s == bar).unwrap_or(0)
}

#[cfg(test)]
mod tests;
