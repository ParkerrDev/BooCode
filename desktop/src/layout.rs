use crate::{Panel, RequestState, Studio, Target};
use rune::{TextEdit, Tx};

#[derive(Clone, Copy)]
pub enum PaneAction {
    Show(Panel),
    Reply(i64, i64),
    Fork(i64, i64),
    Zoom,
    /// Room for a long prompt, or back.
    Tall,
    InsertPath,
    File(crate::files::Input),
    Send,
    Stop(std::thread::ThreadId),
}

pub const SLOTS: [u8; 4] = [1, 2, 3, 4];
pub const DRAFT_LIMIT: usize = 64;

#[derive(Default)]
pub struct Pane {
    pub number: u8,
    pub target: Target,
    pub provider: String,
    pub draft: TextEdit,
    pub files: Vec<omarchycode::DraftFile>,
    pub quotes: Vec<crate::citations::Draft>,
    pub organizer: bool,
    pub queue: crate::outbox::Queue,
}

impl Pane {
    pub fn new(number: u8, target: Target, provider: String) -> Self {
        Self {
            number,
            target,
            provider,
            draft: TextEdit::default(),
            files: Vec::new(),
            quotes: Vec::new(),
            organizer: false,
            queue: crate::outbox::Queue::default(),
        }
    }
    pub fn organizing(&self) -> bool {
        omarchycode::organize::triggered(&self.draft.text)
    }
    pub fn has_draft(&self) -> bool {
        self.composing() || !self.queue.is_empty()
    }
    pub fn composing(&self) -> bool {
        !self.draft.text.is_empty() || !self.files.is_empty() || !self.quotes.is_empty()
    }
    pub fn prompt(&self) -> String {
        format!("pane-{}/prompt", self.number)
    }
    fn matches(&self, number: u8, target: Target) -> bool {
        self.target == target && (target.thread.is_some() || self.number == number)
    }
}

impl Studio {
    pub fn pane(&self, number: u8) -> Option<&Pane> {
        if self.active.number == number {
            Some(&self.active)
        } else {
            self.others.get(&number)
        }
    }
    pub fn pane_mut(&mut self, number: u8) -> Option<&mut Pane> {
        if self.active.number == number {
            Some(&mut self.active)
        } else {
            self.others.get_mut(&number)
        }
    }
    /// Where a thread's draft and queue live, on screen or left behind.
    pub fn home(&self, thread: i64) -> Option<&Pane> {
        self.panes()
            .chain(&self.drafts)
            .find(|p| p.target.thread == Some(thread))
    }
    pub fn home_mut(&mut self, thread: i64) -> Option<&mut Pane> {
        std::iter::once(&mut self.active)
            .chain(self.others.values_mut())
            .chain(&mut self.drafts)
            .find(|p| p.target.thread == Some(thread))
    }
    pub fn space(&self) -> bool {
        self.vacancy().is_some()
    }
    pub fn ids(&self) -> Vec<i64> {
        self.panes().filter_map(|p| p.target.thread).collect()
    }

    pub fn pane_action(&mut self, number: u8, action: PaneAction, tx: &mut Tx) {
        if self.panel.is_some() || self.pane(number).is_none() {
            return;
        }
        self.activate(number);
        match action {
            PaneAction::Show(panel) => self.show(panel, tx),
            PaneAction::Reply(id, v) => self.respond(id, v, tx),
            PaneAction::Fork(id, v) => self.write(crate::Change::Branch(id, v, None, false)),
            PaneAction::Zoom => self.zoom(tx),
            PaneAction::Tall => self.toggle_tall(self.active.number, tx),
            PaneAction::File(input) => self.file_action(input, tx),
            PaneAction::InsertPath => self.choose_path(tx),
            PaneAction::Send => self.submit(),
            PaneAction::Stop(worker) => {
                if let Some(job) = self.active.target.thread.and_then(|id| self.jobs.get(&id))
                    && job.handle.thread().id() == worker
                {
                    job.stop();
                    self.focus_editor(tx);
                }
            }
        }
    }

    pub fn activate(&mut self, number: u8) {
        if self.pending.write || self.panel.is_some() {
            return;
        }
        if let Some(pane) = self.others.remove(&number) {
            let mut old = std::mem::replace(&mut self.active, pane);
            old.draft.focused = false;
            self.others.insert(old.number, old);
        }
    }
    pub fn focus_pane(&mut self, number: u8, tx: &mut Tx) {
        if self.panel.is_some() || self.pane(number).is_none() {
            return;
        }
        self.activate(number);
        self.focus_editor(tx);
    }
    pub fn focus_editor(&mut self, tx: &mut Tx) {
        self.active.draft.focused = true;
        tx.focus(self.active.prompt(), false);
    }

