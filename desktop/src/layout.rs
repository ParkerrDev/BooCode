use crate::{Panel, RequestState, Studio, Target};
use rune::{TextEdit, Tx};

#[derive(Clone, Copy)]
pub enum PaneAction {
    Show(Panel),
    Zoom,
    InsertPath,
    Send,
    Stop,
}

pub const SLOTS: [u8; 4] = [1, 2, 3, 4];
pub const DRAFT_LIMIT: usize = 64;

pub struct Pane {
    pub number: u8,
    pub target: Target,
    pub provider: String,
    pub draft: TextEdit,
}

impl Pane {
    pub fn new(number: u8, target: Target, provider: String) -> Self {
        Self {
            number,
            target,
            provider,
            draft: TextEdit::default(),
        }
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
    pub fn panes(&self) -> impl Iterator<Item = &Pane> {
        SLOTS.into_iter().filter_map(|number| self.pane(number))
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
            PaneAction::Zoom => self.zoom(tx),
            PaneAction::InsertPath => self.choose_path(tx),
            PaneAction::Send => self.submit(),
            PaneAction::Stop => {
                if let Some(job) = self.active.target.thread.and_then(|id| self.jobs.get(&id)) {
                    job.stop();
                }
                self.focus_editor(tx);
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
                    self.others.insert(number, pane);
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
            ..Target::blank(self.active.target.project)
        };
        let pane = self.resume(number, target, provider);
        self.others.insert(number, pane);
        self.expanded = false;
        self.focus_pane(number, tx);
    }
    fn vacancy(&self) -> Option<u8> {
        SLOTS.into_iter().find(|n| self.pane(*n).is_none())
    }

    pub fn launch_draft(&mut self, initial: String) {
        if self.active.target.thread.is_some()
            || self.active.target.parent.is_some()
            || !self.active.draft.text.is_empty()
        {
            let target = Target::blank(self.active.target.project);
            if let Some(number) = self.vacancy() {
                self.others.insert(
                    number,
                    Pane::new(number, target, self.data.default_provider()),
                );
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
        if self.pane(number).is_some_and(|p| !p.draft.text.is_empty()) {
            self.note = Some("This pane has an unsent draft. Clear it or send it first.".into());
            return;
        }
        if number == self.active.number {
            if let Some((_, next)) = self.others.pop_first() {
                self.active = next;
            }
        } else {
            self.others.remove(&number);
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

    fn replace_pane(&mut self, next: Pane) {
        let mut old = std::mem::replace(&mut self.active, next);
        if !old.draft.text.is_empty() {
            old.draft.focused = false;
            self.drafts.push(old);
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
            if !self.active.draft.text.is_empty()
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
        if self.panel == Some(Panel::Delegate) {
            if let Some(parent) = self.active.target.thread
                && self.space()
            {
                let branch = self.field.text.trim();
                let options = omarchycode::Delegation {
                    task_only: self.task_only,
                    worktree: (!branch.is_empty()).then(|| branch.to_owned()),
                };
                self.write(crate::Change::Delegate(parent, provider, options));
            } else {
                self.note = Some("Open a thread and leave one pane free.".into());
            }
            return;
        }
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
        self.others
            .insert(number, Pane::new(number, target, thread.provider));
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
        let content = format!(
            "{draft}{gap}Reply from {} (thread {})\n{}",
            reply.provider, reply.child, reply.text
        );
        if content.len() > omarchycode::MAX_PROMPT_BYTES {
            self.note = Some(
                "The reply is too long to add to this draft. Copy a selection instead.".into(),
            );
            return;
        }
        self.active.draft = TextEdit::new(content);
        self.focus_editor(tx);
    }
}
