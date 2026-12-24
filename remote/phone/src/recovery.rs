//! Unsent text belongs to the phone. Only restore after the matching control
//! workspace has supplied the thread list. Recovery never calls a provider.
use crate::queue_file::{self, Archive};
use crate::{Page, State, files::Pending, send_grace::MAX_PROMPT_BYTES, upload::Part};
use anyhow::{Result, ensure};
use rune::Tx;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::File,
    io::{BufReader, ErrorKind},
    path::Path,
    time::{Duration, Instant},
};

const THREAD_LIMIT: usize = 32;
pub(super) const FILE_LIMIT: u64 = 12 * 1024 * 1024;
const QUIET: Duration = Duration::from_millis(400);

#[derive(Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Edit {
    pub id: String,
    pub text: String,
}

#[derive(PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Entry {
    project: i64,
    draft: Pending,
    edit: Option<Edit>,
}

pub(super) type Entries = BTreeMap<i64, Entry>;

#[derive(Default)]
pub(super) struct Recovery {
    pub(super) entries: Entries,
    changed: Option<Instant>,
    pub failed: bool,
}

fn valid_text(text: &str) -> bool {
    !text.contains('\0') && text.len() <= MAX_PROMPT_BYTES
}

impl Entry {
    fn empty(&self) -> bool {
        self.draft.text().is_empty() && self.draft.parts().is_empty() && self.edit.is_none()
    }

    fn valid(&self) -> bool {
        self.project > 0
            && !self.empty()
            && self.draft.valid()
            && valid_text(self.draft.text())
            && self.edit.as_ref().is_none_or(|e| {
                e.id.len() == 32
                    && e.id.bytes().all(|b| b.is_ascii_hexdigit())
                    && valid_text(&e.text)
            })
    }
}

pub(super) fn read_legacy(path: &Path) -> Result<Entries> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(Entries::new()),
        Err(err) => return Err(err.into()),
    };
    let info = file.metadata()?;
    ensure!(
        info.is_file() && info.len() <= FILE_LIMIT,
        "Invalid recovery file"
    );
    let rows: Entries = serde_json::from_reader(BufReader::new(file))?;
    validate(&rows)?;
    Ok(rows)
}

pub(super) fn validate(rows: &Entries) -> Result<()> {
    ensure!(rows.len() <= THREAD_LIMIT, "Too many local drafts");
    ensure!(
        rows.iter().all(|(&id, row)| id > 0 && row.valid()),
        "Invalid draft"
    );
    Ok(())
}

impl Recovery {
    fn replace(&mut self, thread: i64, entry: Entry) -> Result<Option<Entry>> {
        let old = self.entries.get(&thread);
        ensure!(
            old.is_none_or(|v| v.project == entry.project),
            "Different project"
        );
        if entry.empty() {
            return Ok(self.entries.remove(&thread));
        }
        ensure!(entry.valid() && thread > 0, "Invalid draft");
        ensure!(
            old.is_some() || self.entries.len() < THREAD_LIMIT,
            "Recovery full"
        );
        Ok(self.entries.insert(thread, entry))
    }

    pub fn has_drafts(&self) -> bool {
        self.failed || !self.entries.is_empty()
    }

    pub fn parts(&self) -> impl Iterator<Item = &Part> {
        self.entries.values().flat_map(|row| row.draft.parts())
    }

    pub fn allow_cleanup(&self) -> bool {
        !self.failed
    }
}

impl State {
    pub(super) fn restore_entries(&mut self, entries: Entries) {
        self.recovery.entries = entries;
        self.restore_rows(|_| true);
    }

    /// Bring back what was being written in threads that are listed now.
    pub(super) fn restore_rows(&mut self, wanted: impl Fn(i64) -> bool) {
        let entries = std::mem::take(&mut self.recovery.entries);
        for (&id, row) in entries.iter().take(THREAD_LIMIT) {
            if wanted(id)
                && self
                    .ws
                    .threads
                    .iter()
                    .any(|t| t.id == id && t.project == row.project)
            {
                self.saved.insert(id, row.draft.text().to_owned());
                if !row.draft.parts().is_empty() {
                    self.files.drafts.insert(id, row.draft.parts().to_vec());
                }
            }
        }
        self.recovery.entries = entries;
    }

