//! The whole program without a terminal: real stores, real turns, and frames
//! read as text.
use super::{App, Event, Exit, args, desk::Slot, run, term, watch};
use crate::{
    act::{Act, Over, Waiting},
    model::{Focus, Page},
};
use anyhow::{Context, Result, ensure};
use crossterm::event::{
    Event as Input, KeyCode, KeyEvent, KeyModifiers, MouseEvent, MouseEventKind,
};
use omarchycode::Store;
use std::{
    path::Path,
    sync::{
        atomic::AtomicBool,
        mpsc::{Receiver, sync_channel},
    },
    time::{Duration, Instant},
};

mod away;
mod drafts;
mod queue;
mod screen;
mod turns;

const NONE: KeyModifiers = KeyModifiers::NONE;
const CTRL: KeyModifiers = KeyModifiers::CONTROL;
const ALT: KeyModifiers = KeyModifiers::ALT;

/// Answers what it was asked, after `NAME` exists when that was the message.
const AGENT: &str = r#"
dir=$1
text=$(cat)
last=$(printf '%s\n' "$text" | sed -n '/./p' | tail -n 1)
printf '%s\n' "$last" >>"$dir/calls"
case "$last" in
  hold*) printf 'holding %s\n' "$last"
    n=0
    while [ ! -e "$dir/go" ] && [ $n -lt 600 ]; do n=$((n+1)); sleep 0.02; done ;;
  fail*) exit 3 ;;
esac
printf 'finished %s\n' "$last"
"#;

/// A folder with an agent that can be held.
pub fn folder() -> Result<tempfile::TempDir> {
    let dir = tempfile::tempdir()?;
    let script = dir.path().join("agent.sh");
    std::fs::write(&script, AGENT)?;
    let args = [script.to_string_lossy(), dir.path().to_string_lossy()];
    let one = |name: &str| serde_json::json!({"name": name, "command": "sh", "args": args});
    let all = serde_json::json!([one("East"), one("West")]);
    std::fs::write(dir.path().join("providers.json"), all.to_string())?;
    Ok(dir)
}

pub fn calls(dir: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(dir.join("calls")).unwrap_or_default();
    text.lines().map(str::to_owned).collect()
}

/// One window.
pub struct Rig {
    pub app: App,
    rx: Receiver<Event>,
    _watch: Option<notify::RecommendedWatcher>,
    bell: watch::Bell,
}

impl Rig {
    pub fn open(dir: &Path, words: &str) -> Result<Self> {
        let words: Vec<String> = words.split_whitespace().map(str::to_owned).collect();
        let store = Store::at(dir)?;
        let (tx, rx) = sync_channel(256);
        let mut app = App::new(&store, tx.clone())?;
        app.restore(&args::parse(&words)?)?;
        let (watcher, bell) = watch::watch(&store, tx)?;
        app.view.resize((120, 36));
        let mut rig = Self {
            app,
            rx,
            _watch: Some(watcher),
            bell,
        };
        rig.text();
        Ok(rig)
    }

    /// What the loop does once, without waiting long.
    pub fn turn(&mut self) {
        let first = self.rx.recv_timeout(Duration::from_millis(10)).ok();
        for event in first.into_iter().chain(self.rx.try_iter().take(256)) {
            if matches!(event, Event::Changed) {
                self.bell.heard();
            }
            if let Err(error) = self.app.hear(event) {
                self.app.view.say(error.to_string());
            }
        }
        self.app.tick();
        self.app.refresh_tails();
    }

    pub fn text(&mut self) -> String {
        self.app.refresh_tails();
        self.app.view.draw().text()
    }

    pub fn until(&mut self, what: &str, done: impl Fn(&App) -> bool) -> Result<()> {
        let start = Instant::now();
        while !done(&self.app) {
            let late = start.elapsed() > Duration::from_secs(10);
            ensure!(!late, "Never: {what}\n{}", self.text());
            self.turn();
        }
        Ok(())
    }

    /// Waits for words on the screen.
    pub fn sees(&mut self, words: &str) -> Result<()> {
        let start = Instant::now();
        while !self.text().contains(words) {
            let late = start.elapsed() > Duration::from_secs(10);
            ensure!(!late, "Never on the screen: {words}\n{}", self.text());
            self.turn();
        }
        Ok(())
    }

    pub fn press(&mut self, code: KeyCode, with: KeyModifiers) -> Result<()> {
        self.app.input(Input::Key(KeyEvent::new(code, with)))
    }

    pub fn letters(&mut self, words: &str) -> Result<()> {
        words
            .chars()
            .try_for_each(|c| self.press(KeyCode::Char(c), NONE))
    }

    /// Types a message and sends it.
    pub fn write(&mut self, words: &str) -> Result<()> {
        self.letters(words)?;
        self.press(KeyCode::Enter, NONE)
    }

    pub fn mouse(&mut self, kind: MouseEventKind, (column, row): (u16, u16)) -> Result<()> {
        self.app.input(Input::Mouse(MouseEvent {
            kind,
            column,
            row,
            modifiers: NONE,
        }))
    }

    pub fn slot(&self) -> Result<&Slot> {
        let slot = self.app.slots.get(self.app.view.screen.active);
        slot.context("No pane")
    }

    pub fn draft(&self) -> String {
        let screen = &self.app.view.screen;
        let pane = screen.panes.get(screen.active);
        pane.map_or_else(String::new, |p| p.write.text.clone())
    }

    pub fn waiting(&self) -> Vec<String> {
        self.slot()
            .map_or_else(|_| Vec::new(), |s| s.outbox.lines())
    }

    pub fn idle(&mut self) -> Result<()> {
        self.until("the agent ends", |app| {
            app.all().all(|(slot, _)| slot.live.is_none())
        })
    }

    /// Closes it as Ctrl+Q does.
    pub fn quit(mut self) -> Result<()> {
        self.press(KeyCode::Char('q'), CTRL)?;
        let start = Instant::now();
        while self.app.exit == Exit::Open || !self.app.leave()? {
            ensure!(start.elapsed() < Duration::from_secs(10), "It does not end");
            self.turn();
        }
        Ok(())
    }
}

pub fn messages(store: &Store, thread: i64) -> Result<Vec<(String, String)>> {
    let (page, _) = store.desktop_page(thread, None)?;
    Ok(page
        .into_iter()
        .map(|m| (m.role, m.body.trim().to_owned()))
        .collect())
}

/// Sends from somewhere else, as another process does.
pub fn elsewhere(dir: &Path, thread: i64, words: &str) -> Result<omarchycode::Result<()>> {
    let store = Store::at(dir)?;
    let provider = store.thread_by_id(thread)?.provider;
    let target = store.delivery_target(thread, &provider)?;
    let stop = AtomicBool::new(false);
    Ok(store.run_for(
        (thread, Some(&target)),
        (words, &[], &[]),
        &stop,
        (|_| {}, |_| {}),
    ))
}
