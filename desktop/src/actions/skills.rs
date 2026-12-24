use super::Use;
use crate::{
    Action, Event, Panel, Studio,
    controls::{BODY, CAPTION, Icon, LABEL, TITLE, button, primary, scroll, small},
};
use omarchycode::skills::{Op, Page, Review, Skill, Source};
use rune::{El, Tx, col, row, text};

#[derive(Default)]
pub(crate) struct PanelState {
    page: Option<Page>,
    pub(super) undo: Option<u64>,
    waiting: Option<&'static str>,
    error: Option<String>,
}

pub(crate) struct Loaded {
    generation: u64,
    thread: i64,
    before: String,
    result: Result<Page, String>,
}

fn invoke(op: Op) -> Action {
    Action::Use(Use::Skill(op))
}

impl Studio {
    /// Opens on what this project already taught. A conversation is needed to
    /// teach more, so without one the page only says that.
    pub(crate) fn load_skills(&mut self) {
        self.aim_library();
        self.library.skills = Some(PanelState::default());
        self.library.loading = false;
        self.request_skill(&Op::Status);
    }

    pub(crate) fn leave_skills(&mut self, tx: &mut Tx) {
        self.library.skills = None;
        self.show(Panel::Settings, tx);
        self.set_section(crate::settings::Page::Skills);
    }

    pub(super) fn use_skill(&mut self, op: &Use) {
        match op {
            Use::Skill(op) => self.request_skill(op),
            Use::ConfirmSkill(revision) => {
                if let Some(state) = &mut self.library.skills {
                    state.undo = Some(*revision);
                }
            }
            _ => (),
        }
    }

    fn skill_button(&self, key: impl Into<String>, label: &'static str, action: Action) -> El {
        let c = self.data.colors;
        button(key, label, c, action).child(text(label).font(LABEL).color(c.text))
    }

    pub(super) fn request_skill(&mut self, op: &Op) {
        let Some(thread) = self.library.thread else {
            return;
        };
        if self.active.target.thread != Some(thread)
            || self.library.loading
            || self
                .library
                .skills
                .as_ref()
                .is_some_and(|s| s.waiting.is_some())
        {
            return;
        }
        let Some(worker) = &self.worker else { return };
        if self.busy() {
            self.note = Some("Wait for this conversation to finish.".into());
            return;
        }
        let state = self.library.skills.get_or_insert_with(PanelState::default);
        state.waiting = Some(match op {
            Op::Propose(..) => "Writing a proposal with the local model…",
            Op::Status => "Reading project skills…",
            Op::Use(..) => "Checking the current revision…",
            _ => "Updating project skills…",
        });
        state.error = None;
        state.undo = None;
        let op = op.clone();
        let generation = self.library.generation.saturating_add(1);
        self.library.generation = generation;
        let before = self.active.draft.text.clone();
        let job = worker.task(move |store| {
            let result = store
                .project_skills(thread, &op, true)
                .map_err(|e| e.to_string());
            Event::Skills(Box::new(Loaded {
                generation,
                thread,
                before,
                result,
            }))
        });
        if let Err(e) = job {
            state.error = Some(e.to_string());
            state.waiting = None;
        }
    }

    pub(crate) fn skills_loaded(&mut self, loaded: Loaded, tx: &mut Tx) {
        // The conversation shows what changed, even with this panel closed.
        self.refresh();
        if self.panel != Some(Panel::Skills)
            || self.library.generation != loaded.generation
            || self.active.target.thread != Some(loaded.thread)
        {
            return;
        }
        let Some(state) = &mut self.library.skills else {
            return;
        };
        state.waiting = None;
        let page = match loaded.result {
            Err(error) => {
                state.error = Some(error);
                return;
            }
            Ok(page) if page.root == self.library.root => page,
            Ok(_) => {
                state.error = Some("Project changed. Open this page again.".into());
                return;
            }
        };
        let Some(prefix) = &page.draft else {
            state.page = Some(page);
            return;
        };
        let current = &self.active.draft.text;
        if current != &loaded.before
            || self.busy()
            || omarchycode::local_prompt(current)
            || prefix.len().saturating_add(current.len()) > omarchycode::MAX_PROMPT_BYTES
        {
            self.note = Some("Check the current draft before adding this skill.".into());
            return;
        }
        let draft = &mut self.active.draft;
        draft.set_selection(0, 0);
        draft.insert(prefix);
        let end = draft.text.len();
        draft.set_selection(end, end);
        self.library.skills = None;
        self.dismiss(tx);
    }

    pub(crate) fn skills_view(&self, width: f32, frame: crate::frame::Frame) -> El {
        let none = PanelState::default();
        let state = self.library.skills.as_ref().unwrap_or(&none);
        let bar = self.skill_header(state, frame);
        self.skill_content(state, width, bar)
    }

    fn skill_header(&self, state: &PanelState, frame: crate::frame::Frame) -> El {
        let c = self.data.colors;
        frame
            .band(row())
            .pr(frame.trailing)
            .center_y()
            .gap(8.)
            .child(small(
                "skills-back",
                "Back to Settings",
                Icon::Back,
                c,
                Action::Dismiss,
            ))
            .child(text("Learned in this project").font(TITLE).color(c.text))
            .child(
                text(self.library.root.clone())
                    .font(LABEL)
                    .color(c.muted)
                    .grow(1.)
                    .min_w(0.)
                    .truncate(),
            )
            .child(
                small(
                    "skills-refresh",
                    "Refresh skills",
                    Icon::Refresh,
                    c,
                    invoke(Op::Status),
                )
                .disabled(state.waiting.is_some()),
            )
    }

