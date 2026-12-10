//! Playback: renders the open score into notes and clicks, hands them to the audio engine,
//! and reports the playhead as a tick.

use crate::engine::{blocking, unexpected, EngineHandle};
use crate::score::ScoreHandle;
use ipc::{ClickEvent, Command, Event, NoteEvent};
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct Playhead {
    pub tick: f64,
    pub playing: bool,
}

/// Loads the score into the engine and starts playing from `from_tick`.
/// A loop is used when `loop_end` is after `loop_start`.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn play_start(
    engine: tauri::State<'_, EngineHandle>,
    score: tauri::State<'_, ScoreHandle>,
    from_tick: i64,
    loop_start: i64,
    loop_end: i64,
    metronome: bool,
    played_timing: bool,
) -> Result<(), String> {
    let plan = {
        let s = score.session.lock().unwrap_or_else(|p| p.into_inner());
        let loop_ticks = (loop_end > loop_start).then_some((loop_start, loop_end));
        s.playback_plan(from_tick, loop_ticks, played_timing)
    };
    let notes = plan.notes.iter().map(|&(seconds, pitch, velocity)| NoteEvent { seconds, pitch, velocity }).collect();
    let clicks = plan.clicks.iter().map(|&(seconds, downbeat)| ClickEvent { seconds, downbeat }).collect();
    let (loop_start, loop_end) = plan.loop_seconds.unwrap_or((0.0, 0.0));
    let from_seconds = plan.from_seconds;
    let h = engine.inner().clone();
    blocking(move || {
        h.with(|e| {
            match e.request(&Command::LoadPerformance { notes, clicks }) {
                Ok(Event::Loaded { .. }) => {}
                Ok(other) => return Err(unexpected(other)),
                Err(err) => return Err(err.to_string()),
            }
            match e.request(&Command::Play { from_seconds, loop_start, loop_end, metronome }) {
                Ok(Event::Playing { .. }) => Ok(()),
                Ok(other) => Err(unexpected(other)),
                Err(err) => Err(err.to_string()),
            }
        })
    })
    .await?
}

#[tauri::command]
pub async fn play_stop(engine: tauri::State<'_, EngineHandle>) -> Result<(), String> {
    let h = engine.inner().clone();
    blocking(move || h.with(|e| e.request(&Command::Stop).map(|_| ()).map_err(|err| err.to_string()))).await?
}

/// Where the playhead is, as a tick in the score.
#[tauri::command]
pub async fn play_position(
    engine: tauri::State<'_, EngineHandle>,
    score: tauri::State<'_, ScoreHandle>,
) -> Result<Playhead, String> {
    let h = engine.inner().clone();
    let (seconds, playing) = blocking(move || {
        h.with(|e| match e.request(&Command::GetPosition) {
            Ok(Event::Position { seconds, playing }) => Ok((seconds, playing)),
            Ok(other) => Err(unexpected(other)),
            Err(err) => Err(err.to_string()),
        })
    })
    .await??;
    let tick = score.session.lock().unwrap_or_else(|p| p.into_inner()).tick_at_seconds(seconds);
    Ok(Playhead { tick, playing })
}
