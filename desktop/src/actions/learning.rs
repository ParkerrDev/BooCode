use super::{Response, Use, description};
use crate::{
    Action, Event, Pane, PaneAction, Panel, Studio,
    controls::{CAPTION, Icon, LABEL, TITLE, button, primary, tool},
};
use omarchycode::{ActionMatch, CountLesson, Message, Teach};
use rune::{El, col, row, text};

impl Studio {
    pub fn review_reply(&self, actions: El, pane: &Pane, message: &Message) -> El {
        let Some(history) = pane.target.thread.and_then(|t| self.data.histories.get(&t)) else {
            return actions;
        };
        let [.., prompt, answer] = history.messages.as_slice() else {
            return actions;
        };
        if answer.id != message.id
            || answer.role != "assistant"
            || prompt.role != "user"
            || answer.version != 0
            || prompt.version != 0
            || !prompt.citations.is_empty()
            || !prompt.attachments.is_empty()
            || !ActionMatch::parse(&prompt.body)
                .is_some_and(|item| item.accepts_reply(&answer.body))
        {
            return actions;
        }
        actions.child(tool(
            format!("review-count-{}", answer.id),
            "Review this reply in Actions",
            Icon::Actions,
            self.data.colors,
            Action::InPane(pane.number, PaneAction::Show(Panel::Actions)),
        ))
    }

    pub(super) fn teach_action(&mut self, thread: i64, choice: Teach) {
        if self.library.loading
            || self.active.target.thread != Some(thread)
            || self.library.thread != Some(thread)
            || (self.busy() && choice != Teach::Stop)
        {
            return;
        }
        let Some(lesson) = &self.library.lesson else {
            return;
        };
        if let Teach::Once(message) | Teach::UntilReady(message) | Teach::Restart(message, _) =
            choice
            && lesson.example.as_ref().is_none_or(|e| e.message != message)
        {
            return;
        }
        let Some(worker) = &self.worker else { return };
        self.library.loading = true;
        self.library.lesson_error = None;
        let id = self.library.generation.saturating_add(1);
        self.library.generation = id;
        let job = worker.task(move |store| {
            let result = store
                .teach_count(thread, choice, true)
                .map_err(|e| e.to_string());
            Event::Actions(Box::new(Response::Taught(id, result)))
        });
        if let Err(error) = job {
            self.action_result(Response::Taught(id, Err(error.to_string())));
        }
    }

    pub(super) fn show_lesson(&self, page: El) -> El {
        let Some(lesson) = &self.library.lesson else {
            return page;
        };
        if self.library.loading
            || self.active.target.thread != Some(lesson.thread)
            || self.active.provider != lesson.provider
            || self.library.root != lesson.root
        {
            return page;
        }
        let c = self.data.colors;
        let mut card = col().key("count-review").gap(7.).min_w(0.);
        if let Some(error) = &self.library.lesson_error {
            card = card.child(text(error.clone()).font(LABEL).color(c.error).wrap());
        }
        if let Some(action) = &lesson.learning {
            return page.child(self.learning_status(card, lesson, action));
        }
        if !lesson.notice.is_empty() && (lesson.example.is_none() || lesson.stopped) {
            card = card.child(
                text(lesson.notice.clone())
                    .font(LABEL)
                    .color(c.muted)
                    .wrap(),
            );
        } else if lesson.example.is_none() {
            return page;
        }
        page.child(self.example_buttons(card, lesson))
    }

    fn learning_status(&self, card: El, lesson: &CountLesson, action: &str) -> El {
        let c = self.data.colors;
        let stop = Action::Use(Use::Teach(lesson.thread, Teach::Stop));
        card.child(
            row()
                .center_y()
                .gap(8.)
                .child(Icon::Actions.draw(16., c.signal))
                .child(
                    text(format!("Learning · {}", description(action).0))
                        .font(TITLE)
                        .color(c.text)
                        .grow(1.)
                        .min_w(0.)
                        .truncate(),
                )
                .child(
                    button("stop-learning", "Stop learning", c, stop)
                        .fill(c.tint)
                        .child(text("Stop learning").font(LABEL).color(c.text)),
                ),
        )
        .child(
            text(format!(
                "{} · This conversation only · {} checks left. Try different inputs.",
                lesson.provider, lesson.remaining
            ))
            .font(CAPTION)
            .color(c.muted)
            .wrap(),
        )
    }