    pub fn open_threads(&mut self, ids: Vec<i64>) {
        for (number, id) in SLOTS.into_iter().zip(ids) {
            if let Some(t) = self.thread(id) {
                let target = Target {
                    project: t.project,
                    thread: Some(id),
                    parent: None,
                };
                let pane = self.resume(number, target, t.provider.clone());
                if number == 1 {
                    self.active = pane;
                } else {
                    self.add_pane(pane);
                }
            }
        }
    }

    pub fn persist(&mut self) {
        if !self.session.as_ref().is_some_and(|s| s.primary) {
            return;
        }
        let Some(worker) = &self.worker else {
            return;
        };
        if self.pending.layout != RequestState::Idle {
            self.pending.layout = RequestState::Stale;
            return;
        }
        match worker.layout(self.ids()) {
            Ok(()) => self.pending.layout = RequestState::Active,
            Err(error) => self.note = Some(error.to_string()),
        }
    }

    pub fn persisted(&mut self, error: Option<String>, tx: &mut Tx) {
        if std::mem::take(&mut self.pending.layout) == RequestState::Stale {
            self.persist();
        } else if let Some(message) = error {
            self.pending.quit = false;
            self.note = Some(message);
        }
        if self.pending.quit && self.pending.layout == RequestState::Idle {
            tx.quit();
        }
    }

    pub fn split(&mut self, parent: Option<i64>, provider: String, tx: &mut Tx) {
        if self.panel.is_some() {
            return;
        }
        let Some(number) = self.vacancy() else {
            self.note = Some("Close a pane to open another.".into());
            return;
        };
        let target = Target {
            parent,
            ..self.blank_here(self.active.target.project)
        };
        self.close_menus();
        let pane = self.resume(number, target, provider);
        self.mount_split(pane, tx);
    }

    pub fn fresh_side_chat(&mut self, tx: &mut Tx) {
        let Some(number) = self.vacancy() else { return };
        let target = self.blank_here(self.active.target.project);
        self.mount_split(Pane::new(number, target, self.active.provider.clone()), tx);
    }

    /// Puts a thread in an empty pane, or in one that nobody asked to keep.
    /// False when every other pane holds a draft.
    pub fn place_thread(&mut self, target: Target, provider: String, keep: &[i64]) -> bool {
        let idle = |p: &Pane| {
            !p.has_draft()
                && p.target.parent.is_none()
                && p.target.thread.is_none_or(|id| !keep.contains(&id))
        };
        if self.active.target.thread.is_none() && idle(&self.active) {
            let pane = self.resume(self.active.number, target, provider);
            self.replace_pane(pane);
            return true;
        }
        let spare = || self.others.values().find(|p| idle(p)).map(|p| p.number);
        let Some(number) = self.vacancy().or_else(spare) else {
            return false;
        };
        let pane = self.resume(number, target, provider);
        self.add_pane(pane);
        true
    }

    fn mount_split(&mut self, pane: Pane, tx: &mut Tx) {
        let number = pane.number;
        self.add_pane(pane);
        self.expanded = false;
        self.focus_pane(number, tx);
    }
    fn vacancy(&self) -> Option<u8> {
        SLOTS.into_iter().find(|n| self.pane(*n).is_none())
    }

    pub fn launch_agent(&mut self, name: String) {
        if name.is_empty() {
            self.panel = Some(Panel::Settings);
            self.section = crate::settings::Page::Providers;
        } else if self.data.overview.providers.iter().any(|p| p.name == name) {
            self.launch_draft(String::new());
            if self.active.target.thread.is_none()
                && !self.active.has_draft()
                && self.active.target.parent.is_none()
            {
                self.active.provider = name;
            }
        } else {
            self.note = Some("That provider is no longer enabled.".into());
        }
    }

    pub fn launch_draft(&mut self, initial: String) {
        if self.active.target.thread.is_some()
            || self.active.target.parent.is_some()
            || self.active.has_draft()
        {
            let target = self.blank_here(self.active.target.project);
            if let Some(number) = self.vacancy() {
                self.add_pane(Pane::new(number, target, self.data.default_provider()));
                self.expanded = false;
                self.activate(number);
            } else if self.active.target.thread.is_some() && self.drafts.len() < DRAFT_LIMIT {
                self.replace_pane(Pane::new(
                    self.active.number,
                    target,
                    self.data.default_provider(),
                ));
            } else {
                self.note = Some(
                    "All panes contain drafts. Make room before launching another task.".into(),
                );
                return;
            }
        }
        self.active.draft = TextEdit::new(initial);
    }

