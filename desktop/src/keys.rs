//! Keyboard shortcuts and the bindings a person changed, kept in
//! `keybindings.json` beside the workspace. `null` leaves a command unassigned.
mod palette;
mod view;
use crate::{Action, PaneAction, Panel, Studio, dictation, drafts, find, references};
use rune::{Key, KeyEvent, TextEdit, Tx};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

const FILE: &str = "keybindings.json";
const LIMIT: u64 = 64 * 1024;

pub struct Command {
    pub id: &'static str,
    pub title: &'static str,
    group: &'static str,
    keys: &'static [&'static str],
}

const fn command(
    group: &'static str,
    id: &'static str,
    title: &'static str,
    keys: &'static [&'static str],
) -> Command {
    Command {
        id,
        title,
        group,
        keys,
    }
}

pub const COMMANDS: [Command; 46] = [
    command("General", "settings", "Settings", &["mod+,"]),
    command(
        "General",
        "help",
        "Keyboard shortcuts",
        &["mod+k", "f1", "mod+?"],
    ),
    command("General", "sidebar", "Toggle sidebar", &["mod+b"]),
    command("General", "refresh", "Reload workspace", &["mod+r"]),
    command("General", "close", "Close pane or window", &["mod+w"]),
    command("General", "quit", "Quit", &["mod+q"]),
    command("Threads", "new", "New thread", &["mod+n", "mod+shift+o"]),
    command(
        "Threads",
        "scratch",
        "New thread without a project",
        &["mod+alt+n", "mod+shift+n"],
    ),
    command("Threads", "find", "Find in thread", &["mod+f"]),
    command("Threads", "search", "Search workspace", &["mod+shift+f"]),
    command(
        "Threads",
        "reference",
        "Copy thread reference",
        &["mod+shift+c"],
    ),
    command("Threads", "rename", "Rename thread", &["f2"]),
    command("Threads", "settle", "Settle thread", &["mod+shift+s"]),
    command("Threads", "next", "Next thread", &["mod+tab", "mod+}"]),
    command(
        "Threads",
        "previous",
        "Previous thread",
        &["mod+shift+tab", "mod+{"],
    ),
    command(
        "Composer",
        "model",
        "Choose model",
        &["mod+shift+m", "mod+l"],
    ),
    command("Composer", "access", "Permissions", &["mod+shift+a"]),
    command("Composer", "prompts", "Prompt catalog", &["mod+shift+k"]),
    command("Composer", "actions", "Actions", &["mod+y"]),
    command("Composer", "stash", "Stash draft", &["mod+s"]),
    command("Composer", "path", "Insert file path", &["mod+p"]),
    command("Composer", "dictate", "Dictate", &["mod+shift+d"]),
    command("Composer", "refine", "Refine prompt", &["mod+shift+r"]),
    command("Composer", "expand", "Expand prompt", &["mod+shift+e"]),
    command("Composer", "typed", "Prompt history", &["mod+shift+h"]),
    command("Panes", "split", "Split pane", &["mod+t"]),
    command("Panes", "popout", "Open in terminal", &["mod+shift+t"]),
    command("Panes", "zoom", "Zoom pane", &["mod+m"]),
    command("Panes", "pane-1", "Focus pane 1", &["mod+1"]),
    command("Panes", "pane-2", "Focus pane 2", &["mod+2"]),
    command("Panes", "pane-3", "Focus pane 3", &["mod+3"]),
    command("Panes", "pane-4", "Focus pane 4", &["mod+4"]),
    command("Project", "project", "New project", &["mod+o"]),
    command("Project", "shell", "Open a shell here", &[]),
    command("Project", "changes", "Changes and worktrees", &["mod+g"]),
    command("Project", "github", "Pull requests", &["mod+j"]),
    command("Project", "tasks", "Tasks", &[]),
    command("Project", "usage", "Usage", &["mod+u"]),
    command("Project", "inbox", "Crash reports", &[]),
    command("Project", "details", "Side panel", &[]),
    command("Project", "activity", "Activity", &[]),
    command("Project", "agent-chat", "Agents' chat", &[]),
    command("Project", "storage", "Storage", &[]),
    command("Project", "phone", "Connect a phone", &[]),
    command("Project", "market", "Marketplace", &[]),
    command("Project", "extensions", "Extensions", &[]),
];

