use crate::{
    Action, Change, Panel, Studio, Target,
    controls::{CAPTION, Icon, LABEL, button, named, scroll},
};
use rune::{El, Tx, col, row, text};

/// Name the turn that wrote an imported plan and, when a later turn updated it, that turn too.
pub fn turn_caption(created: Option<i64>, reported: Option<i64>) -> Option<String> {
    match (created, reported) {
        (Some(first), Some(last)) if first != last => {
            Some(format!("Turn {first}, updated in turn {last}"))
        }
        (Some(turn), _) => Some(format!("Turn {turn}")),
        (None, Some(turn)) => Some(format!("Updated in turn {turn}")),
        (None, None) => None,
    }
}

#[derive(Clone, Debug, Default)]
pub struct Tree {
    pub thread: i64,
    branches: Vec<omarchycode::Branch>,
    pub past: Vec<omarchycode::PastWork>,
    before: Option<i64>,
}

impl Tree {
    pub fn read(
        store: &omarchycode::Store,
        thread: i64,
        after: i64,
        before: Option<i64>,
    ) -> omarchycode::Result<Self> {
        let branches = if before.is_some() {
            Vec::new()
        } else {
            store.branches(thread, after)?
        };
        let past = if after > 0 {
            Vec::new()
        } else {
            store.past_work(thread, before)?
        };
        Ok(Self {
            thread,
            branches,
            past,
            before,
        })
    }
}

impl Studio {
    pub fn load_tree(&mut self, after: i64) {
        if let Some(thread) = self.active.target.thread {
            self.write(Change::Tree(thread, after, None));
        }
    }

    pub fn load_past(&mut self, before: i64) {
        if let Some(thread) = self.active.target.thread {
            self.write(Change::Tree(thread, 0, Some(before)));
        }
    }

    pub fn fork(&mut self, resend: bool) {
        let Some(Panel::Edit(id, version)) = self.panel else {
            return;
        };
        if resend && self.jobs.len() >= 16 {
            self.note = Some("Stop a running agent before starting another.".into());
            return;
        }
        self.write(Change::Branch(
            id,
            version,
            Some(self.editing.text.clone()),
            resend,
        ));
    }

    pub fn respond(&mut self, id: i64, version: i64, tx: &mut Tx) {
        let Some(reply) = self
            .active
            .target
            .thread
            .and_then(|key| self.data.histories.get(&key))
            .and_then(|h| {
                h.messages
                    .iter()
                    .find(|m| m.id == id && m.version == version && m.role == "assistant")
            })
        else {
            self.note = Some("The response changed. Reopen the conversation.".into());
            return;
        };
        let mut chars = reply.body.trim().chars();
        let mut excerpt: String = chars.by_ref().take(600).collect();
        if chars.next().is_some() {
            excerpt.push('…');
        }
        let quote = format!("> {}\n\n", excerpt.replace('\n', "\n> "));
        let draft = &mut self.active.draft;
        if quote.len().saturating_add(draft.text.len()) > omarchycode::MAX_PROMPT_BYTES {
            self.note = Some("Shorten the draft before adding a quotation.".into());
            return;
        }
        draft.set_selection(0, 0);
        draft.insert(&quote);
        let end = draft.text.len();
        draft.set_selection(end, end);
        self.draft_changed(tx);
        self.focus_editor(tx);
    }

    pub fn open_branch(
        &mut self,
        thread: omarchycode::Thread,
        start: omarchycode::BranchStart,
        tx: &mut Tx,
    ) {
        let id = thread.id;
        let provider = thread.provider.clone();
        self.open_child(thread, tx);
        if self.active.target.thread != Some(id) {
            self.note = Some(format!(
                "Branch {id} saved. Open it from the sidebar. No prompt sent."
            ));
            return;
        }
        self.active.provider = provider;
        if let Some(prompt) = start.prompt {
            self.active.files = start.files;
            self.active.draft = crate::references::restore(&prompt, self.data.workspace);
            self.write(Change::Start(
                self.active.target,
                self.active.provider.clone(),
                crate::worker::Submission::new(&self.active, prompt),
            ));
        }
    }

    pub fn branch_actions(&self, id: i64) -> El {
        let c = self.data.colors;
        let mut actions = row().flex_wrap().gap(8.).child(named(
            "fork",
            "Save as branch",
            Icon::Branch,
            c,
            Action::Fork(false),
        ));
        let Some(message) = self.message_by_id(id) else {
            return actions;
        };
        let send = if message.role == "user" {
            "Resend on branch"
        } else if message.body == self.editing.text {
            "Regenerate on branch"
        } else {
            return actions;
        };
        actions = actions.child(named("resend", send, Icon::Refresh, c, Action::Fork(true)));
        actions
    }

    fn branch_row(&self, branch: &omarchycode::Branch) -> El {
        let c = self.data.colors;
        let id = branch.thread;
        let current = Some(id) == self.active.target.thread;
        let title = format!("#{id}   {}", branch.title);
        let origin = branch.origin.zip(branch.message).map_or_else(
            || "Original conversation".into(),
            |(from, m)| format!("From #{from}  ·  Message {m}  ·  {}", branch.action),
        );
        let target = Target {
            project: self.active.target.project,
            thread: Some(id),
            parent: None,
        };
        button(
            format!("branch-{id}"),
            title.clone(),
            c,
            Action::Select(target),
        )
        .h(56.)
        .child(Icon::Branch.draw(17., if current { c.accent } else { c.muted }))
        .child(
            col()
                .min_w(0.)
                .grow(1.)
                .gap(5.)
                .child(
                    text(title)
                        .font(LABEL)
                        .color(if current { c.signal } else { c.text })
                        .truncate(),
                )
                .child(text(origin).font(CAPTION).color(c.muted).truncate()),
        )
    }

