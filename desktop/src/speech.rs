mod engine;
mod script;
#[cfg(test)]
mod tests;
mod view;
pub(crate) mod voice;

use crate::{
    Studio, Target,
    find::{Hit, Row},
    worker::Event,
};
use anyhow::{Context, Result, ensure};
use engine::{Engine, Report, Request, Ticket};
use rune::Tx;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use voice::Voice;

pub use engine::check_voice;

#[derive(Default, Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Rate {
    Slower,
    #[default]
    Normal,
    Faster,
    Fastest,
}

impl Rate {
    const ALL: [Self; 4] = [Self::Slower, Self::Normal, Self::Faster, Self::Fastest];
    fn percent(self) -> u16 {
        match self {
            Self::Slower => 75,
            Self::Normal => 100,
            Self::Faster => 125,
            Self::Fastest => 150,
        }
    }
    fn words(self) -> String {
        (self.percent().saturating_mul(180) / 100).to_string()
    }
    fn length(self) -> String {
        (100. / f32::from(self.percent())).to_string()
    }
    fn label(self) -> String {
        format!("{}×", f32::from(self.percent()) / 100.)
    }
    fn next(self) -> Self {
        match self {
            Self::Slower => Self::Normal,
            Self::Normal => Self::Faster,
            Self::Faster => Self::Fastest,
            Self::Fastest => Self::Slower,
        }
    }
}

#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    voice: Option<String>,
    rate: Rate,
    include_code: bool,
    pause_away: bool,
}

#[derive(Clone, Copy)]
pub enum Input {
    Voice(Option<usize>),
    Reload,
    ToggleCode,
    Background,
    Sample,
    Reply(u8, i64, i64),
    Speed(Rate),
    Move(bool),
    Jump,
    Pause,
    Stop,
}

#[derive(Clone, Copy)]
struct Origin {
    thread: i64,
    message: i64,
    version: i64,
}

#[derive(Default, Clone, Copy)]
struct Position {
    at: usize,
    paused: bool,
    away: bool,
}

struct Playback {
    origin: Option<Origin>,
    parts: Arc<[script::Part]>,
    at: usize,
    loading: bool,
    paused: bool,
    away: bool,
    mark: Option<Hit>,
    ticket: Ticket,
}

#[derive(Default)]
pub struct State {
    pub prefs: Preferences,
    voices: Vec<Voice>,
    discovery: bool,
    pub wake: Option<rune::Waker>,
    current: Option<Playback>,
    engine: Option<Engine>,
    error: Option<String>,
    /// Speaking to the app, the other half of voice.
    pub dictation: crate::dictation::State,
}

impl State {
    pub fn needs_list(&self) -> bool {
        !self.discovery && self.voices.is_empty() && self.error.is_none()
    }

    pub fn enabled(&self) -> bool {
        self.prefs.voice.is_some()
    }

    fn voice(&self) -> Option<&Voice> {
        let id = self.prefs.voice.as_ref()?;
        self.voices.iter().find(|v| &v.id == id)
    }
    pub fn mark(&self, message: &omarchycode::Message) -> Option<&Hit> {
        let playing = self.current.as_ref()?;
        let origin = playing.origin?;
        if origin.message == message.id && origin.version == message.version && !playing.loading {
            playing.mark.as_ref()
        } else {
            None
        }
    }

    fn start(
        &mut self,
        parts: Arc<[script::Part]>,
        origin: Option<Origin>,
        position: Position,
    ) -> Result<()> {
        let Position { at, paused, away } = position;
        let voice = self
            .voice()
            .context("Select an installed voice in Settings")?
            .clone();
        let wake = self.wake.clone().context("Speech worker unavailable")?;
        if self.engine.is_none() {
            self.engine = Some(Engine::new()?);
        }
        let engine = self.engine.as_ref().context("Speech worker unavailable")?;
        let request = Request {
            voice,
            rate: self.prefs.rate,
            parts: parts.clone(),
            first: at,
        };
        self.current = None;
        let ticket = engine.start(request, paused, wake)?;
        self.current = Some(Playback {
            origin,
            parts,
            at,
            loading: true,
            paused,
            away,
            mark: None,
            ticket,
        });
        self.error = None;
        Ok(())
    }

