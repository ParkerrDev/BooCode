mod draft;
mod learning;
pub(crate) mod skills;
use crate::{
    Action, Event, Studio,
    controls::{BODY, CAPTION, Icon, LABEL, TITLE, button, scroll, small},
};
use omarchycode::{ActionLog, ActionRevision, CountLesson, Teach};
use rune::{El, TextEdit, TextStyle, col, el, row, text, text_input};
use time::OffsetDateTime;

#[derive(Default)]
pub struct Library {
    pub root: String,
    second: TextEdit,
    failures: omarchycode::FailedCounts,
    pub(crate) skills: Option<skills::PanelState>,
    word: TextEdit,
    generation: u64,
    pub(super) inspection: Option<(u64, Option<String>)>,
    thread: Option<i64>,
    lesson: Option<CountLesson>,
    lesson_error: Option<String>,
    loading: bool,
    error: Option<String>,
    pub log: ActionLog,
    pub selected: Option<String>,
}

pub enum Response {
    List(
        u64,
        Result<(ActionLog, omarchycode::FailedCounts), String>,
        Option<CountLesson>,
    ),
    Taught(u64, Result<CountLesson, String>),
    Evidence(u64, u64, String),
}

pub fn when(created: Option<i64>) -> String {
    let Some(date) = created.and_then(|s| OffsetDateTime::from_unix_timestamp(s).ok()) else {
        return "Time unavailable".into();
    };
    format!(
        "{}-{:02}-{:02}  {:02}:{:02}:{:02} UTC",
        date.year(),
        u8::from(date.month()),
        date.day(),
        date.hour(),
        date.minute(),
        date.second()
    )
}

#[derive(Clone, Copy)]
enum Slot {
    File,
    Phrase,
    IssueTitle,
    Second,
    Word,
}

fn description(name: &str) -> (&'static str, &'static str, &'static [Slot]) {
    let file = &[Slot::File];
    let pair = &[Slot::File, Slot::Second];
    match name {
        "name-branch" => (
            "Branch name",
            "Formats a name without creating a branch.",
            &[Slot::Phrase],
        ),
        "name-file" => (
            "Filename",
            "Formats a name without writing a file.",
            &[Slot::Phrase],
        ),
        "name-identifier" => (
            "Identifier",
            "Applies your naming convention to a phrase.",
            &[Slot::Phrase],
        ),
        "name-release" => (
            "Release title",
            "Formats a title with the original issue key.",
            &[Slot::IssueTitle],
        ),
        "count-lines" => ("Count lines", "Counts lines in a project text file.", file),
        "count-words" => ("Count words", "Counts words in a project text file.", file),
        "count-bytes" => (
            "Count bytes",
            "Measures the size of a project text file.",
            file,
        ),
        "count-total-lines" => (
            "Total lines",
            "Adds the line counts of two project files.",
            pair,
        ),
        "count-total-words" => (
            "Total words",
            "Adds the word counts of two project files.",
            pair,
        ),
        "count-total-bytes" => (
            "Total bytes",
            "Adds the sizes of two project text files.",
            pair,
        ),
        "count-matching-lines" => (
            "Count matching lines",
            "Counts each line once if it contains the exact text. Case matters.",
            &[Slot::File, Slot::Word],
        ),
        _ => (
            "Project action",
            "The runtime did not supply a description for this action.",
            &[],
        ),
    }
}

fn status(status: &str) -> &str {
    match status {
        "active" => "Verified for local reuse",
        "optimized" => "Optimized for local reuse",
        "candidate" => "Verify another example with different inputs",
        "staged" => "Imported and awaiting local verification",
        _ => status,
    }
}

