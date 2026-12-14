use crate::{
    Action, Event, Pane, Studio,
    controls::{BODY, CAPTION, Icon, LABEL, button, named, primary, scroll, small},
};
use omarchycode::{
    Target,
    drafts::{Draft, DraftOp, DraftUndo, PAGE},
};
use rune::{El, TextEdit, Tx, col, row, text, text_input};

#[derive(Default)]
pub struct Shelf {
    project: i64,
    rows: Vec<Draft>,
    before: i64,
    pending: bool,
    undo: Option<DraftUndo>,
    editing: Option<String>,
    editor: TextEdit,
}

#[derive(Clone)]
pub enum Input {
    Save(u8),
    Insert(String),
    Remove(String),
    Edit(String),
    Commit(bool),
    Cancel,
    Undo,
    Forget,
    Load(i64),
}

pub struct Reply {
    project: i64,
    rows: Vec<Draft>,
    before: i64,
    saved: Option<(u8, Target, String)>,
    undo: Option<DraftUndo>,
}

impl Shelf {
    fn recovery(&self, undo: bool) -> Option<DraftOp> {
        let id = self.undo.as_ref()?.id.clone();
        Some(if undo {
            DraftOp::Undo { id }
        } else {
            DraftOp::Forget { id }
        })
    }

    fn commit(&self, copy: bool) -> Option<DraftOp> {
        let id = self.editing.clone()?;
        let body = self.editor.text.clone();
        Some(if copy {
            DraftOp::Save { body }
        } else {
            DraftOp::Edit { id, body }
        })
    }
}

impl Studio {
    pub fn save_for_later(&self, pane: &Pane) -> El {
        let number = pane.number;
        small(
            format!("pane-{number}/save-draft"),
            "Save prompt for later",
            Icon::SaveFile,
            self.data.colors,
            Action::Drafts(Input::Save(number)),
        )
        .disabled(self.shelf.pending || self.pending.write || pane.draft.text.trim().is_empty())
    }

    pub fn draft_input(&mut self, input: Input, tx: &mut Tx) {
        if self.shelf.pending {
            return;
        }
        let mut project = self.active.target.project;
        let mut saved = None;
        let mut before = 0;
        let change = match input {
            Input::Save(number) => {
                if self.pending.write {
                    return;
                }
                let Some(pane) = self.pane(number) else {
                    return;
                };
                if !pane.files.is_empty() || !pane.quotes.is_empty() || pane.organizing() {
                    self.note = Some(
                        "Save plain text only. Keep files and quotes in this conversation.".into(),
                    );
                    return;
                }
                project = pane.target.project;
                let body = pane.draft.text.clone();
                saved = Some((number, pane.target, body.clone()));
                self.focus_pane(number, tx);
                DraftOp::Save { body }
            }
            Input::Load(cursor) => {
                before = cursor;
                DraftOp::List { before }
            }
            Input::Insert(id) => return self.insert_saved(&id, tx),
            _ if self.shelf.project != project => return,
            Input::Edit(id) => return self.edit_saved(id, tx),
            Input::Cancel => return self.cancel_draft_edit(tx),
            Input::Commit(copy) => {
                let Some(op) = self.shelf.commit(copy) else {
                    return;
                };
                op
            }
            Input::Remove(id) => DraftOp::Remove { id },
            Input::Undo | Input::Forget => {
                let Some(op) = self.shelf.recovery(matches!(input, Input::Undo)) else {
                    return;
                };
                op
            }
        };
        self.run_draft(project, saved, before, change);
    }

    fn run_draft(
        &mut self,
        project: i64,
        saved: Option<(u8, Target, String)>,
        before: i64,
        change: DraftOp,
    ) {
        let Some(worker) = &self.worker else { return };
        let task = move |store: &omarchycode::Store| {
            let result = store.manage_drafts(project, change).map(|page| Reply {
                project,
                saved,
                before,
                rows: page.rows,
                undo: page.undo,
            });
            Event::Drafts(result.map_err(|e| e.to_string()))
        };
        match worker.task(task) {
            Ok(()) => self.shelf.pending = true,
            Err(e) => self.note = Some(e.to_string()),
        }
    }

