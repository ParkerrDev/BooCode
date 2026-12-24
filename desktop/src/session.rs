use crate::{
    Pane, Studio, Target,
    grid::Splits,
    layout::{DRAFT_LIMIT, SLOTS},
    reading::Reading,
};
use anyhow::{Context, Result, ensure};
use omarchycode::Client;
pub use omarchycode::Session;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Serialize, Deserialize)]
struct Workspace {
    open: Vec<SavedPane>,
    parked: Vec<SavedPane>,
    focus: u8,
    zoom: bool,
    sidebar: bool,
    #[serde(default)]
    display: crate::settings::Display,
    #[serde(default)]
    usage_metric: crate::statistics::Metric,
    #[serde(default)]
    usage_range: omarchycode::statistics::Range,
    #[serde(default)]
    speech: crate::speech::Preferences,
    #[serde(default)]
    cite_key: bool,
    #[serde(default)]
    dictation: crate::dictation::Prefs,
    #[serde(default)]
    models: omarchycode::interface::WindowModels,
    #[serde(default)]
    collapsed: std::collections::BTreeSet<i64>,
    splits: Splits,
    reading: BTreeMap<i64, Reading>,
}

#[derive(Serialize, Deserialize)]
struct SavedPane {
    number: u8,
    target: Target,
    provider: String,
    draft: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    files: Vec<omarchycode::DraftFile>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    quotes: Vec<omarchycode::Citation>,
    #[serde(default)]
    organizer: bool,
    #[serde(default, skip_serializing_if = "crate::outbox::Queue::is_empty")]
    queue: crate::outbox::Queue,
}

impl From<&Pane> for SavedPane {
    fn from(pane: &Pane) -> Self {
        Self {
            number: pane.number,
            target: pane.target,
            provider: pane.provider.clone(),
            draft: crate::references::markdown(&pane.draft),
            files: pane.files.clone(),
            quotes: pane.citations(),
            organizer: pane.organizer,
            queue: pane.queue.clone(),
        }
    }
}

impl SavedPane {
    // A saved countdown only restores private text. No timer or permission to run survives a restart.
    fn snapshot(app: &Studio, pane: &Pane, releasing: Option<i64>) -> Result<Self> {
        let mut saved = Self::from(pane);
        let Some(job) = pane
            .target
            .thread
            .filter(|id| Some(*id) != releasing)
            .and_then(|id| app.jobs.get(&id))
            .filter(|job| job.hold.is_some())
        else {
            return Ok(saved);
        };
        let input = &job.input;
        if input.delivery.is_some() || pane.composing() {
            saved.queue.restore(input.clone());
        } else {
            let prefix = omarchycode::Citation::prefix(&input.quotes)?;
            input
                .original_prompt()
                .strip_prefix(&prefix)
                .context("Cannot recover the original quoted draft")?
                .clone_into(&mut saved.draft);
            saved.quotes.clone_from(&input.quotes);
            saved.files.clone_from(&input.files);
            saved.organizer = input.organizer;
        }
        Ok(saved)
    }

    fn restore(self, app: &Studio) -> Pane {
        let provider = self
            .target
            .thread
            .and_then(|id| app.thread(id))
            .map_or(self.provider, |t| t.provider.clone());
        let mut draft = crate::references::restore(&self.draft, app.data.workspace);
        draft.set_caret(draft.text.len());
        Pane {
            number: self.number,
            target: self.target,
            provider,
            draft,
            files: self.files,
            organizer: self.organizer,
            queue: self.queue,
            quotes: self.quotes.into_iter().map(Into::into).collect(),
        }
    }
}

impl Workspace {
    fn validate(&self) -> Result<()> {
        ensure!(
            (1..=SLOTS.len()).contains(&self.open.len()) && self.parked.len() <= DRAFT_LIMIT,
            "Invalid saved pane count"
        );
        ensure!(
            self.open.iter().any(|p| p.number == self.focus),
            "Missing focused pane"
        );
        for p in self
            .open
            .iter()
            .chain(&self.parked)
            .take(DRAFT_LIMIT.saturating_add(SLOTS.len()))
        {
            p.queue.validate(p.target.thread)?;
            ensure!(
                p.files.len() <= omarchycode::MAX_FILES,
                "Too many attached files"
            );
            ensure!(
                p.quotes.len() <= omarchycode::MAX_CITATIONS,
                "Too many saved quotes"
            );
            for q in p.quotes.iter().take(omarchycode::MAX_CITATIONS) {
                q.validate()?;
            }
            ensure!(SLOTS.contains(&p.number), "Invalid pane number");
        }
        for p in self.open.iter().take(SLOTS.len()) {
            let repeats = self
                .open
                .iter()
                .filter(|other| {
                    other.number == p.number
                        || (p.target.thread.is_some() && other.target.thread == p.target.thread)
                })
                .count();
            ensure!(repeats == 1, "Duplicate pane or thread in saved workspace");
        }
        Ok(())
    }