impl Studio {
    pub fn load_actions(&mut self) {
        if self.name.text.is_empty() {
            self.library.second.clear();
            self.library.word.clear();
        }
        let project = self.active.target.project;
        let root = self
            .folder()
            .or_else(|| self.project()?.roots.first().map(String::as_str))
            .map(str::to_owned);
        let generation = self.library.generation.saturating_add(1);
        let Some(root) = root else {
            self.library = Library {
                generation,
                error: Some("Choose a project with a local folder.".into()),
                ..Library::default()
            };
            return;
        };
        let thread = self.active.target.thread;
        if self.library.root != root || self.library.thread != thread {
            self.library = Library {
                root: root.clone(),
                thread,
                ..Library::default()
            };
        }
        self.library.skills = None;
        self.prefill_action();
        if self.library.loading {
            return;
        }
        let Some(worker) = &self.worker else { return };
        self.library.generation = generation;
        self.library.loading = true;
        self.library.inspection = None;
        self.library.error = None;
        self.library.lesson_error = None;
        let job = worker.task(move |store| {
            let result = store
                .action_log(project, &root)
                .and_then(|log| {
                    let failures = thread
                        .map(|id| store.failed_counts(id))
                        .transpose()?
                        .unwrap_or_default();
                    Ok((log, failures))
                })
                .map_err(|e| e.to_string());
            let lesson = thread
                .and_then(|t| store.count_lesson(t).ok())
                .filter(|l| l.root == root);
            Event::Actions(Box::new(Response::List(generation, result, lesson)))
        });
        if let Err(err) = job {
            self.action_result(Response::List(generation, Err(err.to_string()), None));
        }
    }

    pub fn action_result(&mut self, response: Response) {
        match response {
            Response::Taught(id, result) if id == self.library.generation => {
                self.library.loading = false;
                match result {
                    Ok(lesson) => {
                        self.library.lesson = Some(lesson);
                        if self.panel == Some(crate::Panel::Actions) {
                            self.load_actions();
                        }
                    }
                    Err(e) => self.library.lesson_error = Some(e),
                }
            }
            Response::List(id, result, lesson) if id == self.library.generation => {
                self.library.lesson = lesson;
                self.library.loading = false;
                match result {
                    Ok((log, failures)) => {
                        self.library.log = log;
                        self.library.failures = failures;
                    }
                    Err(e) => self.library.error = Some(e),
                }
            }
            Response::Evidence(id, rev, detail)
                if id == self.library.generation
                    && self.library.inspection == Some((rev, None)) =>
            {
                self.library.inspection = Some((rev, Some(detail)));
            }
            _ => (),
        }
    }
    pub fn inspect_evidence(&mut self, rev: u64) {
        if let Some((current, detail)) = &self.library.inspection {
            if detail.is_none() {
                return;
            }
            if *current == rev {
                self.library.inspection = None;
                return;
            }
        }
        let Some(worker) = &self.worker else { return };
        let log = &self.library.log;
        let Some(row) = log
            .actions
            .iter()
            .chain(&log.history)
            .find(|r| r.revision == rev)
            .cloned()
        else {
            return;
        };
        let generation = self.library.generation;
        let root = self.library.root.clone();
        let project = self.active.target.project;
        let task = worker.task(move |store| {
            let detail = match store.action_evidence(project, &root, &row) {
                Ok(item) => summary(&item),
                Err(error) => format!("Could not inspect this revision. {error}"),
            };
            Event::Actions(Box::new(Response::Evidence(generation, rev, detail)))
        });
        match task {
            Ok(()) => self.library.inspection = Some((rev, None)),
            Err(e) => self.note = Some(e.to_string()),
        }
    }

    pub fn actions_view(&self, width: f32, frame: crate::frame::Frame) -> El {
        if let Some(panel) = &self.library.skills {
            return self.skills_view(panel, width, frame);
        }
        self.action_home(width, frame)
    }