/// Keys a pane or an open panel takes first. They cannot be changed.
pub const FIXED: [(&str, &str, &str); 8] = [
    ("Move column divider left", "mod+[", "mod+["),
    ("Move column divider right", "mod+]", "mod+]"),
    ("Move row divider up", "mod+-", "mod+-"),
    ("Move row divider down", "mod+=", "mod+="),
    ("Equalize panes", "mod+0", "mod+0"),
    ("Save edit", "mod+enter", "mod+enter"),
    ("Pick a model by position", "", "mod+1 to 9 in picker"),
    ("Switch provider", "", "mod+shift+↑ or ↓ in picker"),
];

/// The chord an event types, written as T3 Code's keybindings file writes it.
pub fn chord(event: &KeyEvent) -> Option<String> {
    let mods = event.mods;
    let (command, mut shift, name) = match &event.key {
        Key::Command(raw) => {
            let shift = raw.is_uppercase() || (mods.shift && !raw.is_ascii_punctuation());
            (true, shift, raw.to_lowercase().to_string())
        }
        Key::Function(n) => (mods.cmd || mods.ctrl, mods.shift, format!("f{n}")),
        Key::Text(text) if mods.alt => (mods.cmd, mods.shift, text.to_lowercase()),
        Key::Enter if mods.cmd => (true, mods.shift, "enter".into()),
        Key::Tab if mods.cmd || mods.ctrl => (true, mods.shift, "tab".into()),
        _ => return None,
    };
    if name.trim().is_empty() || name.chars().count() > 8 {
        return None;
    }
    if name.chars().all(|ch| ch.is_ascii_punctuation()) {
        shift = false;
    }
    let mut parts = String::new();
    for (on, label) in [(command, "mod+"), (mods.alt, "alt+"), (shift, "shift+")] {
        if on {
            parts.push_str(label);
        }
    }
    parts.push_str(&name);
    Some(parts)
}

/// A saved chord with its modifiers in one order, or `None` if it is not one.
fn canonical(raw: &str) -> Option<String> {
    let raw = raw.trim().to_lowercase();
    if raw.is_empty() || raw.len() > 32 || raw.chars().any(char::is_whitespace) {
        return None;
    }
    let mut rest = raw.as_str();
    let (mut command, mut alt, mut shift) = (false, false, false);
    for _ in 0..3 {
        let Some((part, tail)) = rest.split_once('+').filter(|(_, tail)| !tail.is_empty()) else {
            break;
        };
        match part {
            "mod" | "ctrl" | "cmd" => command = true,
            "alt" | "option" => alt = true,
            "shift" => shift = true,
            _ => return None,
        }
        rest = tail;
    }
    let function = rest
        .strip_prefix('f')
        .and_then(|n| n.parse::<u8>().ok())
        .is_some_and(|n| (1..=24).contains(&n));
    let plain = rest.chars().count() == 1 || matches!(rest, "enter" | "tab");
    if !(function || plain && (command || alt)) {
        return None;
    }
    let mut out = String::new();
    for (on, label) in [(command, "mod+"), (alt, "alt+"), (shift, "shift+")] {
        if on {
            out.push_str(label);
        }
    }
    out.push_str(rest);
    Some(out)
}

/// The parts of a chord as they read on the keys.
pub fn parts(chord: &str) -> Vec<String> {
    let mut rest = chord;
    let mut out = Vec::new();
    for _ in 0..3 {
        let Some((part, tail)) = rest.split_once('+').filter(|(_, tail)| !tail.is_empty()) else {
            break;
        };
        out.push(
            match part {
                "mod" if cfg!(target_os = "macos") => "⌘",
                "mod" => "Ctrl",
                "alt" if cfg!(target_os = "macos") => "⌥",
                "alt" => "Alt",
                "shift" if cfg!(target_os = "macos") => "⇧",
                "shift" => "Shift",
                other => other,
            }
            .to_owned(),
        );
        rest = tail;
    }
    let mut name: String = rest.to_owned();
    if name == "enter" {
        name = "Enter".into();
    } else if name == "tab" {
        name = "Tab".into();
    } else if name.len() <= 3 {
        name = name.to_uppercase();
    }
    out.push(name);
    out
}

