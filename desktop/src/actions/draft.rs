use super::{Use, description};
use crate::{
    Action, Change, Pane, PaneAction, Panel, Studio,
    controls::{CAPTION, Icon, LABEL, button, primary},
    worker::Submission,
};
use omarchycode::ActionMatch;
use rune::{El, TextEdit, Tx, col, row, text};

impl Studio {
    fn draft_action(&self) -> Option<ActionMatch> {
        let pane = &self.active;
        if pane.organizing()
            || !pane.files.is_empty()
            || !pane.quotes.is_empty()
            || !pane.queue.is_empty()
            || self.busy()
        {
            return None;
        }
        ActionMatch::parse(&pane.draft.text)
    }

    pub fn action_hint(&self, pane: &Pane, card: El) -> El {
        if pane.number != self.active.number || self.panel.is_some() {
            return card;
        }
        let Some(intent) = self.draft_action() else {
            return card;
        };
        let c = self.data.colors;
        let review = button(
            format!("pane-{}/review-action", pane.number),
            "Check for a verified local Action",
            c,
            Action::InPane(pane.number, PaneAction::Show(Panel::Actions)),
        )
        .w_full()
        .fill(c.tint)
        .h(30.)
        .child(Icon::Actions.draw(15., c.signal))
        .child(
            text(description(&intent.action).0)
                .font(LABEL)
                .color(c.text)
                .grow(1.)
                .min_w(0.)
                .shrink()
                .truncate(),
        )
        .child(text("Review Action").font(CAPTION).color(c.signal))
        .child(Icon::Chevron.draw(13., c.muted));
        card.child(review)
    }

    pub(super) fn prefill_action(&mut self) {
        if !self.name.text.is_empty() {
            return;
        }
        let Some(intent) = self.draft_action() else {
            return;
        };
        let Some(path) = intent.inputs.first() else {
            return;
        };
        self.name = TextEdit::new(path.clone());
        self.library.selected = Some(intent.action);
        if let [_, kind, value] = intent.inputs.as_slice() {
            let field = if kind == "and" {
                &mut self.library.second
            } else {
                &mut self.library.word
            };
            *field = TextEdit::new(value.clone());
        }
    }

    pub(super) fn missing_action_hint(&self, page: El) -> El {
        let Some(intent) = self.draft_action() else {
            return page;
        };
        if self.library.log.actions.iter().take(4096).any(|row| {
            row.action == intent.action && matches!(row.status.as_str(), "active" | "optimized")
        }) {
            return page;
        }
        let label = description(&intent.action).0;
        page.child(
            text(format!(
                "{label} needs distinct examples that agree on one rule. Your draft is still here."
            ))
            .font(LABEL)
            .color(self.data.colors.muted)
            .wrap(),
        )
    }

    pub(super) fn matches_draft(&self, request: &str) -> bool {
        !request.is_empty()
            && self
                .draft_action()
                .is_some_and(|draft| draft.request == request)
    }

    fn failed_attempts(&self, request: &str, revision: u64) -> u8 {
        if self.library.thread != self.active.target.thread {
            return 0;
        }
        self.library
            .failures
            .attempts(&self.library.root, &self.active.provider, revision, request)
    }

    pub(super) fn repair_controls(
        &self,
        item: &omarchycode::ActionRevision,
        prompt: &str,
    ) -> Option<El> {
        let revision = item.revision;
        let draft = self.draft_action();
        if let Some(intent) = &draft
            && intent.action == item.action
            && intent.request != prompt
            && self.failed_attempts(&intent.request, revision) > 0
        {
            return Some(self.correction_button(prompt, revision));
        }
        let c = self.data.colors;
        let failed = self.failed_attempts(prompt, revision);
        if failed == 0 || (self.active.has_draft() && !self.matches_draft(prompt)) {
            return None;
        }
        let warning = if failed == 1 {
            "Last run failed. Check the file inputs.".to_owned()
        } else {
            format!("{failed} failed attempts. Check the file inputs.")
        };
        Some(
            col()
                .gap(8.)
                .child(
                    text(warning)
                        .key("failed-inputs")
                        .font(LABEL)
                        .color(c.error)
                        .wrap(),
                )
                .child(
                    primary(
                        "retry-reviewed",
                        "Retry locally",
                        c,
                        Action::Use(Use::Reviewed(prompt.to_owned(), revision)),
                    )
                    .disabled(self.busy()),
                ),
        )
    }

    fn correction_button(&self, prompt: &str, revision: u64) -> El {
        let c = self.data.colors;
        col()
            .gap(6.)
            .child(text(prompt.to_owned()).font(LABEL).color(c.text).wrap())
            .child(primary(
                "correct-inputs",
                "Update draft",
                c,
                Action::Use(Use::Correct(
                    self.active.draft.text.clone(),
                    prompt.to_owned(),
                    revision,
                )),
            ))
            .child(
                text("Review the change before running.")
                    .font(CAPTION)
                    .color(c.muted),
            )
    }

