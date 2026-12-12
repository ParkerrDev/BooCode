use crate::{
    Action, Change, Done, Panel, Studio, Target,
    controls::{CAPTION, Icon, LABEL, button, named, scroll},
};
use rune::{El, TextEdit, Tx, col, row, text};

impl Studio {
    pub fn load_tree(&mut self, after: i64) {
        if let Some(thread) = self.active.target.thread {
            self.write(Change::Tree(thread, after));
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
            self.editing.text.clone(),
            resend,
        ));
    }

    pub fn open_branch(
        &mut self,
        thread: omarchycode::Thread,
        prompt: Option<String>,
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
        if let Some(prompt) = prompt {
            self.active.draft = TextEdit::new(prompt.clone());
            self.changed(Done::Start(id, prompt), tx);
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
                        .color(if current { c.accent } else { c.text })
                        .truncate(),
                )
                .child(text(origin).font(CAPTION).color(c.muted).truncate()),
        )
    }

    pub fn tree_view(&self) -> El {
        let c = self.data.colors;
        let mut list = scroll("tree-list").gap(8.);
        if self.pending.write {
            return list.child(text("Loading branches…").font(LABEL).color(c.muted));
        }
        if self.tree.is_empty() {
            return list
                .child(text("No more branches.").font(LABEL).color(c.muted))
                .child(named(
                    "tree-start",
                    "First page",
                    Icon::Back,
                    c,
                    Action::TreePage(0),
                ));
        }
        for branch in &self.tree {
            list = list.child(self.branch_row(branch));
        }
        if self.tree.first().is_some_and(|b| b.origin.is_some()) {
            list = list.child(named(
                "tree-start",
                "First page",
                Icon::Back,
                c,
                Action::TreePage(0),
            ));
        }
        if self.tree.len() == 100
            && let Some(last) = self.tree.last()
        {
            list = list.child(named(
                "tree-more",
                "More branches",
                Icon::Down,
                c,
                Action::TreePage(last.thread),
            ));
        }
        list
    }
}