    fn edit_saved(&mut self, id: String, tx: &mut Tx) {
        let Some(row) = self.shelf.rows.iter().find(|row| row.id == id) else {
            return;
        };
        self.shelf.editor = TextEdit::new(row.body.clone());
        self.shelf.editing = Some(id);
        tx.focus("draft-body", false);
    }

    pub(super) fn cancel_draft_edit(&mut self, tx: &mut Tx) {
        if !self.shelf.pending {
            self.shelf.editor.clear();
            self.shelf.editing = None;
            tx.focus("field", false);
        }
    }

    pub(super) fn editing_draft(&self) -> bool {
        self.shelf.project == self.active.target.project && self.shelf.editing.is_some()
    }

    pub(super) fn draft_editor(&self) -> El {
        let c = self.data.colors;
        let disabled =
            self.shelf.pending || omarchycode::validate_body(&self.shelf.editor.text).is_err();
        let field = text_input(&self.shelf.editor, BODY)
            .key("draft-body")
            .label("Project draft")
            .w_full()
            .color(c.text)
            .wrap_anywhere()
            .max_len(omarchycode::MAX_PROMPT_BYTES)
            .on_edit(|s: &mut Self| &mut s.shelf.editor)
            .disabled(self.shelf.pending);
        let editor = scroll("draft-editor")
            .h(230.)
            .min_h(120.)
            .padding(12.)
            .fill(c.surface)
            .radius(10.)
            .border(1., c.line)
            .child(field);
        let actions = row()
            .gap(8.)
            .center_y()
            .flex_wrap()
            .child(named(
                "cancel-draft-edit",
                "Cancel",
                Icon::Back,
                c,
                Action::Drafts(Input::Cancel),
            ))
            .child(
                named(
                    "copy-draft",
                    "Save a copy",
                    Icon::Copy,
                    c,
                    Action::Drafts(Input::Commit(true)),
                )
                .disabled(disabled),
            )
            .child(
                primary(
                    "commit-draft",
                    "Save changes",
                    c,
                    Action::Drafts(Input::Commit(false)),
                )
                .disabled(disabled),
            );
        col().gap(14.).min_h(0.).child(editor).child(actions)
    }

    pub fn draft_reply(&mut self, result: Result<Reply, String>, tx: &mut Tx) {
        self.shelf.pending = false;
        let reply = match result {
            Ok(reply) => reply,
            Err(error) => {
                self.note = Some(error);
                return;
            }
        };
        if let Some((number, target, text)) = reply.saved {
            if let Some(pane) = self.pane_mut(number)
                && pane.target == target
                && pane.draft.text == text
                && pane.files.is_empty()
                && pane.quotes.is_empty()
            {
                pane.draft.clear();
                self.draft_changed(tx);
            }
            self.note = Some("Saved in Prompt catalog › Project drafts.".into());
        }
        self.shelf.project = reply.project;
        self.shelf.rows = reply.rows;
        self.shelf.before = reply.before;
        self.shelf.undo = reply.undo;
        self.shelf.editing = None;
        self.shelf.editor.clear();
    }

    fn insert_saved(&mut self, id: &str, tx: &mut Tx) {
        if self.active.target.project != self.shelf.project {
            return;
        }
        let Some(draft) = self.shelf.rows.iter().find(|v| v.id == id) else {
            return;
        };
        if self
            .active
            .draft
            .text
            .len()
            .saturating_add(draft.body.len())
            > omarchycode::MAX_PROMPT_BYTES
        {
            self.note = Some("Combined prompt exceeds 128 KiB.".into());
            return;
        }
        self.active.draft.insert(&draft.body);
        self.draft_changed(tx);
        self.dismiss(tx);
    }