    pub fn voices(&mut self, result: Result<Vec<Voice>, String>) {
        self.discovery = false;
        match result {
            Ok(voices) => {
                self.voices = voices;
                self.error = None;
            }
            Err(e) => self.error = Some(e),
        }
    }

    fn restart(&mut self, direction: Option<bool>) -> Result<()> {
        let Some(play) = &self.current else {
            return Ok(());
        };
        let at = match direction {
            Some(true) => play.at.saturating_add(1),
            Some(false) => play.at.saturating_sub(1),
            None => play.at,
        };
        if at >= play.parts.len() {
            self.current = None;
            return Ok(());
        }
        self.start(
            play.parts.clone(),
            play.origin,
            Position {
                at,
                paused: play.paused,
                away: play.away,
            },
        )
    }

    fn pause(&mut self) {
        if let Some(play) = &mut self.current {
            play.paused = !play.paused;
            play.ticket.pause(play.paused);
        }
    }

    fn progress(&mut self, active: Option<i64>) -> Result<bool> {
        let Some(play) = &mut self.current else {
            return Ok(false);
        };
        let mut changed = false;
        let away = play.origin.is_some_and(|o| Some(o.thread) != active);
        if self.prefs.pause_away && !play.paused && away && !play.away {
            play.paused = true;
            play.ticket.pause(true);
            changed = true;
        }
        play.away = away;
        for _ in 0..1025 {
            match play.ticket.events.try_recv() {
                Ok(Report::Loading(index)) => {
                    play.at = index;
                    play.loading = true;
                }
                Ok(Report::Playing(index)) => {
                    play.at = index;
                    play.loading = false;
                    let part = play.parts.get(index).context("Missing audio passage")?;
                    play.mark = play.origin.map(|o| Hit {
                        row: Row::Saved(o.message),
                        before: None,
                        version: o.version,
                        ranges: vec![part.span.clone()],
                    });
                }
                Ok(Report::Done(result)) => {
                    self.current = None;
                    result?;
                    return Ok(true);
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => return Ok(changed),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    anyhow::bail!("Speech stopped unexpectedly")
                }
            }
            changed = true;
        }
        Ok(changed)
    }
}

impl Studio {
    pub fn check_reading_source(&mut self) {
        if let Some(origin) = self.speech.current.as_ref().and_then(|p| p.origin)
            && let Some(reply) = self.message_by_id(origin.message)
            && reply.version != origin.version
        {
            self.speech.current = None;
            self.note = Some("Reading stopped because the reply changed.".into());
        }
    }

    pub fn discover_voices(&mut self) {
        let Some(w) = self.worker.as_ref() else {
            return;
        };
        if !self.speech.discovery {
            match w.task(|_| Event::Voices(voice::discover().map_err(|e| e.to_string()))) {
                Ok(()) => self.speech.discovery = true,
                Err(e) => self.speech.error = Some(e.to_string()),
            }
        }
    }

    fn speech_error(&mut self, error: &anyhow::Error) {
        self.speech.current = None;
        self.speech.error = Some(error.to_string());
        self.note = Some(error.to_string());
    }
    pub fn poll_speech(&mut self) -> bool {
        match self.speech.progress(self.active.target.thread) {
            Ok(changed) => changed,
            Err(e) => {
                self.speech_error(&e);
                true
            }
        }
    }

    pub fn voice_input(&mut self, input: Input, tx: &mut Tx) {
        if let Err(e) = self.speech_action(input, tx) {
            self.speech_error(&e);
        }
    }

    fn speech_action(&mut self, input: Input, tx: &mut Tx) -> Result<()> {
        let state = &mut self.speech;
        match input {
            Input::Voice(index) => {
                state.current = None;
                state.error = None;
                tx.settle();
                state.prefs.voice = index
                    .map(|n| {
                        state
                            .voices
                            .get(n)
                            .map(|v| v.id.clone())
                            .context("Voice unavailable")
                    })
                    .transpose()?;
            }
            Input::ToggleCode => {
                state.current = None;
                state.prefs.include_code = !state.prefs.include_code;
            }
            Input::Background => state.prefs.pause_away = !state.prefs.pause_away,
            Input::Speed(value) => {
                if value == state.prefs.rate {
                    return Ok(());
                }
                state.prefs.rate = value;
                state.restart(None)?;
            }
            Input::Move(forward) => return state.restart(Some(forward)),
            Input::Pause => {
                state.pause();
                return Ok(());
            }
            Input::Stop => {
                state.current = None;
                return Ok(());
            }
            Input::Reload => {
                self.discover_voices();
                return Ok(());
            }
            Input::Sample => {
                let parts = script::script(
                    "Welcome to P3 Code. I can read your replies while you work.",
                    0,
                    true,
                )?;
                return state.start(parts.into(), None, Position::default());
            }
            Input::Reply(n, id, version) => return self.toggle_speech(n, id, version),
            Input::Jump => {
                self.return_to_audio(tx);
                return Ok(());
            }
        }
        self.save_workspace()
    }

