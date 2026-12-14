//! Dictation into the composer. Audio stays on this computer: `pw-record`
//! captures it and the voxtype model Omarchy installs transcribes it. Each
//! transcription is its own short process, so the model is in memory only
//! while it works and stays downloaded between uses. The transcript lands
//! in the draft for review; nothing is sent.

use crate::{
    Action, Studio,
    controls::{Icon, LABEL, TITLE, button, tool},
    worker::Event,
};
use rune::{El, Tx, text};
use std::{
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

/// T3 Code's recording limit.
pub const LIMIT: Duration = Duration::from_secs(300);
const PATH_ENTRIES: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    /// Start recording, or stop and transcribe.
    Toggle(u8),
    /// Stop without transcribing and delete the audio.
    Discard,
    /// Offer dictation on this device or not.
    Enable(bool),
}

#[derive(Clone, Debug)]
pub struct Tools {
    record: PathBuf,
    transcribe: PathBuf,
}

struct Recording {
    child: Child,
    folder: tempfile::TempDir,
    started: Instant,
    pane: u8,
}

#[derive(Default)]
enum Discovery {
    #[default]
    Unknown,
    Missing,
    Found(Tools),
}

/// Saved per device in the workspace file.
#[derive(Clone, Copy, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub off: bool,
}

#[derive(Default)]
pub struct State {
    recording: Option<Recording>,
    /// The pane waiting for a transcript.
    pub transcribing: Option<u8>,
    tools: Discovery,
    pub prefs: Prefs,
}

impl State {
    pub fn recording_in(&self, pane: u8) -> bool {
        self.recording.as_ref().is_some_and(|r| r.pane == pane)
    }

    pub fn recording(&self) -> bool {
        self.recording.is_some()
    }

    fn tools(&mut self) -> Option<Tools> {
        if matches!(self.tools, Discovery::Unknown) {
            self.tools = find_tools().map_or(Discovery::Missing, Discovery::Found);
        }
        match &self.tools {
            Discovery::Found(tools) => Some(tools.clone()),
            Discovery::Unknown | Discovery::Missing => None,
        }
    }

    /// Use these programs instead of looking on PATH.
    #[cfg(test)]
    pub fn use_tools(&mut self, record: PathBuf, transcribe: PathBuf) {
        self.tools = Discovery::Found(Tools { record, transcribe });
    }

    pub fn available(&self) -> bool {
        matches!(self.tools, Discovery::Found(_))
    }

    /// Look for the recorder and the model once, off the drawing path.
    pub fn discover(&mut self) {
        let _ = self.tools();
    }