    fn action_home(&self, width: f32, frame: crate::frame::Frame) -> El {
        let c = self.data.colors;
        let heading = frame
            .band(row())
            .pr(frame.trailing)
            .center_y()
            .gap(10.)
            .child(Icon::Actions.draw(22., c.text))
            .child(
                text("Actions")
                    .font(if self.library_ui.page_mode {
                        TextStyle::new(23., 620.)
                    } else {
                        TextStyle::new(16., 540.)
                    })
                    .color(c.text),
            )
            .child(
                text(self.library.root.clone())
                    .font(LABEL)
                    .color(c.muted)
                    .min_w(0.)
                    .grow(1.)
                    .shrink()
                    .truncate(),
            )
            .child(self.open_skills_button())
            .child(self.experiment_button())
            .child(
                small(
                    "reload-actions",
                    "Refresh actions",
                    Icon::Refresh,
                    c,
                    Action::ReloadActions,
                )
                .disabled(self.library.loading),
            )
            .child(small("close-panel", "Close", Icon::X, c, Action::Dismiss));
        let page = col()
            .w_full()
            .max_w(1060.)
            .padding(if width < 760. { 16. } else { 30. })
            .grow(1.)
            .min_h(0.)
            .gap(if self.library_ui.page_mode { 22. } else { 10. })
            .child(heading);
        let page = self.show_lesson(page);
        if let Some(error) = &self.library.error {
            return page.child(
                text(format!("Could not load project actions. {error}"))
                    .font(BODY)
                    .color(c.error)
                    .wrap(),
            );
        }
        if self.library.loading {
            return page.child(text("Reading project history…").font(BODY).color(c.muted));
        }
        self.action_body(self.missing_action_hint(page), width)
    }
    fn action_body(&self, mut page: El, width: f32) -> El {
        let c = self.data.colors;
        let query = self.field.text.trim().to_lowercase();
        let log = &self.library.log;
        let records: Vec<_> = log
            .actions
            .iter()
            .filter(|item| {
                let origin = item.source.as_deref().unwrap_or_default();
                format!(
                    "{} {} {} {origin}",
                    item.action,
                    description(&item.action).0,
                    item.status
                )
                .to_lowercase()
                .contains(&query)
            })
            .take(256)
            .collect();
        let selected = records
            .iter()
            .copied()
            .find(|a| self.library.selected.as_ref() == Some(&a.action))
            .or_else(|| records.first().copied());
        let Some(active) = selected else {
            if !log.actions.is_empty() {
                page = page.child(col().h(40.).child(self.field("Search actions", false)));
            }
            let msg = if query.is_empty() {
                "Try asking for “Branch name for `Improve search`” or “How many lines are in README.md?” Review the reply here."
            } else {
                "No matching actions."
            };
            return page.child(text(msg).font(BODY).color(c.muted).wrap());
        };
        self.split_actions(page, width, records, active)
    }
    fn split_actions(
        &self,
        page: El,
        width: f32,
        records: Vec<&ActionRevision>,
        active: &ActionRevision,
    ) -> El {
        let narrow = width < 625.;
        let mut list = scroll("action-list").gap(3.);
        for item in records {
            list = list.child(self.action_item(item, active.revision == item.revision));
        }
        let mut nav = col()
            .min_h(0.)
            .gap(12.)
            .child(col().h(40.).child(self.field("Search actions", false)))
            .child(list);
        let split = if narrow {
            nav = nav.h(132.);
            col()
        } else {
            nav = nav.w(if width < 760. { 208. } else { 264. });
            row()
        };
        page.child(
            split
                .grow(1.)
                .min_h(0.)
                .gap(if width < 760. { 12. } else { 24. })
                .child(nav)
                .child(self.action_detail(active)),
        )
    }

    fn action_item(&self, item: &ActionRevision, current: bool) -> El {
        let c = self.data.colors;
        let label = match description(&item.action) {
            (_, _, []) => item.action.as_str(),
            (title, _, _) => title,
        };
        let mut entry = button(
            format!("action-{}", item.revision),
            label.to_owned(),
            c,
            Action::InspectRevision(item.action.clone()),
        )
        .h(57.)
        .gap(11.);
        if current {
            entry = entry.fill(c.tint);
        }
        entry
            .child(Icon::Actions.draw(16., if current { c.signal } else { c.muted }))
            .child(
                col()
                    .grow(1.)
                    .shrink()
                    .min_w(0.)
                    .gap(3.)
                    .child(text(label.to_owned()).font(TITLE).color(c.text).truncate())
                    .child(
                        text(format!("{}  ·  {}", item.status, item.label()))
                            .font(CAPTION)
                            .color(c.muted),
                    ),
            )
    }