    fn example_buttons(&self, card: El, lesson: &CountLesson) -> El {
        let Some(example) = &lesson.example else {
            return card;
        };
        let c = self.data.colors;
        let id = example.message;
        let use_count = |choice| Action::Use(Use::Teach(lesson.thread, choice));
        let unavailable = self.library.error.is_some() || self.busy();
        let once = primary("learn-once", "Learn once", c, use_count(Teach::Once(id)))
            .disabled(unavailable);
        let more = button(
            "learn-until-ready",
            "Learn until ready",
            c,
            use_count(Teach::UntilReady(id)),
        )
        .fill(c.tint)
        .disabled(unavailable)
        .child(text("Learn until ready").font(LABEL).color(c.text));
        let answer = format!("{}  →  {}", example.request, example.answer);
        if let Some(format) = &example.format
            && format.conflict
        {
            let restart = use_count(Teach::Restart(id, format.revision));
            let explanation = format!(
                "This conflicts with the saved rule. Start again with this example? You can undo the change in history.\n{}",
                format.description
            );
            return card
                .child(text(answer).font(TITLE).color(c.text).wrap())
                .child(text(explanation).font(LABEL).color(c.muted).wrap())
                .child(
                    button("restart-format", "Start a new rule", c, restart)
                        .fill(c.tint)
                        .disabled(unavailable)
                        .child(text("Start a new rule").font(LABEL).color(c.text)),
                );
        }
        let check = example.format.as_ref().map_or_else(
            || format!("Verify {}’s answer against local files.", lesson.provider),
            |rule| {
                format!(
                    "{}\nOnly the text changes. Two distinct examples must agree on one format.",
                    rule.description
                )
            },
        );
        let detail = format!(
            "{check} Learn until ready checks up to 8 more matching replies in this conversation."
        );
        card.child(text(answer).font(TITLE).color(c.text).wrap())
            .child(text(detail).font(LABEL).color(c.muted).wrap())
            .child(row().flex_wrap().gap(8.).child(once).child(more))
    }
}

#[cfg(test)]
mod tests {
    use crate::check::{click, open};
    use anyhow::{Context, Result};
    use omarchycode::Store;
    use std::sync::atomic::AtomicBool;

    #[test]
    fn a_conflict_offers_only_explicit_replacement() -> Result<()> {
        let dir = tempfile::tempdir()?;
        std::fs::write(
            dir.path().join("providers.json"),
            r#"[{"name":"Demo","command":"/bin/echo","args":["red_car.md"]}]"#,
        )?;
        let store = Store::at(dir.path())?;
        let thread = store.thread(1, "Demo", None)?;
        store.save_layout(&[thread])?;
        store.run(thread, "filename: Red Car", &AtomicBool::new(false), |_| {})?;
        let mut lesson = store.count_lesson(thread)?;
        let example = lesson.example.as_mut().context("name review")?;
        let id = example.message;
        let format = example.format.as_mut().context("format")?;
        format.conflict = true;
        format.revision = 1_000_000_000_001;
        let mut rt = open(&dir, (1024., 780.))?;
        click(&mut rt, &format!("review-count-{id}"))?;
        rt.update(move |s, tx| {
            s.library.lesson = Some(lesson);
            tx.settle();
        });
        rt.frame(0.);
        assert!(rt.find("restart-format").is_some());
        assert!(rt.find("learn-once").is_none());
        assert!(rt.find("learn-until-ready").is_none());
        rt.update(|s, tx| s.act(crate::Action::Dismiss, tx));
        assert!(rt.state.jobs.is_empty());
        assert!(store.count_lesson(thread)?.learning.is_none());
        Ok(())
    }

    #[test]
    fn review_reply_keeps_the_draft_local_and_never_teaches_on_open() -> Result<()> {
        let dir = tempfile::tempdir()?;
        std::fs::write(
            dir.path().join("providers.json"),
            r#"[{"name":"Demo","command":"/bin/echo","args":["3"]}]"#,
        )?;
        let store = Store::at(dir.path())?;
        let thread = store.thread(1, "Demo", None)?;
        store.save_layout(&[thread])?;
        store.run(
            thread,
            "How many lines are in a.txt?",
            &AtomicBool::new(false),
            |_| {},
        )?;
        let lesson = store.count_lesson(thread)?;
        let id = lesson.example.as_ref().context("count review")?.message;
        let mut rt = open(&dir, (1024., 780.))?;
        click(&mut rt, "pane-1/prompt")?;
        rt.paste("Keep this draft");
        rt.frame(0.);
        click(&mut rt, &format!("review-count-{id}"))?;
        rt.update(move |s, tx| {
            s.library.lesson = Some(lesson);
            tx.settle();
        });
        rt.frame(0.);
        assert!(rt.find("learn-once").is_some());
        assert!(rt.find("learn-until-ready").is_some());
        assert!(rt.find("stop-learning").is_none());
        rt.update(|s, tx| s.act(crate::Action::Dismiss, tx));
        assert!(rt.state.jobs.is_empty());
        assert_eq!(rt.state.active.draft.text, "Keep this draft");
        assert!(store.count_lesson(thread)?.learning.is_none());
        Ok(())
    }
}
