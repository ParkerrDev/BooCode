use crate::{Studio, Target};
use rune::{TextEdit, Tx};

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

    pub fn activate(&mut self, number: u8) {
        if self.pending.write || self.form_open() {
            return;
        }
        if let Some(pane) = self.others.remove(&number) {
            let mut old = std::mem::replace(&mut self.active, pane);
            old.draft.focused = false;
            self.others.insert(old.number, old);
        }
    }

    pub fn focus_pane(&mut self, number: u8, tx: &mut Tx) {
        self.activate(number);
        self.active.draft.focused = true;
        tx.focus(self.active.prompt(), false);
    }

    pub fn ids(&self) -> Vec<i64> {
        (1..=4)
            .filter_map(|n| self.pane(n)?.target.thread)
            .collect()
    }

    pub fn restore(&mut self) {
        let Some(store) = &self.store else { return };
        if !self.active.draft.text.is_empty() {
            return;
        }
        match store.layout() {
            Ok(ids) => {
                for (number, id) in (1..=4).zip(ids) {
                    if let Some(t) = self.thread(id) {
                        let target = Target {
                            project: t.project,
                            thread: Some(id),
                            parent: None,
                        };
                        let mut pane = Pane::new(number, target, t.provider.clone());
                        if number == 1 {
                            pane.draft.focused = true;
                            self.active = pane;
                        } else {
                            self.others.insert(number, pane);
                        }
                    }
                }
            }
            Err(e) => self.note = Some(e.to_string()),
        }
    }

    pub fn persist(&mut self) {
        let Some(worker) = &self.worker else { return };
        let ids = self.ids();
        if self.saving {
            self.queued = Some(ids);
        } else {
            match worker.layout(ids) {
                Ok(()) => self.saving = true,
                Err(e) => self.note = Some(e.to_string()),
            }
        }
    }

    pub fn split(&mut self, parent: Option<i64>, provider: String, tx: &mut Tx) {
        if self.panel.is_some() {
            return;
        }
        let Some(number) = (1..=4).find(|n| self.pane(*n).is_none()) else {
            self.note = Some("Close a pane to open another.".into());
            return;
        };
        let target = Target {
            parent,
            ..Target::blank(self.active.target.project)
        };
        self.others
            .insert(number, Pane::new(number, target, provider));
        self.expanded = false;
        self.focus_pane(number, tx);
    }

    pub fn close_pane(&mut self, number: u8, tx: &mut Tx) {
        if self.others.is_empty() {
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
        tx.focus(self.active.prompt(), false);
    }

    pub fn select(&mut self, target: Target, tx: &mut Tx) {
        if self.form_open() {
            return;
        }
        self.panel = None;
        if let Some(id) = target.thread {
            let existing = self
                .others
                .values()
                .find(|p| p.target.thread == Some(id))
                .map(|p| p.number);
            if let Some(number) = existing {
                self.focus_pane(number, tx);
                return;
            }
        }
        if self.active.target != target {
            let slot = self.active.number;
            let key = |t: Target| (t, if t.thread.is_some() { 0 } else { slot });
            if !self.active.draft.text.is_empty() {
                if self.drafts.len() >= 64 && !self.drafts.contains_key(&key(target)) {
                    self.note = Some("Finish a draft before opening another thread.".into());
                    return;
                }
                self.drafts.insert(
                    key(self.active.target),
                    (
                        std::mem::take(&mut self.active.draft),
                        self.active.provider.clone(),
                    ),
                );
            }
            let (draft, provider) = self.drafts.remove(&key(target)).unwrap_or_else(|| {
                let provider = target
                    .thread
                    .and_then(|id| self.thread(id))
                    .map_or_else(|| self.data.default_provider(), |t| t.provider.clone());
                (TextEdit::default(), provider)
            });
            self.active = Pane {
                number: slot,
                target,
                draft,
                provider,
            };
            let ids = self.ids();
            self.pages.retain(|id, _| ids.contains(id));
            self.persist();
        }
        self.refresh();
        tx.focus(self.active.prompt(), false);
        tx.scroll_to_bottom_instant(format!("pane-{}/conversation", self.active.number));
    }

    pub fn choose(&mut self, provider: String, tx: &mut Tx) {
        let delegate = self.panel == Some(crate::Panel::Delegate);
        self.panel = None;
        if delegate {
            self.split(self.active.target.thread, provider, tx);
        } else if self.active.target.thread.is_none() {
            self.active.provider = provider;
            tx.focus(self.active.prompt(), false);
        }
    }
}