    pub fn close_pane(&mut self, number: u8, tx: &mut Tx) {
        if self.others.is_empty() || self.panel.is_some() {
            return;
        }
        if self.pane(number).is_some_and(Pane::has_draft) && self.drafts.len() >= DRAFT_LIMIT {
            self.note = Some("Finish a draft before closing another pane.".into());
            return;
        }
        let closed = if number == self.active.number {
            self.others
                .pop_first()
                .map(|(_, next)| std::mem::replace(&mut self.active, next))
        } else {
            self.others.remove(&number)
        };
        match closed {
            // What was typed waits in the sidebar.
            Some(mut pane) if pane.has_draft() => {
                pane.draft.focused = false;
                self.drafts.push(pane);
            }
            Some(pane) => self.discard_left(&pane),
            None => (),
        }
        self.expanded = false;
        self.persist();
        self.refresh();
        self.focus_editor(tx);
    }

    fn resume(&mut self, number: u8, target: Target, provider: String) -> Pane {
        let Some(index) = self.drafts.iter().position(|p| p.matches(number, target)) else {
            return Pane::new(number, target, provider);
        };
        let mut pane = self.drafts.swap_remove(index);
        pane.number = number;
        pane
    }

    /// Brings a draft left behind back to the pane being used.
    pub fn open_draft(&mut self, at: usize, tx: &mut Tx) {
        if at >= self.drafts.len() || self.form_open() {
            return;
        }
        self.panel = None;
        let mut pane = self.drafts.remove(at);
        pane.number = self.active.number;
        self.replace_pane(pane);
        self.refresh();
        self.focus_editor(tx);
    }

    pub fn drop_draft(&mut self, at: usize) {
        if at < self.drafts.len() {
            self.drafts.remove(at);
            self.persist();
        }
    }

    fn replace_pane(&mut self, next: Pane) {
        let mut old = std::mem::replace(&mut self.active, next);
        if old.has_draft() {
            old.draft.focused = false;
            self.drafts.push(old);
        } else {
            self.discard_left(&old);
        }
        self.track_threads();
        self.persist();
    }

    pub fn select(&mut self, target: Target, tx: &mut Tx) {
        if self.form_open() {
            return;
        }
        self.panel = None;
        if let Some(id) = target.thread {
            let existing = self
                .panes()
                .find(|p| p.target.thread == Some(id))
                .map(|p| p.number);
            if let Some(number) = existing {
                self.focus_pane(number, tx);
                return;
            }
        }
        if self.active.target != target {
            let slot = self.active.number;
            if self.active.has_draft()
                && self.drafts.len() >= DRAFT_LIMIT
                && !self.drafts.iter().any(|p| p.matches(slot, target))
            {
                self.note = Some("Finish a draft before opening another thread.".into());
                return;
            }
            let provider = target
                .thread
                .and_then(|id| self.thread(id))
                .map_or_else(|| self.data.default_provider(), |t| t.provider.clone());
            let pane = self.resume(slot, target, provider);
            self.replace_pane(pane);
            self.refresh();
        }
        self.focus_editor(tx);
    }

    pub fn choose(&mut self, provider: String, tx: &mut Tx) {
        self.panel = None;
        if self.active.target.thread.is_none() {
            self.active.provider = provider;
        }
        self.focus_editor(tx);
    }

    pub fn open_child(&mut self, thread: omarchycode::Thread, tx: &mut Tx) {
        let target = Target {
            project: thread.project,
            thread: Some(thread.id),
            parent: None,
        };
        let Some(number) = self.vacancy() else {
            self.select(target, tx);
            return;
        };
        self.add_pane(Pane::new(number, target, thread.provider));
        self.expanded = false;
        self.focus_pane(number, tx);
        self.track_threads();
        self.persist();
    }

    pub fn use_reply(&mut self, project: i64, reply: &omarchycode::ChildReply, tx: &mut Tx) {
        let target = Target {
            project,
            thread: Some(reply.parent),
            parent: None,
        };
        self.select(target, tx);
        if self.active.target != target {
            return;
        }
        let draft = &self.active.draft.text;
        let gap = if draft.is_empty() { "" } else { "\n\n" };
        let addition = format!(
            "{gap}Reply from {} (thread {})\n{}",
            reply.provider, reply.child, reply.text
        );
        if draft.len().saturating_add(addition.len()) > omarchycode::MAX_PROMPT_BYTES {
            self.note = Some(
                "The reply is too long to add to this draft. Copy a selection instead.".into(),
            );
            return;
        }
        let end = self.active.draft.text.len();
        self.active.draft.set_caret(end);
        self.active.draft.insert(&addition);
        self.draft_changed(tx);
        self.focus_editor(tx);
    }
}