    fn action_detail(&self, item: &ActionRevision) -> El {
        let c = self.data.colors;
        let (title, detail, inputs) = description(&item.action);
        let mut info = scroll(format!("details-{}", item.revision))
            .min_w(0.)
            .gap(13.)
            .child(text(title).font(TextStyle::new(20., 610.)).color(c.text))
            .child(
                text(
                    item.format
                        .as_ref()
                        .map_or_else(|| detail.to_owned(), |sample| format!("{sample}\n{detail}")),
                )
                .font(BODY)
                .color(c.text)
                .wrap(),
            )
            .child(self.action_controls(item, inputs))
            .child(
                text(status(&item.status))
                    .font(LABEL)
                    .color(c.signal)
                    .wrap(),
            )
            .child(el().h(1.).fill(c.line))
            .child(text("Revision history").font(TITLE).color(c.text));
        let history = self
            .library
            .log
            .history
            .iter()
            .filter(|r| r.action == item.action && r.revision < item.revision);
        for rev in std::iter::once(item).chain(history).take(256) {
            info = info.child(self.revision_row(rev));
        }
        info
    }
    fn revision_fields(&self, rev: &ActionRevision) -> (El, El) {
        let c = self.data.colors;
        let source = rev.source.as_deref().unwrap_or("Unrecorded");
        let author = rev.author.as_deref().unwrap_or("Not recorded");
        let stamp = row()
            .center_y()
            .gap(9.)
            .child(self.provider_mark(source, 17.))
            .child(
                text(format!("{}   ·   {}", rev.label(), rev.status))
                    .font(TITLE)
                    .color(c.text),
            )
            .child(el().grow(1.))
            .child(
                text(when(rev.created))
                    .font(CAPTION)
                    .color(c.muted)
                    .wrap()
                    .min_w(0.)
                    .shrink(),
            );
        let fields = col()
            .gap(4.)
            .grow(1.)
            .shrink()
            .min_w(0.)
            .child(
                text(format!("Source   {source}"))
                    .font(LABEL)
                    .color(c.text)
                    .wrap(),
            )
            .child(
                text(
                    rev.format
                        .clone()
                        .unwrap_or_else(|| format!("Author   {author}")),
                )
                .font(CAPTION)
                .color(c.muted)
                .wrap(),
            );
        (stamp, fields)
    }
    fn revision_row(&self, rev: &ActionRevision) -> El {
        let c = self.data.colors;
        let (stamp, fields) = self.revision_fields(rev);
        let current = self
            .library
            .inspection
            .as_ref()
            .filter(|(id, _)| *id == rev.revision);
        let label = if current.is_some() {
            "Hide details"
        } else {
            "Inspect"
        };
        let control = button(
            format!("inspect-r{}", rev.revision),
            label,
            c,
            Action::Evidence(rev.revision),
        )
        .disabled(
            self.library
                .inspection
                .as_ref()
                .is_some_and(|(_, value)| value.is_none()),
        )
        .fill(c.text.alpha(0.06))
        .child(text(label).font(CAPTION).color(c.text));
        let mut item = col()
            .gap(11.)
            .padding(15.)
            .fill(c.rail)
            .radius(11.)
            .border(1., c.line.alpha(0.65))
            .child(stamp)
            .child(row().center_y().gap(8.).child(fields).child(control));
        if let Some((_, detail)) = current {
            item = item.child(
                text(detail.as_deref().unwrap_or("Reading evidence…"))
                    .font(LABEL)
                    .color(c.text)
                    .wrap(),
            );
        }
        item
    }
}

pub fn summary(data: &omarchycode::ActionEvidence) -> String {
    let reads = if data.reads.is_empty() {
        "Unspecified".into()
    } else {
        data.reads.join(", ")
    };
    format!(
        "Operation   {}\nReads   {reads}\nRecorded examples   {}",
        data.operation, data.examples
    )
}

#[derive(Clone)]
pub enum Use {
    Skill(omarchycode::skills::Op),
    CloseSkills,
    ConfirmSkill(u64),
    Teach(i64, Teach),
    Reviewed(String, u64),
    Correct(String, String, u64),
    Model(String),
    Undo(u64),
}

impl Studio {
    fn slot_text(&self, slot: Slot) -> &TextEdit {
        match slot {
            Slot::File | Slot::Phrase | Slot::IssueTitle => &self.name,
            Slot::Second => &self.library.second,
            Slot::Word => &self.library.word,
        }
    }