    fn apply(self, app: &mut Studio, shared: Vec<i64>, primary: bool) {
        app.sidebar = self.sidebar;
        app.display = self.display;
        app.accounts.statistics.metric = self.usage_metric;
        app.accounts.statistics.range = self.usage_range;
        app.speech.prefs = self.speech;
        app.citing.shortcut = self.cite_key;
        app.speech.dictation.prefs = self.dictation;
        app.prefs = self.models.values;
        app.collapsed = self.collapsed.into_iter().take(256).collect();
        app.splits = self.splits;
        app.reading = self.reading;
        for saved in self.parked.into_iter().take(DRAFT_LIMIT) {
            app.drafts.push(saved.restore(app));
        }
        let shared_changed = !self
            .open
            .iter()
            .filter_map(|p| p.target.thread)
            .eq(shared.iter().copied());
        if primary
            && shared_changed
            && self.open.iter().all(|pane| {
                pane.queue.is_empty()
                    && pane.draft.is_empty()
                    && pane.files.is_empty()
                    && pane.quotes.is_empty()
            })
        {
            app.open_threads(shared);
            return;
        }
        app.expanded = self.zoom && self.open.len() > 1;
        app.places.set(self.open.iter().map(|p| p.number).collect());
        for saved in self.open.into_iter().take(SLOTS.len()) {
            let pane = saved.restore(app);
            if pane.number == self.focus {
                app.active = pane;
            } else {
                app.others.insert(pane.number, pane);
            }
        }
    }
}

impl Studio {
    pub fn restore(&mut self, initial: String) {
        if let Err(error) = self.load_workspace() {
            self.note = Some(format!("Could not restore desktop session. {error}"));
        }
        if !initial.is_empty() {
            self.launch_draft(initial);
        }
        self.active.draft.focused = true;
        self.track_threads();
    }

    fn load_workspace(&mut self) -> Result<()> {
        let Some(store) = self.store.clone() else {
            return Ok(());
        };
        let session = Session::reserve(&store, Client::Desktop)?;
        let shared = store.layout()?;
        if let Some(saved) = session.load::<Workspace>()? {
            saved.validate()?;
            saved.apply(self, shared, session.primary);
        } else if session.primary {
            self.open_threads(shared);
        }
        self.session = Some(session);
        self.restore_interface();
        Ok(())
    }

    pub fn restore_interface(&mut self) {
        let Ok(saved) = &self.data.interface else {
            self.note = Some("Could not load model and chat preferences.".into());
            return;
        };
        self.prefs.clone_from(&saved.value.models);
        self.display.chat = saved.value.chat;
        self.display.wide = saved.value.wide;
        self.display.compact = saved.value.compact;
        self.display.recent = saved.value.recent;
    }

    pub fn change_interface(&mut self) {
        let (Some(store), Ok(snapshot)) = (&self.store, &mut self.data.interface) else {
            self.note = Some("Model and chat preferences are unavailable.".into());
            return;
        };
        let next = omarchycode::interface::Interface {
            models: self.prefs.clone(),
            chat: self.display.chat,
            wide: self.display.wide,
            compact: self.display.compact,
            recent: self.display.recent,
        };
        match store.save_interface(snapshot.revision, &next) {
            Ok(revision) => {
                snapshot.revision = revision;
                snapshot.value = next;
            }
            Err(e) => {
                self.restore_interface();
                self.note = Some(e.to_string());
                self.refresh();
            }
        }
    }

    pub fn draft_changed(&mut self, tx: &mut rune::Tx) {
        self.style_drafts();
        self.sync_suggest();
        if self.session.is_some() {
            self.pending.draft_save.edited();
            if let Some(wait) = self.pending.draft_save.wait() {
                tx.wake_after(wait);
            }
        }
    }

    pub fn poll_draft_save(&mut self, tx: &mut rune::Tx) -> bool {
        const WARNING: &str = "Draft changes are only in this window. Retrying.";
        let Some(wait) = self.pending.draft_save.wait() else {
            return false;
        };
        if self.pending.quit {
            return false;
        }
        if !wait.is_zero() {
            tx.wake_after(wait);
            return false;
        }
        if let Err(error) = self.save_workspace() {
            self.note = Some(format!("{WARNING} {error}"));
            self.pending.draft_save.failed();
            if let Some(delay) = self.pending.draft_save.wait() {
                tx.wake_after(delay);
            }
            return true;
        }
        if self
            .note
            .as_deref()
            .is_some_and(|note| note.starts_with(WARNING))
        {
            self.note = None;
            return true;
        }
        false
    }

    pub fn save_workspace(&self) -> Result<()> {
        self.save_before_dispatch(None)
    }

    pub fn save_before_dispatch(&self, releasing: Option<i64>) -> Result<()> {
        let workspace = Workspace {
            open: self
                .panes()
                .map(|pane| SavedPane::snapshot(self, pane, releasing))
                .collect::<Result<Vec<_>>>()?,
            parked: self.drafts.iter().map(SavedPane::from).collect(),
            focus: self.active.number,
            zoom: self.expanded,
            sidebar: self.sidebar,
            display: self.display,
            usage_metric: self.accounts.statistics.metric,
            usage_range: self.accounts.statistics.range,
            speech: self.speech.prefs.clone(),
            cite_key: self.citing.shortcut,
            dictation: self.speech.dictation.prefs,
            models: omarchycode::interface::WindowModels {
                imported_t3: true,
                values: self.prefs.clone(),
            },
            collapsed: self.collapsed.clone(),
            splits: self.splits,
            reading: self.reading.clone(),
        };
        workspace.validate()?;
        self.session
            .as_ref()
            .context("Desktop session unavailable")?
            .save(&workspace)?;
        self.pending.draft_save.saved();
        Ok(())
    }
}