    fn past_view(&self, mut list: El) -> El {
        let c = self.data.colors;
        if self.tree.past.is_empty() {
            return list;
        }
        list = list.child(
            text("From T3 Code")
                .font(crate::controls::TITLE)
                .color(c.muted)
                .px(9.),
        );
        for record in self.tree.past.iter().take(25) {
            list = list.child(self.past_row(record));
        }
        if self.tree.past.len() == 25
            && let Some(last) = self.tree.past.last()
        {
            list = list.child(named(
                "past-more",
                "More history",
                Icon::Down,
                c,
                Action::PastPage(last.id),
            ));
        }
        list
    }

    fn past_row(&self, entry: &omarchycode::PastWork) -> El {
        let c = self.data.colors;
        let label = match entry.kind.as_str() {
            "plan" => "Plan",
            "parent" => "Parent conversation",
            "agent" => "Agent",
            "session" => "Provider session",
            "run" => "Run",
            "request" => "Waiting request",
            "effect" => "Side effect",
            "goal" => "Goal",
            "background" => "Background task",
            "resume" => "Limit continuation",
            _ => "T3 record",
        };
        let mut meta = format!("{label}  ·  {}", entry.status);
        if let Some(turns) = turn_caption(entry.created_turn, entry.reported_turn) {
            meta.push_str("  ·  ");
            meta.push_str(&turns);
        }
        let key = format!("past-{}", entry.id);
        if let Some(t) = &entry.link {
            let target = Target {
                project: t.project,
                thread: Some(t.id),
                parent: None,
            };
            return button(key, entry.detail.clone(), c, Action::Select(target))
                .h(54.)
                .child(self.provider_mark(&t.provider, 17.))
                .child(
                    col()
                        .grow(1.)
                        .min_w(0.)
                        .gap(5.)
                        .child(
                            text(entry.detail.clone())
                                .font(LABEL)
                                .color(c.text)
                                .truncate(),
                        )
                        .child(text(meta).font(CAPTION).color(c.muted).truncate()),
                )
                .child(Icon::Branch.draw(15., c.muted));
        }
        col()
            .key(key)
            .padding(9.)
            .gap(5.)
            .child(text(meta).font(CAPTION).color(c.muted))
            .child(text(entry.detail.clone()).font(LABEL).color(c.text).wrap())
    }

    pub fn tree_view(&self) -> El {
        let c = self.data.colors;
        let mut list = scroll(format!(
            "tree-list-{}-{}",
            self.tree.thread,
            self.tree.before.unwrap_or_default()
        ))
        .gap(8.);
        if self.pending.write {
            return list.child(text("Loading history…").font(LABEL).color(c.muted));
        }
        list = list.child(
            row()
                .gap(8.)
                .flex_wrap()
                .child(named(
                    "fork-now",
                    "Fork now",
                    Icon::Branch,
                    c,
                    Action::Library(crate::library::Input::Snapshot(None)),
                ))
                .child(named(
                    "merge-now",
                    "Merge with…",
                    Icon::People,
                    c,
                    Action::Show(Panel::Combine),
                )),
        );
        list = list.child(self.history_link());
        let branches = &self.tree.branches;
        if branches.is_empty() && self.tree.past.is_empty() {
            list = list.child(text("No more history.").font(LABEL).color(c.muted));
        }
        for branch in branches {
            list = list.child(self.branch_row(branch));
        }
        if branches.is_empty() || branches.first().is_some_and(|b| b.origin.is_some()) {
            list = list.child(named(
                "tree-start",
                "First page",
                Icon::Back,
                c,
                Action::TreePage(0),
            ));
        }
        if branches.len() == 100
            && let Some(last) = branches.last()
        {
            list = list.child(named(
                "tree-more",
                "More branches",
                Icon::Down,
                c,
                Action::TreePage(last.thread),
            ));
        }
        self.past_view(list)
    }
}

impl Studio {
    /// T3 Code's work log row: a swap icon in a 24 slot, the label, then
    /// the providers at 70% with an arrow between them.
    pub fn handoff_divider(&self, id: i64, from: &str, to: &str) -> El {
        let c = self.data.colors;
        let end = |name: &str| {
            row()
                .center_y()
                .gap(6.)
                .min_w(0.)
                .shrink()
                .child(self.provider_mark(name, 14.))
                .child(text(name.to_owned()).font(LABEL).color(c.text).truncate())
        };
        let detail = row()
            .center_y()
            .gap(6.)
            .min_w(0.)
            .shrink()
            .group_opacity(0.7, 0.7)
            .child(end(from))
            .child(Icon::Forward.draw(12., c.muted))
            .child(end(to));
        row()
            .w_full()
            .max_w(self.column_width())
            .key(format!("handoff-{id}"))
            .center_y()
            .gap(6.)
            .py(2.)
            .min_h(24.)
            .child(row().w(24.).h(24.).center().child(Icon::Swap.draw(16., c.muted)))
            .child(text("Context handoff").font(LABEL).color(c.muted))
            .child(detail)
            .help("The new branch keeps the transcript. Your next send shares recent text with this provider.")
    }
}
