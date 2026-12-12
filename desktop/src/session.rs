use crate::{
    Pane, Studio, Target,
    grid::Splits,
    layout::{DRAFT_LIMIT, SLOTS},
    reading::Reading,
};
use anyhow::{Context, Result, bail, ensure};
use omarchycode::Store;
use rune::TextEdit;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::{File, TryLockError},
    io::{Read, Write},
    os::unix::fs::OpenOptionsExt,
    path::PathBuf,
};

const LIMIT: u64 = 16 * 1024 * 1024;
const WINDOWS: u8 = 16;

pub struct Session {
    file: PathBuf,
    _guard: File,
    pub primary: bool,
}

#[derive(Serialize, Deserialize)]
struct Workspace {
    open: Vec<SavedPane>,
    parked: Vec<SavedPane>,
    focus: u8,
    zoom: bool,
    sidebar: bool,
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

impl Session {
    fn reserve(store: &Store) -> Result<Self> {
        for slot in 1..=WINDOWS {
            let file = store.directory().join(format!("desktop-{slot}.json"));
            let guard = File::options()
                .create(true)
                .truncate(false)
                .write(true)
                .mode(0o600)
                .open(file.with_extension("lock"))?;
            match guard.try_lock() {
                Ok(()) => {
                    return Ok(Self {
                        file,
                        _guard: guard,
                        primary: slot == 1,
                    });
                }
                Err(TryLockError::WouldBlock) => (),
                Err(TryLockError::Error(error)) => return Err(error.into()),
            }
        }
        bail!("All desktop sessions are in use")
    }

    fn load(&self) -> Result<Option<Workspace>> {
        if !self.file.try_exists()? {
            return Ok(None);
        }
        let file = File::open(&self.file)?;
        ensure!(
            file.metadata()?.len() <= LIMIT,
            "Desktop session exceeds 16 MiB"
        );
        let workspace: Workspace = serde_json::from_reader(file.take(LIMIT))?;
        workspace.validate()?;
        Ok(Some(workspace))
    }

    fn save(&self, app: &Studio) -> Result<()> {
        let workspace = Workspace {
            open: app.panes().map(SavedPane::from).collect(),
            parked: app.drafts.iter().map(SavedPane::from).collect(),
            focus: app.active.number,
            zoom: app.expanded,
            sidebar: app.sidebar,
            splits: app.splits,
            reading: app.reading.clone(),
        };
        workspace.validate()?;
        let bytes = serde_json::to_vec(&workspace)?;
        ensure!(
            u64::try_from(bytes.len())? <= LIMIT,
            "Desktop session exceeds 16 MiB"
        );
        let mut temp = tempfile::NamedTempFile::new_in(
            self.file.parent().context("Missing workspace directory")?,
        )?;
        temp.write_all(&bytes)?;
        temp.as_file().sync_all()?;
        temp.persist(&self.file)?;
        Ok(())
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
        let session = Session::reserve(store)?;
        let shared = store.layout()?;
        if let Some(saved) = session.load()? {
            saved.apply(self, shared, session.primary);
        } else if session.primary {
            self.open_threads(shared);
        }
        self.session = Some(session);
        Ok(())
    }

    pub fn save_workspace(&self) -> Result<()> {
        self.session
            .as_ref()
            .context("Desktop session unavailable")?
            .save(self)
    }
}