#[derive(Default)]
pub struct Bindings {
    changed: BTreeMap<String, Option<String>>,
    path: Option<PathBuf>,
    /// The command waiting for a shortcut to be pressed.
    pub recording: Option<&'static str>,
    pub query: TextEdit,
    /// What is typed in the list behind Ctrl+K, and the line the arrows are on.
    find: TextEdit,
    at: Option<usize>,
    problem: Option<String>,
}

#[derive(Clone, Copy)]
pub enum Input {
    Record(Option<&'static str>),
    Clear(&'static str),
    Reset(&'static str),
    ResetAll,
    OpenFile,
    /// Run a command from the list of shortcuts.
    Run(&'static str),
    /// Go to where shortcuts are changed.
    Page,
}

impl Bindings {
    pub fn load(&mut self, folder: &Path) -> anyhow::Result<()> {
        use std::io::Read;
        let path = folder.join(FILE);
        self.path = Some(path.clone());
        self.changed.clear();
        let file = match std::fs::File::open(&path) {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e.into()),
        };
        let mut raw = String::new();
        file.take(LIMIT).read_to_string(&mut raw)?;
        let saved: BTreeMap<String, Option<String>> = serde_json::from_str(&raw)?;
        for (id, keys) in saved.into_iter().take(256) {
            match keys {
                None => self.changed.insert(id, None),
                Some(raw) => {
                    let Some(keys) = canonical(&raw) else {
                        anyhow::bail!("{raw} is not a shortcut.");
                    };
                    self.changed.insert(id, Some(keys))
                }
            };
        }
        Ok(())
    }

    fn save(&self) -> anyhow::Result<()> {
        if let Some(path) = &self.path {
            crate::settings::replace(path, &serde_json::to_vec_pretty(&self.changed)?)?;
        }
        Ok(())
    }

    fn of<'a>(&'a self, command: &'a Command) -> Vec<&'a str> {
        match self.changed.get(command.id) {
            Some(Some(keys)) => vec![keys],
            Some(None) => Vec::new(),
            None => command.keys.to_vec(),
        }
    }

    pub fn command_for(&self, chord: &str) -> Option<&'static str> {
        let changed = |c: &&Command| self.changed.contains_key(c.id);
        // A binding the person chose wins over a default that shares its keys.
        COMMANDS
            .iter()
            .filter(changed)
            .chain(COMMANDS.iter().filter(|c| !changed(c)))
            .find(|c| self.of(c).contains(&chord))
            .map(|c| c.id)
    }

    /// What else answers to a command's keys.
    fn conflicts(&self, command: &Command) -> Vec<&'static str> {
        let own = self.of(command);
        COMMANDS
            .iter()
            .filter(|c| c.id != command.id && self.of(c).iter().any(|k| own.contains(k)))
            .map(|c| c.title)
            .chain(
                FIXED
                    .iter()
                    .filter(|(_, keys, _)| own.contains(keys))
                    .map(|(title, _, _)| *title),
            )
            .collect()
    }

    /// A command's shortcuts, as `mod+shift+k`.
    pub fn chords(&self, id: &str) -> Vec<&str> {
        COMMANDS
            .iter()
            .find(|c| c.id == id)
            .map_or_default(|c| self.of(c))
    }

    /// A command's first shortcut in words, or nothing when it has none.
    pub fn label(&self, id: &str) -> String {
        COMMANDS
            .iter()
            .find(|c| c.id == id)
            .and_then(|c| self.of(c).first().map(|k| parts(k).join(" ")))
            .unwrap_or_default()
    }

    /// A tooltip that names the shortcut when there is one.
    pub fn hint(&self, title: &str, id: &str) -> String {
        match self.label(id) {
            keys if keys.is_empty() => title.to_owned(),
            keys => format!("{title} ({keys})"),
        }
    }
}

impl Studio {
    pub fn key_input(&mut self, input: Input, tx: &mut Tx) {
        self.keys.problem = None;
        match input {
            Input::Record(id) => {
                self.keys.recording = id;
                return;
            }
            Input::Clear(id) => {
                self.keys.changed.insert(id.into(), None);
            }
            Input::Reset(id) => {
                self.keys.changed.remove(id);
            }
            Input::ResetAll => self.keys.changed.clear(),
            Input::OpenFile => return self.open_keys_file(tx),
            Input::Run(id) => return self.run_command(id, tx),
            Input::Page => return self.open_keys_page(tx),
        }
        self.keys.recording = None;
        self.save_keys();
    }