    pub fn project_draft_rows(&self, mut list: El) -> El {
        let saved = &self.shelf;
        if saved.project != self.active.target.project
            || (saved.rows.is_empty() && saved.undo.is_none() && saved.before == 0)
        {
            return list;
        }
        let c = self.data.colors;
        list = list.child(self.draft_header());
        let search = self.field.text.to_lowercase();
        for (i, draft) in saved.rows.iter().enumerate() {
            if !draft.body.to_lowercase().contains(&search) {
                continue;
            }
            let mut value: String = draft.body.chars().take(150).collect();
            if draft.parallel {
                value.insert_str(0, "Parallel edit · ");
            }
            list = list.child(self.draft_row(draft, i, value));
        }
        if saved.rows.len() == usize::from(PAGE)
            && let Some(last) = saved.rows.last()
        {
            list = list.child(named(
                "draft-older",
                "Older drafts",
                Icon::Down,
                c,
                Action::Drafts(Input::Load(last.seq)),
            ));
        }
        list.child(
            text("Sent prompts")
                .key("sent-heading")
                .font(CAPTION)
                .color(c.muted)
                .pt(8.),
        )
    }

    fn draft_header(&self) -> El {
        let saved = &self.shelf;
        let c = self.data.colors;
        let mut header = row()
            .key("project-draft-heading")
            .center_y()
            .gap(6.)
            .child(text("Project drafts").font(CAPTION).color(c.muted).grow(1.));
        if let Some(undo) = &saved.undo {
            let label = if undo.edit {
                "Undo edit"
            } else {
                "Undo removal"
            };
            header = header
                .child(named(
                    "draft-undo",
                    label,
                    Icon::UndoEdit,
                    c,
                    Action::Drafts(Input::Undo),
                ))
                .child(
                    named(
                        "draft-forget",
                        "Forget",
                        Icon::Trash,
                        c,
                        Action::Drafts(Input::Forget),
                    )
                    .help("Clear the recovery copy now. Undo expires after 10 minutes."),
                );
        }
        if saved.before != 0 {
            header = header.child(named(
                "draft-first",
                "Newest",
                Icon::Up,
                c,
                Action::Drafts(Input::Load(0)),
            ));
        }
        header.flex_wrap()
    }

    fn draft_row(&self, draft: &Draft, i: usize, value: String) -> El {
        let c = self.data.colors;
        row()
            .key(format!("draft-row-{}", draft.id))
            .center_y()
            .gap(4.)
            .child(
                button(
                    format!("draft-{i}"),
                    value.clone(),
                    c,
                    Action::Drafts(Input::Insert(draft.id.clone())),
                )
                .grow(1.)
                .shrink()
                .min_w(0.)
                .h(44.)
                .child(Icon::Prompt.draw(17., c.muted))
                .child(text(value).font(LABEL).color(c.text).shrink().truncate()),
            )
            .child(small(
                format!("edit-draft-{i}"),
                "Edit saved draft",
                Icon::Edit,
                c,
                Action::Drafts(Input::Edit(draft.id.clone())),
            ))
            .child(small(
                format!("remove-draft-{i}"),
                "Remove saved draft",
                Icon::Trash,
                c,
                Action::Drafts(Input::Remove(draft.id.clone())),
            ))
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        check::click,
        tests::{pump_until, workspace},
    };
    use anyhow::{Context, Result};