    pub(super) fn private_edit(&self) -> Option<&Edit> {
        let entry = self.recovery.entries.get(&self.thread)?;
        if !self.ws.control || entry.project != self.project()? {
            return None;
        }
        entry.edit.as_ref()
    }

    pub(super) fn defer_draft(&mut self, tx: &mut Tx) {
        if matches!(self.queue_file, Archive::Paired(_)) {
            self.recovery.changed = Some(Instant::now());
            tx.wake_after(QUIET);
        }
    }

    pub(super) fn poll_draft(&mut self, tx: &mut Tx) -> bool {
        let Some(changed) = self.recovery.changed else {
            return false;
        };
        let wait = QUIET.saturating_sub(changed.elapsed());
        if !wait.is_zero() {
            tx.wake_after(wait);
            return false;
        }
        self.persist_private();
        true
    }

    fn current_edit(&self) -> Option<Edit> {
        if self.page != Page::DraftEditor {
            return self.private_edit().cloned();
        }
        let id = self.shelf.edit_id.as_ref()?;
        let text = &self.shelf.editor.text;
        if self
            .shelf
            .rows
            .iter()
            .any(|row| &row.id == id && &row.body == text)
        {
            return None;
        }
        Some(Edit {
            id: id.clone(),
            text: text.clone(),
        })
    }

    pub(super) fn leave_editor(&mut self) -> Page {
        let edit = self.current_edit();
        self.store_private(edit.clone());
        if self.recovery.failed && edit.is_some() && self.private_edit() != edit.as_ref() {
            self.shelf.discarding = true;
            return Page::DraftEditor;
        }
        self.close_editor()
    }

    pub(super) fn close_editor(&mut self) -> Page {
        self.shelf.discarding = false;
        self.shelf.edit_id = None;
        self.shelf.editor.clear();
        Page::Drafts
    }

    pub(super) fn persist_private(&mut self) {
        let edit = self.current_edit();
        self.store_private(edit);
    }

    pub(super) fn store_private(&mut self, edit: Option<Edit>) {
        if self.ws.control {
            self.recovery.changed = None;
            let saved = self.write_private(self.pending(), edit, false);
            self.recovery.failed = saved.is_err();
        }
    }

    pub(super) fn protect_draft(&mut self, draft: Pending) -> bool {
        let saved = self.write_private(draft, self.current_edit(), true);
        self.recovery.failed = saved.is_err();
        if self.recovery.failed {
            self.pause_queue();
            self.error = "Could not save this message. Check phone storage and try again.".into();
            return false;
        }
        self.recovery.changed = None;
        true
    }

    fn write_private(&mut self, draft: Pending, edit: Option<Edit>, force: bool) -> Result<()> {
        let file = match &self.queue_file {
            Archive::Session => return Ok(()),
            Archive::Unavailable => anyhow::bail!("Unreadable drafts"),
            Archive::Paired(file) => file,
        };
        let Some(project) = self.project() else {
            ensure!(!force, "Missing project");
            return Ok(());
        };
        let entry = Entry {
            project,
            draft,
            edit,
        };
        let old = self.recovery.entries.get(&self.thread);
        if !force
            && !self.recovery.failed
            && (old == Some(&entry) || (old.is_none() && entry.empty()))
        {
            return Ok(());
        }
        let prior = self.recovery.replace(self.thread, entry)?;
        if let Err(error) = queue_file::save(file, &self.queues, &self.recovery.entries) {
            if let Some(old) = prior {
                self.recovery.entries.insert(self.thread, old);
            } else {
                self.recovery.entries.remove(&self.thread);
            }
            return Err(error);
        }
        Ok(())
    }
}