    fn save_keys(&mut self) {
        if let Err(error) = self.keys.save() {
            self.note = Some(format!("Could not save keybindings.json. {error}"));
        }
    }

    fn open_keys_file(&mut self, tx: &mut Tx) {
        let Some(path) = self.keys.path.clone() else {
            return;
        };
        if !path.exists() {
            self.save_keys();
        }
        if let Err(error) = tx.open_path(&path) {
            self.note = Some(format!("Could not open keybindings.json. {error}"));
        }
    }

    /// Take the next chord for the command being recorded.
    pub fn record_key(&mut self, event: &KeyEvent) -> bool {
        let Some(id) = self.keys.recording else {
            return false;
        };
        if self.panel != Some(Panel::Settings) {
            self.keys.recording = None;
            return false;
        }
        match event.key {
            Key::Escape => self.keys.recording = None,
            Key::Tab => return false,
            _ => match chord(event) {
                Some(keys) => {
                    self.keys.changed.insert(id.into(), Some(keys));
                    let stock = COMMANDS.iter().find(|c| c.id == id);
                    if stock.is_some_and(|c| self.keys.of(c) == c.keys) {
                        self.keys.changed.remove(id);
                    }
                    self.keys.recording = None;
                    self.keys.problem = None;
                    self.save_keys();
                }
                None => {
                    self.keys.problem = Some(format!(
                        "Hold {} or Alt, or press a function key.",
                        if cfg!(target_os = "macos") {
                            "Cmd"
                        } else {
                            "Ctrl"
                        }
                    ));
                }
            },
        }
        true
    }

    /// The action a shortcut stands for right now, if it applies.
    pub fn shortcut_action(&self, event: &KeyEvent) -> Option<Action> {
        self.command_action(self.keys.command_for(&chord(event)?)?)
    }

    /// What a command does right now, if it applies.
    fn command_action(&self, id: &str) -> Option<Action> {
        let slot = self.active.number;
        let open = self.panel.is_none();
        Some(match id {
            "settings" => Action::Show(Panel::Settings),
            "help" if self.panel == Some(Panel::Help) => Action::Dismiss,
            "help" => Action::Show(Panel::Help),
            "sidebar" => Action::ToggleSidebar,
            "refresh" => Action::Refresh,
            "close" if !open => Action::Dismiss,
            "close" if !self.others.is_empty() => Action::Close(slot),
            "close" | "quit" => Action::Quit,
            "new" => Action::New,
            "scratch" => Action::Thread(crate::threads::Input::Scratch),
            "find" => self.find_action(),
            "search" => Action::Thread(crate::threads::Input::Search),
            "reference" => {
                let thread = self.active.target.thread.filter(|_| open)?;
                Action::Reference(references::Input::Reference(thread))
            }
            "rename" | "settle" => return self.thread_shortcut(id),
            "model" => Action::Show(Panel::Picker),
            "prompts" => Action::Show(Panel::Catalog),
            "actions" if open => Action::Show(Panel::Actions),
            "stash" if open => Action::Drafts(drafts::Input::Stash(slot)),
            "path" if open => Action::InPane(slot, PaneAction::InsertPath),
            "dictate" if self.dictation_offered() => {
                Action::Dictate(dictation::Input::Toggle(slot))
            }
            "split" => Action::Split,
            "popout" if open => self.popout_action(slot),
            "shell" if !self.is_away(&self.active) => Action::Launch(crate::worker::App::Terminal),
            "zoom" => Action::InPane(slot, PaneAction::Zoom),
            "expand" if open => Action::InPane(slot, PaneAction::Tall),
            "pane-1" => Action::Focus(self.pane_at(1)?),
            "pane-2" => Action::Focus(self.pane_at(2)?),
            "pane-3" => Action::Focus(self.pane_at(3)?),
            "pane-4" => Action::Focus(self.pane_at(4)?),
            "project" => Action::Show(Panel::Project),
            "changes" => Action::Show(Panel::Changes),
            "github" => Action::Show(Panel::Pulls),
            "tasks" => Action::Page(Panel::Tasks),
            "usage" => Action::Limits(crate::limits::Input::Toggle),
            "access" if open => Action::InPane(slot, PaneAction::Show(Panel::Access)),
            "next" | "previous" => return self.neighbour(id == "next"),
            "inbox" => Action::Show(Panel::Inbox),
            "details" if open => Action::Bar(crate::top::Input::Side),
            "refine" if open => Action::Refine(crate::refine::Input::Open),
            "typed" if open => Action::Typed(crate::typed::Input::Open),
            "activity" if open => Action::Bar(crate::top::Input::Tab(crate::side::Tab::Activity)),
            "agent-chat" => Action::Page(Panel::Talk),
            "storage" => Action::Page(Panel::Storage),
            "phone" => Action::Library(crate::library::Input::Devices),
            "market" => Action::Page(Panel::Market),
            "extensions" => Action::Section(crate::settings::Page::Extensions),
            _ => return None,
        })
    }