    fn toggle_speech(&mut self, n: u8, id: i64, version: i64) -> Result<()> {
        let state = &mut self.speech;
        if let Some(play) = &state.current
            && play
                .origin
                .is_some_and(|o| o.message == id && o.version == version)
        {
            if play.paused {
                state.pause();
            } else {
                state.current = None;
            }
            Ok(())
        } else {
            self.read_reply(n, id, version, 0)
        }
    }

    pub fn read_reply(&mut self, n: u8, message: i64, version: i64, from: usize) -> Result<()> {
        let thread = self
            .pane(n)
            .and_then(|pane| pane.target.thread)
            .context("Reply unavailable")?;
        let m = self
            .data
            .histories
            .get(&thread)
            .and_then(|h| h.messages.iter().find(|m| m.id == message))
            .context("Reply unavailable")?;
        ensure!(
            m.role == "assistant" && m.version == version,
            "The reply changed. Select it again."
        );
        let parts = script::script(&m.body, from, !self.speech.prefs.include_code)?;
        self.activate(n);
        self.citing.clear_jump();
        let origin = Origin {
            thread,
            message,
            version,
        };
        self.speech
            .start(parts.into(), Some(origin), Position::default())
    }

    fn return_to_audio(&mut self, tx: &mut Tx) {
        let Some(o) = self.speech.current.as_ref().and_then(|p| p.origin) else {
            return;
        };
        let Some(t) = self.thread(o.thread) else {
            self.note = Some("Source thread unavailable.".into());
            return;
        };
        self.select(
            Target {
                project: t.project,
                thread: Some(o.thread),
                parent: None,
            },
            tx,
        );
        if self.active.target.thread != Some(o.thread) {
            return;
        }
        self.find.cancel();
        self.citing.clear_jump();
        let row = format!("message-{}", o.message);
        let loaded = self
            .data
            .histories
            .get(&o.thread)
            .is_some_and(|h| h.messages.iter().any(|m| m.id == o.message));
        if loaded {
            if let Some(read) = self.reading.get(&o.thread) {
                tx.scroll_center_highlight_in_instant(read.key(o.thread), row, "current-match");
            }
        } else {
            self.read_page(o.thread, o.message.checked_add(1));
            self.reading
                .entry(o.thread)
                .or_default()
                .match_row
                .set(Some(row));
        }
    }
}

impl State {
    pub fn sample_voices(&mut self) {
        let examples = if cfg!(target_os = "macos") {
            [
                ("System voice", "macOS"),
                ("Alex", "en-US"),
                ("Samantha", "en-US"),
            ]
        } else {
            [
                ("Alan", "Piper · en-GB · P3 Code"),
                ("Lessac", "Piper · en-US · P3 Code"),
                ("System voice", "eSpeak"),
            ]
        };
        self.voices = examples
            .into_iter()
            .map(|(label, detail)| Voice {
                id: label.into(),
                label: label.into(),
                detail: detail.into(),
                source: voice::Source::Apple(None),
            })
            .collect();
        self.prefs.voice = self.voices.first().map(|v| v.id.clone());
    }

    pub fn sample_playback(&mut self, thread: i64, reply: &omarchycode::Message) -> Result<()> {
        let parts = script::script(&reply.body, 0, true)?;
        let part = parts.get(1).context("Missing sample passage")?;
        let origin = Origin {
            thread,
            message: reply.id,
            version: reply.version,
        };
        self.current = Some(Playback {
            origin: Some(origin),
            mark: Some(Hit {
                row: Row::Saved(reply.id),
                before: None,
                version: reply.version,
                ranges: vec![part.span.clone()],
            }),
            parts: parts.into(),
            at: 1,
            paused: false,
            away: false,
            loading: false,
            ticket: Ticket::sample(),
        });
        Ok(())
    }
}