    fn action_input(&self, slot: Slot, next: &'static str) -> El {
        let c = self.data.colors;
        let (key, label) = match slot {
            Slot::Phrase => ("name", "Phrase, e.g. Improve search"),
            Slot::IssueTitle => ("name", "Issue and title, e.g. APP-42 fix search"),
            Slot::File => ("name", "Project file, e.g. src/main.rs"),
            Slot::Second => ("second-file", "Second file, e.g. src/lib.rs"),
            Slot::Word => ("filter-word", "Text to find, e.g. TODO"),
        };
        let field = self.slot_text(slot);
        let input = text_input(field, BODY)
            .key(key)
            .single_line()
            .label(label)
            .placeholder(label, c.muted)
            .color(c.text)
            .w_full()
            .on_edit(move |s: &mut Self| match slot {
                Slot::File | Slot::Phrase | Slot::IssueTitle => &mut s.name,
                Slot::Second => &mut s.library.second,
                Slot::Word => &mut s.library.word,
            })
            .on_submit(move |_: &mut Self, tx| tx.focus(next, false));
        row()
            .min_w(0.)
            .center_y()
            .px(14.)
            .h(44.)
            .radius(8.)
            .fill(c.surface)
            .border(1., if field.focused { c.signal } else { c.line })
            .child(input)
    }

    fn action_fields(&self, item: &ActionRevision, inputs: &[Slot]) -> El {
        let c = self.data.colors;
        let mut fields = col().gap(8.);
        let next = match inputs.get(1) {
            Some(Slot::Second) => "second-file",
            Some(Slot::Word) => "filter-word",
            _ => "run-action",
        };
        fields =
            fields.child(self.action_input(inputs.first().copied().unwrap_or(Slot::File), next));
        let extra = if let Some(slot) = inputs.get(1) {
            fields = fields.child(self.action_input(*slot, "run-action"));
            Some(self.slot_text(*slot).text.trim())
        } else {
            None
        };
        let file = self.name.text.trim();
        let request = item.count_request(file, extra);
        if !file.is_empty()
            && extra != Some("")
            && let Err(e) = &request
        {
            fields = fields.child(
                text(e.to_string())
                    .key("input-error")
                    .font(LABEL)
                    .color(c.error)
                    .wrap(),
            );
        }
        let prompt = request.unwrap_or_default();
        if !prompt.is_empty()
            && let Some(repair) = self.repair_controls(item, &prompt)
        {
            return fields.child(repair);
        }
        if self.matches_draft(&prompt) {
            return fields.child(self.reviewed_button(prompt, item.revision));
        }
        self.input_actions(fields, prompt, item.revision)
    }

    fn input_actions(&self, mut fields: El, prompt: String, revision: u64) -> El {
        let c = self.data.colors;
        let disabled = prompt.is_empty();
        let occupied = self.active.has_draft() || self.busy();
        let mut buttons = row().key("action-controls").flex_wrap().gap(6.);
        let run = Use::Reviewed(prompt.clone(), revision);
        for (key, label, op) in [
            ("run-action", "Run locally", run),
            ("model-action", "Insert into prompt", Use::Model(prompt)),
        ] {
            buttons = buttons.child(
                button(key, label, c, Action::Use(op))
                    .fill(c.tint)
                    .disabled(disabled || (key == "run-action" && occupied))
                    .child(text(label).font(TITLE).color(c.text)),
            );
        }
        fields = fields.child(buttons);
        if occupied && !disabled {
            fields = fields.child(
                text("To run these inputs, match the draft or use an empty, idle composer.")
                    .font(CAPTION)
                    .color(c.muted)
                    .wrap(),
            );
        }
        fields
    }

    fn action_controls(&self, item: &ActionRevision, inputs: &[Slot]) -> El {
        let c = self.data.colors;
        let mut block = col().gap(8.);
        if !inputs.is_empty() && matches!(item.status.as_str(), "active" | "optimized") {
            block = block.child(self.action_fields(item, inputs));
        }
        block.child(
            button(
                "review-undo",
                "Review undo",
                c,
                Action::Use(Use::Undo(item.revision)),
            )
            .disabled(self.active.has_draft() || self.busy())
            .child(Icon::Edit.draw(15., c.muted))
            .child(text("Review undo in composer").font(LABEL).color(c.muted)),
        )
    }

