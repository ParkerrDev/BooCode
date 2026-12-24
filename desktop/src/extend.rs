//! Extensions in the window: their buttons, their panels, the look they
//! bring, and the routines that run by the clock.
mod pages;
mod rows;

pub use pages::does_row;

use crate::{
    Action, Studio,
    controls::{Icon, LABEL, button, small},
    theme::Colors,
};
use omarchycode::{
    extensions::{Extension, Place, View},
    routines::{Job, Routine},
};
use rune::{Color, El, TextEdit, Tx, col, el, row, text};
use std::{
    collections::{BTreeMap, BTreeSet},
    time::{Duration, Instant},
};

/// A panel: its extension and its place in the list there.
type Which = (String, usize);

#[derive(Clone)]
pub enum Input {
    Enable(String, bool),
    Unfold(String),
    Set(String, String, serde_json::Value),
    /// Saves a typed setting.
    Write(String, String),
    Remove(String),
    Open(String),
    /// Asks an agent to make one.
    Make(&'static str),
    Press(String, usize),
    /// A control in a panel: a command to run, or words for the prompt.
    Row(Which, Option<String>, Option<String>),
    Side(Option<Which>),
    Routine(i64, bool),
    RemoveRoutine(i64),
    RunNow(String),
    Form(bool),
    When(&'static str),
    Command(bool),
    ProjectOf(Option<i64>),
    Add,
}

struct Shown {
    view: Option<Result<View, String>>,
    thread: Option<i64>,
    due: Option<Instant>,
    asking: bool,
}

/// What all extensions that are on change about the look.
#[derive(Clone, Default, PartialEq)]
struct Dress {
    colors: Vec<(String, [u8; 4])>,
    corners: Option<f32>,
    font: Option<String>,
    hint: Option<String>,
    hide: BTreeSet<String>,
}

#[derive(Default)]
pub struct Form {
    open: bool,
    title: TextEdit,
    when: TextEdit,
    what: TextEdit,
    command: bool,
    project: Option<i64>,
}

#[derive(Default)]
pub struct State {
    all: Vec<Extension>,
    failures: BTreeMap<String, Vec<String>>,
    routines: Vec<Routine>,
    open: Option<String>,
    side: Option<Which>,
    views: BTreeMap<Which, Shown>,
    fields: BTreeMap<(String, String), TextEdit>,
    form: Form,
    dress: Dress,
}

/// The icons an extension can name.
pub fn icon(name: &str) -> Icon {
    match name {
        "activity" | "pulse" => Icon::Pulse,
        "bolt" => Icon::Bolt,
        "chart" => Icon::Usage,
        "bell" => Icon::Bell,
        "bookmark" => Icon::Bookmark,
        "branch" | "git" => Icon::Git,
        "chat" => Icon::Talk,
        "check" => Icon::Check,
        "clock" => Icon::Clock,
        "code" | "terminal" => Icon::Terminal,
        "copy" => Icon::Copy,
        "disk" => Icon::Disk,
        "server" => Icon::Server,
        "download" => Icon::Download,
        "edit" => Icon::Edit,
        "eye" => Icon::Eye,
        "flask" => Icon::Flask,
        "folder" => Icon::Folder,
        "goal" => Icon::Goal,
        "home" => Icon::Home,
        "key" => Icon::Key,
        "link" => Icon::Link,
        "list" => Icon::Tasks,
        "music" | "speaker" => Icon::Speaker,
        "palette" => Icon::Palette,
        "people" => Icon::People,
        "picture" => Icon::Picture,
        "pin" => Icon::Pin,
        "play" => Icon::Play,
        "refresh" => Icon::Refresh,
        "search" => Icon::Search,
        "settings" => Icon::Settings,
        "shield" => Icon::Shield,
        "star" => Icon::Star,
        "stop" => Icon::Stop,
        "sun" | "sparkle" => Icon::Sparkle,
        "table" => Icon::Table,
        "trash" => Icon::Trash,
        "wand" => Icon::Wand,
        "wrench" => Icon::Wrench,
        _ => Icon::Puzzle,
    }
}

impl Dress {
    fn of(all: &[Extension]) -> Self {
        let mut out = Self::default();
        for look in all.iter().filter(|e| e.active).map(|e| &e.manifest.look) {
            for name in look.colors.keys() {
                if let Some(color) = look.color(name) {
                    out.colors.push((name.clone(), color));
                }
            }
            out.corners = look.corners.or(out.corners);
            out.font = look.font.clone().or(out.font);
            out.hint = look.placeholder.clone().or(out.hint);
            out.hide.extend(look.hide.iter().cloned());
        }
        out
    }
}

impl State {
    #[cfg(test)]
    pub fn count(&self) -> usize {
        self.all.len()
    }

    #[cfg(test)]
    pub fn scheduled(&self) -> usize {
        self.routines.len()
    }

    pub fn beside(&self) -> bool {
        self.side.is_some()
    }

    pub fn leave_side(&mut self) {
        self.side = None;
    }

    pub fn sample(all: Vec<Extension>, routines: Vec<Routine>) -> Self {
        Self {
            dress: Dress::of(&all),
            all,
            routines,
            ..Self::default()
        }
    }

    /// Puts the colors and corners of extensions over the theme's.
    pub fn dress(&self, c: &mut Colors) {
        let clear = c.canvas.a;
        for (name, [r, g, b, a]) in &self.dress.colors {
            let whole = u32::from_be_bytes([0, *r, *g, *b]);
            let color = Color::srgb(whole).alpha(f32::from(*a) / 255.);
            let at = match name.as_str() {
                "background" => {
                    c.canvas = color.alpha(color.a * clear);
                    &mut c.background
                }
                "surface" => {
                    c.glass = color.alpha(c.glass.a);
                    &mut c.surface
                }
                "sidebar" => &mut c.rail,
                "line" => &mut c.line,
                "text" => &mut c.text,
                "muted" => &mut c.muted,
                "accent" => &mut c.accent,
                "selection" => &mut c.tint,
                "link" => &mut c.signal,
                "error" => &mut c.error,
                "bubble" => &mut c.bubble,
                "edge" => &mut c.edge,
                _ => continue,
            };
            *at = color;
        }
        if let Some(corners) = self.dress.corners.filter(|r| r.is_finite()) {
            c.corner = Some(corners.clamp(0., 24.));
        }
    }

    pub fn font(&self) -> Option<&str> {
        self.dress.font.as_deref()
    }

    pub fn hint(&self) -> Option<&str> {
        self.dress.hint.as_deref()
    }

    /// An extension took this part away.
    pub fn hides(&self, part: &str) -> bool {
        self.dress.hide.contains(part)
    }
}

impl Studio {
    /// Reads what is installed again, and dresses the window when that
    /// changed its look.
    pub fn read_extensions(&mut self) {
        self.ask_still(
            |store| {
                let all = store.extensions()?;
                let mut failures = BTreeMap::new();
                for one in all.iter().filter(|e| e.active) {
                    let failed = store.extension_failures(&one.id)?;
                    if !failed.is_empty() {
                        failures.insert(one.id.clone(), failed);
                    }
                }
                Ok((all, failures, store.routines()?))
            },
            |s, answer, tx| {
                let Some((all, failures, routines)) = s.got(answer) else {
                    return;
                };
                let dress = Dress::of(&all);
                let state = &mut s.extend;
                state.all = all;
                state.failures = failures;
                state.routines = routines;
                let known: BTreeSet<Which> = state.panels(|_| true).map(|(w, _)| w).collect();
                state.views.retain(|which, _| known.contains(which));
                if state.side.as_ref().is_some_and(|w| !known.contains(w)) {
                    state.side = None;
                }
                if state.dress != dress {
                    state.dress = dress;
                    s.recolor();
                    s.dressed.clear();
                    tx.animated();
                }
            },
        );
    }

    /// Runs what is due by the clock.
    pub fn run_due_routines(&mut self) {
        self.read_extensions();
        self.ask_still(omarchycode::Store::due_routines, |s, answer, _| {
            for routine in s.got(answer).unwrap_or_default() {
                s.run_routine(routine);
            }
        });
    }

    fn run_routine(&mut self, routine: Routine) {
        if let Job::Prompt(words) = routine.job {
            let started = self.start_routine(routine.project, words);
            let note = match started {
                Ok(()) => "Started a thread".to_owned(),
                Err(error) => format!("Failed: {error}"),
            };
            self.keep(move |s| s.note_routine(&routine.key, &note));
            return;
        }
        self.ask_still(
            move |store| store.run_routine(&routine),
            |s, answer, _| {
                s.got(answer);
                s.read_extensions();
            },
        );
    }

    /// A thread of its own for a routine's prompt. The panes stay as they are.
    fn start_routine(&mut self, project: Option<i64>, words: String) -> omarchycode::Result<()> {
        let (Some(store), Some(worker)) = (&self.store, &self.worker) else {
            return Ok(());
        };
        if self.jobs.len() >= 16 {
            return Err(omarchycode::Error::Invalid("16 agents already work".into()));
        }
        let project = match project {
            Some(id) => id,
            None => store.scratch()?,
        };
        let provider = self.data.default_provider();
        let id = store.thread(project, &provider, None)?;
        let target = store.delivery_target(id, &provider)?;
        let mut job = worker.run(id, crate::worker::Submission::plain(words, target))?;
        job.dispatch();
        self.jobs.insert(id, job);
        self.refresh();
        Ok(())
    }

    /// Fills the panels in view and keeps them fresh.
    pub fn poll_extend(&mut self, tx: &mut Tx) -> bool {
        if self.worker.is_none() || self.panel.is_some() || self.extend.all.is_empty() {
            return false;
        }
        let (now, thread) = (Instant::now(), self.active.target.thread);
        let side = self.extend.side.clone();
        let wanted: Vec<_> = self
            .extend
            .panels(|_| true)
            .filter(|(which, panel)| {
                !matches!(panel.place, Place::Side | Place::Top) || side.as_ref() == Some(which)
            })
            .map(|(which, panel)| (which, panel.clone()))
            .collect();
        for (which, panel) in wanted {
            let shown = self.extend.views.entry(which.clone()).or_insert(Shown {
                view: None,
                thread,
                due: Some(now),
                asking: false,
            });
            if shown.thread != thread {
                shown.thread = thread;
                shown.due = Some(now);
            }
            if shown.asking || shown.due.is_none_or(|due| due > now) {
                if let Some(due) = shown.due {
                    tx.wake_after(
                        due.saturating_duration_since(now)
                            .max(Duration::from_millis(50)),
                    );
                }
                continue;
            }
            shown.asking = true;
            self.fill_panel(which, panel, thread);
        }
        false
    }

    fn fill_panel(
        &mut self,
        which: Which,
        panel: omarchycode::extensions::Panel,
        thread: Option<i64>,
    ) {
        let id = which.0.clone();
        let every = panel.every;
        self.ask(
            move |store| Ok(store.view(&id, &panel, thread)),
            move |s, answer, _| {
                let view = s.got(answer);
                if let Some(shown) = s.extend.views.get_mut(&which) {
                    shown.asking = false;
                    shown.view = view.map(|v| v.map_err(|e| e.to_string()));
                    shown.due = (every > 0)
                        .then(|| Instant::now().checked_add(Duration::from_secs(every)))
                        .flatten();
                }
            },
        );
    }

    /// Runs one command of an extension, says what it said, and then fills
    /// its panels again.
    fn run_extension(&mut self, id: String, command: String) {
        let thread = self.active.target.thread;
        self.ask(
            move |store| {
                let extension = store.extension(&id)?;
                let said = store.run_extension(&extension, &command, thread, None)?;
                Ok((id, said))
            },
            |s, answer, _| {
                let Some((id, said)) = s.got(answer) else {
                    return;
                };
                if let Some(line) = said.lines().find(|l| !l.trim().is_empty()) {
                    s.note = Some(line.chars().take(200).collect());
                }
                for (which, shown) in &mut s.extend.views {
                    if which.0 == id {
                        shown.due = Some(Instant::now());
                    }
                }
            },
        );
    }

    fn say_in_prompt(&mut self, words: &str, tx: &mut Tx) {
        self.active.draft.insert(words);
        self.draft_changed(tx);
        self.focus_editor(tx);
    }

    pub fn extend_input(&mut self, input: Input, tx: &mut Tx) {
        match input {
            Input::Press(id, at) => {
                let found = self.extend.all.iter().find(|e| e.id == id);
                let Some(button) = found.and_then(|e| e.manifest.buttons.get(at)).cloned() else {
                    return;
                };
                if let Some(command) = button.run {
                    self.run_extension(id, command);
                } else if let Some(words) = button.prompt {
                    self.say_in_prompt(&words, tx);
                }
            }
            Input::Row(which, run, prompt) => {
                if let Some(words) = prompt {
                    self.say_in_prompt(&words, tx);
                } else if let Some(command) = run {
                    self.run_extension(which.0, command);
                }
            }
            Input::Side(which) => {
                self.extend.side = which.filter(|w| self.extend.side.as_ref() != Some(w));
            }
            other => self.extend_settings(other, tx),
        }
    }

    /// Buttons for one place: icons in bars, words where there is room.
    pub fn extension_buttons(&self, place: Place) -> Vec<El> {
        let c = self.data.colors;
        let mut out = Vec::new();
        for extension in self.extend.all.iter().filter(|e| e.active) {
            for (i, b) in extension.manifest.buttons.iter().enumerate() {
                if b.place != place && !(place == Place::Top && b.place == Place::Side) {
                    continue;
                }
                let key = format!("extension-{}-{i}", extension.id);
                let action = Action::Extend(Input::Press(extension.id.clone(), i));
                let face = button(key, b.title.clone(), c, action);
                out.push(if place == Place::Home {
                    face.child(icon(&b.icon).draw(15., c.muted))
                        .child(text(b.title.clone()).font(LABEL).color(c.muted))
                } else {
                    face.w(28.)
                        .h(28.)
                        .px(0.)
                        .center()
                        .help(b.title.clone())
                        .child(icon(&b.icon).draw(16., c.muted))
                });
            }
        }
        out
    }

    /// What opens the panels that stand beside the conversation.
    pub fn extension_toggles(&self) -> Vec<El> {
        let c = self.data.colors;
        let beside =
            |p: &omarchycode::extensions::Panel| matches!(p.place, Place::Side | Place::Top);
        self.extend
            .panels(beside)
            .map(|((id, at), panel)| {
                let open = self.extend.side.as_ref() == Some(&(id.clone(), at));
                button(
                    format!("panel-{id}-{at}"),
                    panel.title.clone(),
                    c,
                    Action::Extend(Input::Side(Some((id, at)))),
                )
                .checked(open)
                .w(28.)
                .h(28.)
                .px(0.)
                .center()
                .help(panel.title.clone())
                .fill(if open { c.tint } else { Color::TRANSPARENT })
                .child(icon(&panel.icon).draw(16., c.muted))
            })
            .collect()
    }

    pub fn extension_side(&self, frame: crate::frame::Frame) -> Option<El> {
        let c = self.data.colors;
        let which = self.extend.side.as_ref()?;
        let (_, panel) = self.extend.panels(|_| true).find(|(w, _)| w == which)?;
        let title = row()
            .center_y()
            .gap(8.)
            .child(icon(&panel.icon).draw(16., c.muted))
            .child(
                text(panel.title.clone())
                    .font(crate::controls::TITLE)
                    .color(c.text)
                    .grow(1.),
            )
            .child(small(
                "extension-close",
                "Close",
                Icon::X,
                c,
                Action::Extend(Input::Side(None)),
            ));
        let body = col()
            .w_full()
            .gap(10.)
            .pb(16.)
            .px(4.)
            .child(self.extension_rows(which));
        Some(self.side_frame("extension-panel", frame, title, body))
    }

    /// Panels that stand in a page: over the prompt, on a new thread or at
    /// the foot of the sidebar.
    pub fn extension_panels(&self, place: Place) -> Option<El> {
        let mut out = col().w_full().gap(8.);
        let mut any = false;
        for (which, _) in self.extend.panels(|p| p.place == place) {
            any = true;
            out = out.child(self.extension_rows(&which));
        }
        any.then_some(out)
    }

    fn extension_rows(&self, which: &Which) -> El {
        let c = self.data.colors;
        let shown = self.extend.views.get(which).and_then(|s| s.view.as_ref());
        match shown {
            Some(Ok(view)) => self.rows(which, &view.rows),
            Some(Err(error)) => text(error.clone()).font(LABEL).color(c.error).wrap(),
            None => el().h(4.),
        }
    }
}

impl State {
    fn panels(
        &self,
        wanted: impl Fn(&omarchycode::extensions::Panel) -> bool,
    ) -> impl Iterator<Item = (Which, &omarchycode::extensions::Panel)> {
        self.all
            .iter()
            .filter(|e| e.active)
            .flat_map(|e| {
                let panels = e.manifest.panels.iter().enumerate();
                panels.map(|(i, p)| ((e.id.clone(), i), p))
            })
            .filter(move |(_, p)| wanted(p))
    }
}
