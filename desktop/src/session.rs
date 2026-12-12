use crate::{
    Pane, Studio, Target,
    grid::Splits,
    layout::{DRAFT_LIMIT, SLOTS},
    reading::Reading,
};
use anyhow::{Context, Result, ensure};
use omarchycode::Client;
pub use omarchycode::Session;
use rune::TextEdit;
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
}

impl From<&Pane> for SavedPane {
    fn from(pane: &Pane) -> Self {
        Self {
            number: pane.number,
            target: pane.target,
            provider: pane.provider.clone(),
            draft: pane.draft.text.clone(),
        }
    }
}

impl SavedPane {
    fn restore(self, app: &Studio) -> Pane {
        let provider = self
            .target
            .thread
            .and_then(|id| app.thread(id))
            .map_or(self.provider, |t| t.provider.clone());
        let mut draft = TextEdit::new(self.draft);
        draft.set_caret(draft.text.len());
        Pane {
            number: self.number,
            target: self.target,
            provider,
            draft,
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
        if primary && shared_changed && self.open.iter().all(|pane| pane.draft.is_empty()) {
            app.open_threads(shared);
            return;
        }
        app.expanded = self.zoom && self.open.len() > 1;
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
        let Some(store) = &self.store else {
            return Ok(());
        };
        let session = Session::reserve(store, Client::Desktop)?;
        let shared = store.layout()?;
        if let Some(saved) = session.load::<Workspace>()? {
            saved.validate()?;
            saved.apply(self, shared, session.primary);
        } else if session.primary {
            self.open_threads(shared);
        }
        self.session = Some(session);
        Ok(())
    }

    pub fn save_workspace(&self) -> Result<()> {
        let workspace = Workspace {
            open: self.panes().map(SavedPane::from).collect(),
            parked: self.drafts.iter().map(SavedPane::from).collect(),
            focus: self.active.number,
            zoom: self.expanded,
            sidebar: self.sidebar,
            display: self.display,
            collapsed: self.collapsed.clone(),
            splits: self.splits,
            reading: self.reading.clone(),
        };
        workspace.validate()?;
        self.session
            .as_ref()
            .context("Desktop session unavailable")?
            .save(&workspace)?;
        Ok(())
    }
}