    pub(super) fn correct_draft(&mut self, before: &str, after: &str, revision: u64) {
        let (Some(old), Some(new)) = (self.draft_action(), ActionMatch::parse(after)) else {
            return;
        };
        if self.active.draft.text != before
            || old.action != new.action
            || self.failed_attempts(&old.request, revision) == 0
            || self.library.loading
            || self.library.error.is_some()
            || !self.library.log.actions.iter().take(4096).any(|row| {
                row.revision == revision
                    && row.action == old.action
                    && matches!(row.status.as_str(), "active" | "optimized")
            })
        {
            return;
        }
        let draft = &mut self.active.draft;
        draft.set_selection(0, draft.text.len());
        draft.insert(after);
    }

    pub(super) fn reviewed_button(&self, prompt: String, revision: u64) -> El {
        let c = self.data.colors;
        row()
            .center_y()
            .flex_wrap()
            .gap(8.)
            .child(primary(
                "run-reviewed",
                "Run locally",
                c,
                Action::Use(Use::Reviewed(prompt, revision)),
            ))
            .child(text("No model call").font(CAPTION).color(c.muted))
    }

    pub(super) fn run_from_draft(&mut self, prompt: &str, revision: u64, tx: &mut Tx) {
        if self.pending.write
            || self.pending.quit
            || self.jobs.len() >= 16
            || prompt.is_empty()
            || self.busy()
            || (self.active.has_draft() && !self.matches_draft(prompt))
            || self.library.loading
            || self.library.error.is_some()
        {
            self.note = Some("Check the draft and wait for an idle pane.".into());
            return;
        }
        let pane = &self.active;
        let text = if pane.has_draft() {
            pane.draft.text.clone()
        } else {
            prompt.to_owned()
        };
        let mut input = Submission::new(pane, text);
        input.reviewed = Some(omarchycode::CountReview {
            root: self.library.root.clone(),
            provider: pane.provider.clone(),
            revision,
        });
        let start = Change::Start(pane.target, pane.provider.clone(), input);
        self.dismiss(tx);
        self.write(start);
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::revision;
    use crate::{check::click, tests::workspace};
    use anyhow::Result;

    #[test]
    fn natural_question_previews_the_matching_action_with_both_inputs() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut rt = workspace(&dir, 2)?;
        click(&mut rt, "pane-1/prompt")?;
        let text = "Total words in intro.md and notes.md?";
        rt.paste(text);
        rt.frame(0.);
        assert!(rt.find("pane-2/review-action").is_none());
        click(&mut rt, "pane-1/review-action")?;
        rt.update(|s, tx| {
            s.library.log.actions = vec![
                revision("count-lines", 11),
                revision("count-total-words", 21),
            ];
            tx.settle();
        });
        rt.frame(0.);
        assert_eq!(
            rt.state.library.selected.as_deref(),
            Some("count-total-words")
        );
        assert_eq!(rt.state.name.text, "intro.md");
        assert_eq!(rt.state.library.second.text, "notes.md");
        assert!(rt.find("run-reviewed").is_some());
        click(&mut rt, "second-file")?;
        rt.paste("x");
        rt.frame(0.);
        assert!(rt.find("run-reviewed").is_none());
        click(&mut rt, "close-panel")?;
        assert_eq!(rt.state.panel, None);
        assert_eq!(rt.state.active.draft.text, text);
        assert!(rt.state.jobs.is_empty());
        Ok(())
    }

    #[test]
    fn naming_review_preserves_the_phrase_and_requires_an_explicit_run() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut rt = workspace(&dir, 1)?;
        click(&mut rt, "pane-1/prompt")?;
        let text = "Suggest a branch name for `Fix API v2`";
        rt.paste(text);
        rt.frame(0.);
        click(&mut rt, "pane-1/review-action")?;
        rt.update(|s, tx| {
            let mut row = revision("name-branch", 1_000_000_000_005);
            row.format = Some("New project → fix/new-project".into());
            assert_eq!(row.label(), "n6");
            s.library.log.actions = vec![row];
            tx.settle();
        });
        rt.frame(0.);
        assert_eq!(rt.state.library.selected.as_deref(), Some("name-branch"));
        assert_eq!(rt.state.name.text, "Fix API v2");
        assert!(rt.find("run-reviewed").is_some());
        click(&mut rt, "close-panel")?;
        assert_eq!(rt.state.active.draft.text, text);
        assert!(rt.state.jobs.is_empty());
        Ok(())
    }

    #[test]
    fn no_local_shortcut_for_a_distinct_count_or_an_attachment() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut rt = workspace(&dir, 1)?;
        rt.paste("Count unique words in intro.md");
        rt.frame(0.);
        assert!(rt.find("pane-1/review-action").is_none());
        let file = dir.path().join("another.md");
        std::fs::write(&file, "private")?;
        let snapshot = omarchycode::Store::at(dir.path())?.stage_file(&file)?;
        rt.update(|s, tx| {
            s.active.draft = rune::TextEdit::new("Count words in intro.md");
            s.active.files.push(snapshot.clone());
            tx.settle();
        });
        rt.frame(0.);
        assert!(rt.find("pane-1/review-action").is_none());
        Ok(())
    }
}