    #[test]
    fn a_save_reply_keeps_text_typed_while_the_worker_was_busy() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut rt = workspace(&dir, 1)?;
        rt.update(|s, tx| {
            s.setup(std::sync::Arc::new(|| {}));
            s.active.draft.insert("Older text");
            s.draft_input(super::Input::Save(s.active.number), tx);
            s.active.draft.insert(" plus an edit");
        });
        pump_until(&mut rt, |s| !s.shelf.pending)?;
        assert_eq!(rt.state.active.draft.text, "Older text plus an edit");
        let saved = rt.state.shelf.rows.first().context("missing draft")?;
        assert_eq!(saved.body, "Older text");
        Ok(())
    }

    #[test]
    fn stale_edit_can_be_saved_as_a_copy_without_touching_the_composer() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut rt = workspace(&dir, 1)?;
        rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
        let store = rt.state.store.clone().context("store")?;
        let project = rt.state.active.target.project;
        store.save_draft(project, "First")?;
        rt.paste("Unsent");
        rt.frame(0.);
        click(&mut rt, "pane-1/prompts")?;
        pump_until(&mut rt, |s| !s.shelf.pending)?;
        click(&mut rt, "edit-draft-0")?;
        rt.frame(0.);
        rt.paste(" revised");
        rt.frame(0.);
        let local = rt.state.shelf.editor.text.clone();
        assert!(local.contains("revised"));
        let id = rt.state.shelf.editing.clone().context("editing")?;
        store.manage_drafts(
            project,
            super::DraftOp::Edit {
                id,
                body: "From Mac".into(),
            },
        )?;
        click(&mut rt, "commit-draft")?;
        pump_until(&mut rt, |s| !s.shelf.pending)?;
        assert_eq!(rt.state.shelf.editor.text, local);
        click(&mut rt, "copy-draft")?;
        pump_until(&mut rt, |s| !s.shelf.pending)?;
        let rows = &rt.state.shelf.rows;
        assert_eq!(rows.len(), 2);
        assert_eq!(rows.first().context("copy")?.body, local);
        assert_eq!(rows.last().context("peer")?.body, "From Mac");
        assert_eq!(rt.state.active.draft.text, "Unsent");
        click(&mut rt, "draft-forget")?;
        pump_until(&mut rt, |s| !s.shelf.pending)?;
        assert!(rt.state.shelf.undo.is_none());
        Ok(())
    }

    fn save_and_revise(dir: &tempfile::TempDir) -> Result<()> {
        let mut rt = workspace(dir, 1)?;
        rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
        rt.paste("Pick this up tomorrow");
        rt.frame(0.);
        click(&mut rt, "pane-1/save-draft")?;
        pump_until(&mut rt, |s| !s.shelf.pending)?;
        assert_eq!(rt.state.active.draft.text, "");
        click(&mut rt, "pane-1/prompts")?;
        pump_until(&mut rt, |s| !s.shelf.pending)?;
        click(&mut rt, "edit-draft-0")?;
        rt.paste(" updated");
        rt.frame(0.);
        click(&mut rt, "commit-draft")?;
        pump_until(&mut rt, |s| !s.shelf.pending)?;
        assert!(
            rt.state
                .shelf
                .rows
                .first()
                .context("revision")?
                .body
                .contains("updated")
        );
        Ok(())
    }

    #[test]
    fn save_restore_remove_and_undo_project_text_without_sending() -> Result<()> {
        let dir = tempfile::tempdir()?;
        save_and_revise(&dir)?;
        let mut rt = crate::check::open(&dir, (920., 700.))?;
        rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
        rt.paste("Existing: ");
        rt.frame(0.);
        assert_eq!(rt.state.active.draft.text, "Existing: ");
        click(&mut rt, "pane-1/prompts")?;
        pump_until(&mut rt, |s| !s.shelf.pending)?;
        click(&mut rt, "draft-undo")?;
        pump_until(&mut rt, |s| !s.shelf.pending)?;
        assert_eq!(
            rt.state
                .shelf
                .rows
                .first()
                .context("restored after restart")?
                .body,
            "Pick this up tomorrow"
        );
        click(&mut rt, "remove-draft-0")?;
        pump_until(&mut rt, |s| !s.shelf.pending)?;
        assert_eq!(
            rt.state.shelf.rows,
            Vec::<omarchycode::drafts::Draft>::new()
        );
        click(&mut rt, "draft-undo")?;
        pump_until(&mut rt, |s| !s.shelf.pending)?;
        click(&mut rt, "draft-0")?;
        assert_eq!(
            rt.state.active.draft.text,
            "Existing: Pick this up tomorrow"
        );
        assert_eq!(
            rt.state.store.as_ref().context("store")?.prompts("")?,
            Vec::<String>::new()
        );
        Ok(())
    }
}