    fn skill_content(&self, state: &PanelState, width: f32, bar: El) -> El {
        let c = self.data.colors;
        let page = col()
            .w_full()
            .max_w(920.)
            .grow(1.)
            .min_h(0.)
            .gap(12.)
            .padding(if width < 760. { 16. } else { 28. })
            .child(bar);
        if let Some(info) = state.waiting {
            return page.child(text(info).font(BODY).color(c.muted));
        }
        let mut list = scroll("skill-list").gap(16.);
        if let Some(error) = &state.error {
            list = list.child(text(error.clone()).font(LABEL).color(c.error).wrap());
        }
        let Some(book) = &state.page else {
            return page.child(list);
        };
        if book.notice != "Project skills" {
            list = list.child(text(book.notice.clone()).font(LABEL).color(c.signal).wrap());
        }
        if let Some(review) = &book.pending {
            list = list.child(self.skill_review(review));
        }
        if let Some(sample) = &book.source {
            list = list.child(self.skill_example(sample, book.pending.is_none()));
        } else {
            list = list.child(
                text("To teach a skill, finish a short conversation turn without files or quotes.")
                    .font(LABEL)
                    .color(c.muted)
                    .wrap(),
            );
        }
        let example = book
            .source
            .as_ref()
            .filter(|_| book.pending.is_none())
            .map(|s| s.reply);
        for skill in book.active.iter().take(8) {
            list = list.child(self.skill_entry(skill, example, state.undo == Some(skill.revision)));
        }
        page.child(list)
    }

    fn skill_example(&self, source: &Source, ready: bool) -> El {
        let c = self.data.colors;
        let block = col()
            .gap(7.)
            .min_w(0.)
            .child(text("Latest exchange").font(TITLE).color(c.text))
            .child(
                text(source.prompt.clone())
                    .font(LABEL)
                    .color(c.muted)
                    .wrap(),
            )
            .child(
                text(source.answer.trim().to_owned())
                    .font(BODY)
                    .color(c.text)
                    .wrap(),
            );
        if !ready {
            return block;
        }
        block.child(text("Only this exchange and any skill you choose go to the local model. Review the result before saving.")
            .font(CAPTION).color(c.muted).wrap())
            .child(row().child(primary("skill-propose","Suggest a skill",c,invoke(Op::Propose(source.reply,None)))))
    }

    fn skill_review(&self, review: &Review) -> El {
        let c = self.data.colors;
        let change = &review.change;
        let discard = invoke(Op::Discard(review.ticket.clone()));
        let mut buttons = row().center_y().gap(8.);
        let mut block = col().gap(8.).min_w(0.);
        if review.current {
            if let Some(old) = &change.previous {
                block = block
                    .child(
                        text(format!("Current · revision {}", old.revision))
                            .font(LABEL)
                            .color(c.muted),
                    )
                    .child(text(old.content.clone()).font(BODY).color(c.muted).wrap());
                if change.calls > 1 {
                    block = block.child(
                        text("Rebuilt from the latest exchange. Check for missing rules.")
                            .font(LABEL)
                            .color(c.signal)
                            .wrap(),
                    );
                }
            }
            block = block
                .child(
                    text(format!("Proposed · {}", change.name))
                        .font(TITLE)
                        .color(c.signal)
                        .wrap(),
                )
                .child(text(change.content.clone()).font(BODY).color(c.text).wrap())
                .child(
                    text(change.model.clone())
                        .font(CAPTION)
                        .color(c.muted)
                        .truncate(),
                );
            buttons = buttons.child(primary(
                "skill-approve",
                "Save skill",
                c,
                invoke(Op::Approve(review.ticket.clone())),
            ));
        } else {
            block = block.child(
                text("The source or skill changed. Discard this proposal to start again.")
                    .font(LABEL)
                    .color(c.error)
                    .wrap(),
            );
        }
        block.child(buttons.child(self.skill_button("skill-discard", "Discard", discard)))
    }

    fn skill_entry(&self, item: &Skill, reply: Option<i64>, confirm: bool) -> El {
        let c = self.data.colors;
        let rev = item.revision;
        let name = item.name.clone();
        let mut buttons = row().center_y().gap(4.);
        if confirm {
            buttons = buttons
                .child(self.skill_button(
                    format!("skill-revert-{rev}"),
                    "Confirm undo",
                    invoke(Op::Undo(name.clone(), rev)),
                ))
                .child(self.skill_button("skill-cancel", "Cancel", invoke(Op::Status)));
        } else {
            buttons = buttons.child(
                self.skill_button(
                    format!("skill-use-{rev}"),
                    "Add to draft",
                    invoke(Op::Use(name.clone(), rev)),
                )
                .fill(c.tint),
            );
            if let Some(id) = reply {
                buttons = buttons.child(self.skill_button(
                    format!("skill-improve-{rev}"),
                    "Improve",
                    invoke(Op::Propose(id, Some((name.clone(), rev)))),
                ));
            }
            buttons = buttons.child(self.skill_button(
                format!("skill-undo-{rev}"),
                "Undo",
                Action::Use(Use::ConfirmSkill(rev)),
            ));
        }
        col()
            .min_w(0.)
            .gap(7.)
            .pt(10.)
            .child(
                text(format!("{name} · revision {rev}"))
                    .font(TITLE)
                    .color(c.text)
                    .wrap(),
            )
            .child(text(item.content.clone()).font(BODY).color(c.muted).wrap())
            .child(buttons)
    }
}