    pub fn use_action(&mut self, op: &Use, tx: &mut rune::Tx) {
        if self.panel != Some(crate::Panel::Actions) {
            return;
        }
        let draft = match op {
            Use::CloseSkills => {
                self.load_actions();
                return;
            }
            Use::Skill(op) => return self.request_skill(op),
            Use::ConfirmSkill(revision) => {
                if let Some(state) = &mut self.library.skills {
                    state.undo = Some(*revision);
                }
                return;
            }
            Use::Teach(thread, choice) => return self.teach_action(*thread, *choice),
            Use::Reviewed(prompt, revision) => return self.run_from_draft(prompt, *revision, tx),
            Use::Correct(before, after, revision) => {
                return self.correct_draft(before, after, *revision);
            }
            Use::Model(prompt) if prompt.is_empty() => return,
            Use::Model(prompt) => {
                self.active.draft.insert(prompt);
                self.dismiss(tx);
                return;
            }
            Use::Undo(rev) => format!("/brain undo {rev} --consent"),
        };
        if self.active.has_draft() || self.busy() {
            self.note = Some("Use an empty, idle composer for a local action.".into());
            return;
        }
        self.active.draft = rune::TextEdit::new(draft);
        self.dismiss(tx);
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::ActionRevision;
    use crate::{check::click, tests::workspace};
    use anyhow::Result;

    pub(in crate::actions) fn revision(name: &str, id: u64) -> ActionRevision {
        ActionRevision {
            action: name.into(),
            revision: id,
            status: "active".into(),
            created: None,
            source: None,
            author: None,
            format: None,
        }
    }

    #[test]
    fn fill_two_action_inputs_without_sending_or_reusing_a_filter_as_a_filename() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut rt = workspace(&dir, 1)?;
        click(&mut rt, "actions")?;
        rt.update(|s, tx| {
            s.library.log.actions = vec![
                revision("count-matching-lines", 7),
                revision("count-total-words", 8),
            ];
            tx.settle();
        });
        rt.frame(0.);
        click(&mut rt, "name")?;
        rt.paste("notes.txt");
        rt.frame(0.);
        click(&mut rt, "filter-word")?;
        rt.paste("TODO");
        rt.frame(0.);
        click(&mut rt, "action-8")?;
        assert_eq!(
            rt.state.library.selected.as_deref(),
            Some("count-total-words")
        );
        assert!(rt.find("second-file").is_some());
        click(&mut rt, "model-action")?;
        assert_eq!(rt.state.panel, Some(crate::Panel::Actions));
        assert_eq!(rt.state.active.draft.text, "");
        click(&mut rt, "second-file")?;
        rt.paste("next.txt");
        rt.frame(0.);
        click(&mut rt, "model-action")?;
        assert_eq!(
            rt.state.active.draft.text,
            "total words in notes.txt and next.txt"
        );
        assert!(rt.state.jobs.is_empty());
        Ok(())
    }

    #[test]
    fn filter_requires_a_literal_and_does_not_overwrite_existing_work() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut rt = workspace(&dir, 1)?;
        rt.paste("Keep my draft. ");
        rt.frame(0.);
        click(&mut rt, "pane-1/actions")?;
        rt.update(|s, tx| {
            s.library.log.actions = vec![revision("count-matching-lines", 3)];
            tx.settle();
        });
        rt.frame(0.);
        click(&mut rt, "name")?;
        rt.paste("log.txt");
        rt.frame(0.);
        click(&mut rt, "filter-word")?;
        rt.paste(".*");
        rt.frame(0.);
        assert!(rt.find("input-error").is_some());
        click(&mut rt, "model-action")?;
        assert_eq!(rt.state.panel, Some(crate::Panel::Actions));
        assert_eq!(rt.state.active.draft.text, "Keep my draft. ");
        rt.update(|s, tx| {
            s.library.word.replace_text("WARN");
            tx.settle();
        });
        rt.frame(0.);
        click(&mut rt, "run-action")?;
        assert_eq!(rt.state.active.draft.text, "Keep my draft. ");
        click(&mut rt, "model-action")?;
        assert_eq!(
            rt.state.active.draft.text,
            "Keep my draft. count lines containing WARN in log.txt"
        );
        assert!(rt.state.jobs.is_empty());
        Ok(())
    }
}