    /// Stop recording and keep the audio folder for transcription.
    fn stop(&mut self) -> Option<(tempfile::TempDir, u8)> {
        let mut recording = self.recording.take()?;
        // pw-record finishes the WAV header on SIGINT.
        let interrupted = Command::new("kill")
            .args(["-INT", &recording.child.id().to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        if !interrupted {
            let _ = recording.child.kill();
        }
        for _ in 0..40 {
            if recording.child.try_wait().ok().flatten().is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        let _ = recording.child.kill();
        let _ = recording.child.wait();
        Some((recording.folder, recording.pane))
    }

    fn discard(&mut self) {
        if let Some(mut recording) = self.recording.take() {
            let _ = recording.child.kill();
            let _ = recording.child.wait();
        }
    }
}

impl Drop for State {
    fn drop(&mut self) {
        self.discard();
    }
}

fn on_path(name: &str) -> Option<PathBuf> {
    let paths = std::env::var_os("PATH")?;
    std::env::split_paths(&paths)
        .take(PATH_ENTRIES)
        .map(|dir| dir.join(name))
        .find(|path| path.is_file())
}

fn find_tools() -> Option<Tools> {
    Some(Tools {
        record: on_path("pw-record")?,
        transcribe: on_path("voxtype")?,
    })
}

/// The transcript follows voxtype's progress lines and one blank line.
#[must_use]
pub fn transcript(stdout: &str) -> String {
    let lines: Vec<&str> = stdout.lines().take(4096).collect();
    let start = lines
        .iter()
        .rposition(|line| line.trim().is_empty())
        .map_or(0, |i| i.saturating_add(1));
    lines
        .get(start..)
        .unwrap_or_default()
        .iter()
        .map(|line| line.trim())
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn transcribe(tools: &Tools, audio: &Path) -> Result<String, String> {
    let out = Command::new(&tools.transcribe)
        .arg("-q")
        .arg("transcribe")
        .arg(audio)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|e| format!("Could not start voxtype: {e}"))?;
    if !out.status.success() {
        return Err("Voxtype could not transcribe the recording.".into());
    }
    let text = transcript(&String::from_utf8_lossy(&out.stdout));
    if text.is_empty() {
        Err("No speech was heard.".into())
    } else {
        Ok(text)
    }
}

impl Studio {
    pub fn dictation_offered(&self) -> bool {
        !self.speech.dictation.prefs.off && self.speech.dictation.available()
    }

    pub fn dictate(&mut self, input: Input, tx: &mut Tx) {
        match input {
            Input::Enable(on) => {
                self.speech.dictation.prefs.off = !on;
                if !on {
                    self.speech.dictation.discard();
                }
                if let Err(error) = self.save_workspace() {
                    self.note = Some(error.to_string());
                }
            }
            Input::Discard => self.speech.dictation.discard(),
            Input::Toggle(pane) => {
                if self.speech.dictation.recording() {
                    self.finish_dictation();
                } else if self.speech.dictation.transcribing.is_none() && self.dictation_offered() {
                    self.start_dictation(pane);
                }
            }
        }
        tx.settle();
    }

    fn start_dictation(&mut self, pane: u8) {
        let Some(tools) = self.speech.dictation.tools() else {
            return;
        };
        let started = tempfile::Builder::new()
            .prefix("p3-dictation-")
            .tempdir()
            .map_err(|e| e.to_string())
            .and_then(|folder| {
                let child = Command::new(&tools.record)
                    .args(["--rate", "16000", "--channels", "1", "--format", "s16"])
                    .arg(folder.path().join("audio.wav"))
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .map_err(|e| e.to_string())?;
                Ok((child, folder))
            });
        match started {
            Ok((child, folder)) => {
                self.speech.dictation.recording = Some(Recording {
                    child,
                    folder,
                    started: Instant::now(),
                    pane,
                });
            }
            Err(error) => self.note = Some(format!("Could not record: {error}")),
        }
    }

    fn finish_dictation(&mut self) {
        let (Some(tools), Some((folder, pane))) =
            (self.speech.dictation.tools(), self.speech.dictation.stop())
        else {
            return;
        };
        let Some(worker) = &self.worker else {
            return;
        };
        let task = worker.task(move |_| {
            // The folder, and the audio in it, is deleted when this returns.
            let text = transcribe(&tools, &folder.path().join("audio.wav"));
            Event::Dictated(pane, text)
        });
        match task {
            Ok(()) => self.speech.dictation.transcribing = Some(pane),
            Err(error) => self.note = Some(error.to_string()),
        }
    }

    /// Stop a recording that reached the limit, as T3 Code does.
    pub fn check_dictation(&mut self) -> bool {
        let over = self
            .speech
            .dictation
            .recording
            .as_ref()
            .is_some_and(|r| r.started.elapsed() >= LIMIT);
        if over {
            self.finish_dictation();
        }
        over
    }

    pub fn accept_dictation(&mut self, pane: u8, text: Result<String, String>) {
        self.speech.dictation.transcribing = None;
        match text {
            Ok(text) => {
                if let Some(target) = self.pane_mut(pane) {
                    let before = target.draft.text[..target.draft.range().0]
                        .chars()
                        .next_back();
                    let spaced = if before.is_some_and(|c| !c.is_whitespace()) {
                        format!(" {text}")
                    } else {
                        text
                    };
                    target.draft.insert(&spaced);
                }
            }
            Err(error) => self.note = Some(error),
        }
    }

    /// Settings, Voice: dictation on this device, and where audio goes.
    pub fn dictation_settings(&self, body: El) -> El {
        let c = self.data.colors;
        let about = if self.speech.dictation.available() {
            "Speak into the composer with the microphone button or Ctrl Shift D. Audio stays on this computer: voxtype's local model transcribes it, and loads only while it works. The words land in your draft unsent."
        } else {
            "Install Omarchy's voxtype dictation (pw-record and a voxtype model) to dictate into the composer."
        };
        let on = !self.speech.dictation.prefs.off;
        body.child(text("Dictation").font(TITLE).color(c.text))
            .child(text(about).font(LABEL).color(c.muted).wrap())
            .child(
                button(
                    "dictation-enabled",
                    format!(
                        "Dictation on this device, {}",
                        if on { "on" } else { "off" }
                    ),
                    c,
                    Action::Dictate(Input::Enable(!on)),
                )
                .w_full()
                .h(48.)
                .px(14.)
                .fill(c.rail)
                .disabled(!self.speech.dictation.available())
                .child(
                    text("Dictation on this device")
                        .font(LABEL)
                        .color(c.text)
                        .grow(1.),
                )
                .child(crate::settings::switch(
                    c,
                    on && self.speech.dictation.available(),
                )),
            )
    }

    pub fn dictation_button(&self, pane: u8) -> Option<El> {
        if !self.dictation_offered() {
            return None;
        }
        let c = self.data.colors;
        let key = format!("pane-{pane}/dictate");
        let action = Action::Dictate(Input::Toggle(pane));
        Some(if self.speech.dictation.recording_in(pane) {
            tool(key, "Stop dictation", Icon::Stop, c, action).fill(c.accent.alpha(0.18))
        } else if self.speech.dictation.transcribing == Some(pane) {
            tool(key, "Transcribing", Icon::Mic, c, action).disabled(true)
        } else {
            tool(key, "Dictate  Ctrl Shift D", Icon::Mic, c, action)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::transcript;

    #[test]
    fn keeps_only_the_words_after_voxtype_progress() {
        let out = "Loading audio file: \"a.wav\"\nAudio format: 16000 Hz\nProcessing 1 samples...\n\nPlease add a test.\n";
        assert_eq!(transcript(out), "Please add a test.");
        assert_eq!(transcript("Processing...\n\n"), "");
        assert_eq!(transcript("one line"), "one line");
    }
}