    fn find_action(&self) -> Action {
        let thread = self.active.target.thread.is_some() && !self.blank_draft(&self.active);
        if self.panel.is_none() && thread {
            Action::Find(find::Input::Open)
        } else {
            Action::Thread(crate::threads::Input::Search)
        }
    }

    /// Whether quitting should wait for a second press, and arms it if so.
    pub fn quit_again(&mut self, tx: &mut Tx) -> bool {
        const WAIT: std::time::Duration = std::time::Duration::from_secs(2);
        if self.options.now.leave != crate::settings::Leave::Twice {
            return false;
        }
        let now = std::time::Instant::now();
        if self
            .leaving
            .is_some_and(|at| now.saturating_duration_since(at) < WAIT)
        {
            self.leaving = None;
            return false;
        }
        self.leaving = Some(now);
        self.note = Some(format!("Press {} again to quit.", self.keys.label("quit")));
        tx.wake_after(WAIT);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::Mods;

    fn press(key: Key, shift: bool, alt: bool) -> KeyEvent {
        let mut event = KeyEvent::from(key);
        event.mods = Mods {
            shift,
            alt,
            cmd: true,
            ..Mods::NONE
        };
        event
    }

    #[test]
    fn chords_read_the_same_from_every_way_a_key_arrives() {
        let shifted = Some("mod+shift+f".to_owned());
        assert_eq!(chord(&press(Key::Command('F'), false, false)), shifted);
        assert_eq!(chord(&press(Key::Command('f'), true, false)), shifted);
        assert_eq!(
            chord(&press(Key::Command('?'), true, false)).as_deref(),
            Some("mod+?")
        );
        assert_eq!(chord(&KeyEvent::from(Key::Text("a".into()))), None);
        assert_eq!(
            chord(&KeyEvent::from(Key::Function(5))).as_deref(),
            Some("f5")
        );
        assert_eq!(canonical("Shift+Ctrl+K").as_deref(), Some("mod+shift+k"));
        assert_eq!(canonical("mod++").as_deref(), Some("mod++"));
        for bad in ["k", "", "hyper+k", "mod+kk", "f40"] {
            assert_eq!(canonical(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_changed_binding_wins_and_reports_what_it_shares() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let mut keys = Bindings::default();
        keys.load(dir.path())?;
        assert_eq!(keys.command_for("mod+n"), Some("new"));
        keys.changed.insert("split".into(), Some("mod+n".into()));
        keys.changed.insert("help".into(), None);
        keys.save()?;
        let mut again = Bindings::default();
        again.load(dir.path())?;
        assert_eq!(again.command_for("mod+n"), Some("split"));
        assert_eq!(again.command_for("mod+t"), None);
        assert_eq!(again.command_for("f1"), None);
        let split = COMMANDS.iter().find(|c| c.id == "split");
        assert_eq!(split.map(|c| again.conflicts(c)), Some(vec!["New thread"]));
        Ok(())
    }

    #[test]
    fn every_default_belongs_to_one_command() {
        let keys = Bindings::default();
        for command in &COMMANDS {
            assert!(keys.conflicts(command).is_empty(), "{}", command.id);
            for chord in command.keys {
                assert_eq!(canonical(chord).as_deref(), Some(*chord));
            }
        }
    }
}
