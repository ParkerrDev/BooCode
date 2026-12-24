//! Saved words: prompts, drafts, earlier versions and branches.
use super::{Style, tools::pane, viewport};
use crate::{Page, Query, State, net::DraftOperation};
use rune::{El, TextEdit, Tx, col, row, text};

impl Style {
    fn insert_row(&self, key: String, body: &str, idx: usize) -> El {
        text(body.chars().take(320).collect::<String>())
            .key(key)
            .role("button")
            .font(self.font(16., 400.))
            .color(self.text)
            .max_lines(5)
            .wrap_anywhere()
            .w_full()
            .padding(14.)
            .min_h(48.)
            .radius(16.)
            .fill(self.group)
            .on_press(move |s: &mut State, tx: &mut Tx| {
                if !s.busy {
                    s.insert_prompt(idx, tx);
                }
            })
    }

    fn draft_controls(&self, s: &State) -> El {
        let mut tools = row().w_full().gap(8.).flex_wrap();
        if s.ws.control && s.ws.project_drafts {
            tools = tools.child(self.button("project-drafts", "Project drafts", false, |s| {
                s.saved_prompts(DraftOperation::List(0));
            }));
            if !s.draft.text.trim().is_empty() {
                let label = if s.selected().is_empty() {
                    "Save for later"
                } else {
                    "Save text only"
                };
                tools = tools.child(self.button("save-draft", label, true, |s| {
                    s.saved_prompts(DraftOperation::Save(s.draft.text.clone()));
                }));
            }
        }
        tools
    }

    pub fn draft_editor(&self, s: &State) -> El {
        let body = &s.shelf.editor;
        let disabled = s.busy
            || body.text.trim().is_empty()
            || body.text.len() > crate::send_grace::MAX_PROMPT_BYTES;
        let edit = self
            .field(body, "draft-body", "Project draft")
            .w_full()
            .grow(1.)
            .max_len(crate::send_grace::MAX_PROMPT_BYTES)
            .on_edit(|s: &mut State| &mut s.shelf.editor)
            .on_input_change(State::defer_draft)
            .disabled(s.busy || s.shelf.discarding);
        let original = s
            .shelf
            .edit_id
            .as_ref()
            .filter(|id| s.shelf.rows.iter().any(|row| &row.id == *id));
        let copy = self
            .button("copy-draft", "Save a copy", original.is_none(), |s| {
                s.saved_prompts(DraftOperation::Copy(s.shelf.editor.text.clone()));
            })
            .disabled(disabled);
        let mut editor = col().w_full().grow(1.).gap(12.).child(edit);
        if s.shelf.discarding {
            return editor.child(self.discard_warning());
        }
        let mut actions = row().gap(8.).flex_wrap().child(copy);
        if let Some(id) = original.cloned() {
            let save = self
                .button("commit-draft", "Save changes", true, move |s| {
                    if s.page == Page::DraftEditor && s.shelf.edit_id.as_ref() == Some(&id) {
                        s.saved_prompts(DraftOperation::Edit(
                            id.clone(),
                            s.shelf.editor.text.clone(),
                        ));
                    }
                })
                .disabled(disabled);
            actions = actions.child(save);
        } else {
            editor = editor.child(
                self.note("Original version missing from this page. Save a copy to keep both."),
            );
        }
        editor.child(actions)
    }

    fn discard_warning(&self) -> El {
        let stay = self.button("keep-unsaved", "Keep editing", true, |s| {
            s.shelf.discarding = false;
        });
        let leave = self.button("leave-unsaved", "Discard", false, |s| {
            if s.page == Page::DraftEditor && s.shelf.discarding && !s.busy {
                s.page = s.close_editor();
            }
        });
        col()
            .w_full()
            .gap(6.)
            .child(self.note("This edit could not be saved on your phone. Discard your changes?"))
            .child(row().gap(8.).flex_wrap().child(stay).child(leave))
    }

    fn draft_row(&self, s: &State, idx: usize, draft: &crate::net::Draft) -> El {
        let remove_id = draft.id.clone();
        let row_id = draft.id.clone();
        let remove = self.button(format!("draft-remove-{idx}"), "Remove", false, move |s| {
            if let Some(row) = s.shelf.rows.get(idx).filter(|row| row.id == remove_id) {
                s.saved_prompts(DraftOperation::Remove(row.id.clone(), row.body.clone()));
            }
        });
        let mut entry = row().w_full().gap(8.).center_y().child(
            self.insert_row(format!("draft-{idx}"), &draft.body, idx)
                .grow(1.)
                .shrink()
                .min_w(0.),
        );
        if s.ws.draft_edits == Some(1) && s.private_edit().is_none() {
            entry = entry.child(self.button_tx(
                format!("draft-edit-{idx}"),
                "Edit",
                false,
                move |s, tx| {
                    if let Some(item) = s.shelf.rows.get(idx).filter(|row| row.id == row_id) {
                        s.shelf.editor = TextEdit::new(item.body.clone());
                        s.shelf.edit_id = Some(item.id.clone());
                        s.page = Page::DraftEditor;
                        tx.focus("draft-body", false);
                    }
                },
            ));
        }
        entry.child(remove)
    }

    fn resume_edit(&self, s: &State) -> El {
        if s.shelf.discarding {
            let cancel = self.button("keep-edit", "Keep edit", true, |s| {
                s.shelf.discarding = false;
            });
            let confirm = self.button("confirm-drop", "Discard", false, |s| {
                if s.page == Page::Drafts && !s.busy && s.shelf.discarding {
                    s.shelf.discarding = false;
                    s.store_private(None);
                }
            });
            return col()
                .w_full()
                .gap(6.)
                .child(self.note("Discard the unfinished edit on this phone?"))
                .child(row().gap(8.).flex_wrap().child(cancel).child(confirm));
        }
        let resume = self.button_tx("resume-edit", "Resume edit", true, |s, tx| {
            if let Some(edit) = s.private_edit().cloned() {
                s.shelf.editor = TextEdit::new(edit.text);
                s.shelf.edit_id = Some(edit.id);
                s.page = Page::DraftEditor;
                tx.focus("draft-body", false);
            }
        });
        let discard = self.button("drop-edit", "Discard edit", false, |s| {
            if s.page == Page::Drafts && !s.busy {
                s.shelf.discarding = true;
            }
        });
        col()
            .w_full()
            .gap(6.)
            .child(self.note("Unfinished edit on this phone"))
            .child(row().gap(8.).flex_wrap().child(resume).child(discard))
    }

    pub fn project_drafts(&self, s: &State) -> El {
        let mut list = pane("saved-drafts");
        if s.ws.draft_edits == Some(1) && s.private_edit().is_some() {
            list = list
                .child(self.resume_edit(s))
                .child(self.note("On the computer"));
        }
        if let Some(undo) = &s.shelf.undo {
            let label = if undo.edit {
                "Undo edit"
            } else {
                "Undo removal"
            };
            let mut actions =
                row()
                    .gap(8.)
                    .flex_wrap()
                    .child(self.button("restore-draft", label, false, |s| {
                        if let Some(item) = &s.shelf.undo {
                            s.saved_prompts(DraftOperation::Undo(item.id.clone()));
                        }
                    }));
            if s.ws.draft_edits == Some(1) {
                actions = actions.child(self.button("forget-draft", "Forget", false, |s| {
                    if let Some(item) = &s.shelf.undo {
                        s.saved_prompts(DraftOperation::Forget(item.id.clone()));
                    }
                }));
            }
            list = list.child(actions);
        }
        if s.shelf.before != 0 {
            list = list.child(self.button("draft-first", "Newest", false, |s| {
                s.saved_prompts(DraftOperation::List(0));
            }));
        }
        if s.shelf.rows.is_empty() {
            list = list.child(self.note("Save a message from Prompts to use it here later."));
        } else {
            list = list.child(self.note("Tap a draft to insert it."));
        }
        for (idx, draft) in s.shelf.rows.iter().enumerate() {
            if draft.parallel {
                list = list.child(self.note("Parallel edit"));
            }
            list = list.child(self.draft_row(s, idx, draft));
        }
        if s.shelf.rows.len() == 16
            && let Some(row) = s.shelf.rows.last()
        {
            let before = row.seq;
            list = list.child(self.button("draft-next", "Older drafts", false, move |s| {
                s.saved_prompts(DraftOperation::List(before));
            }));
        }
        viewport(list)
    }

    fn prompt_results(&self, s: &State) -> El {
        let search = s.search.text.to_lowercase();
        let mut list = pane("prompts");
        let mut matches = 0_usize;
        for (idx, prompt) in s.ws.prompts.iter().enumerate() {
            if prompt.to_lowercase().contains(&search) {
                matches = matches.saturating_add(1);
                list = list.child(self.insert_row(format!("prompt-{idx}"), prompt, idx));
            }
        }
        if matches == 0 {
            list = list.child(self.note("No matching prompts"));
        }
        viewport(list)
    }

    pub fn catalog(&self, s: &State) -> El {
        let list = self.prompt_results(s);
        let search = self
            .field(&s.search, "search", "Find a prompt")
            .shrink()
            .grow(1.0)
            .min_h(48.0)
            .single_line()
            .max_len(256)
            .on_edit(|s: &mut State| &mut s.search);
        col()
            .w_full()
            .grow(1.0)
            .shrink()
            .gap(10.0)
            .child(self.draft_controls(s))
            .child(row().w_full().gap(8.0).child(search).child(self.button(
                "search-all",
                "Search all",
                false,
                |s| {
                    s.request(Query::Catalog(s.thread, s.search.text.clone()));
                },
            )))
            .child(list)
    }

    fn rewind(&self, s: &State) -> Option<El> {
        let target = s.transcript.rewind.clone()?;
        if !s.ws.control
            || s.before != 0
            || s.transcript.stopping
            || target.thread != s.thread
            || (s.transcript.running && s.transcript.turn.as_ref() != Some(&target.turn))
        {
            return None;
        }
        let prompt = s
            .transcript
            .messages
            .iter()
            .find(|m| m.id == target.prompt && m.role == "user")?;
        let label = if s.transcript.running {
            "Stop and rewind"
        } else {
            "Rewind last turn"
        };
        Some(col().w_full().gap(8.)
            .child(self.note("Start a new branch before this prompt. The original chat and file changes stay."))
            .child(text(prompt.body.chars().take(240).collect::<String>())
                .font(self.font(16., 400.)).color(self.text).max_lines(3).wrap_anywhere().w_full())
            .child(self.button("rewind", label, false, move |s| {
                if s.thread == target.thread && s.transcript.rewind.as_ref() == Some(&target) {
                    s.request(Query::Rewind(target.clone()));
                }
            }).w_full()))
    }

    pub fn branches(&self, s: &State) -> El {
        let mut list = pane("tree");
        if let Some(rewind) = self.rewind(s) {
            list = list.child(rewind);
        }
        for branch in &s.tree {
            let id = branch.thread;
            let label = branch.origin.zip(branch.message).map_or_else(
                || "Original".into(),
                |(from, m)| format!("From #{from} · Message {m}"),
            );
            list = list
                .child(self.note(label))
                .child(
                    self.button(
                        format!("branch-{id}"),
                        &format!("#{id}"),
                        id == s.thread,
                        move |s| {
                            s.save_draft();
                            s.chat(id);
                        },
                    )
                    .w_full(),
                )
                .child(self.note(branch.title.clone()));
        }
        if s.tree.len() == 100
            && let Some(last) = s.tree.last()
        {
            let after = last.thread;
            list = list.child(self.button("tree-more", "More branches", false, move |s| {
                s.request(Query::Tree(s.thread, after));
            }));
        }
        if s.tree.first().is_none_or(|b| b.origin.is_some()) {
            list = list.child(self.button("tree-start", "First page", false, |s| {
                s.request(Query::Tree(s.thread, 0));
            }));
        }
        viewport(list)
    }

    pub fn editor(&self, s: &State, id: i64, version: i64) -> El {
        let message = s.transcript.messages.iter().find(|m| m.id == id);
        let max = if message.is_some_and(|m| m.role == "assistant") {
            2_097_152
        } else {
            crate::send_grace::MAX_PROMPT_BYTES
        };
        let unchanged = message.is_none_or(|m| m.body == s.edits.text);
        let mut page = col()
            .w_full()
            .grow(1.0)
            .gap(12.0)
            .child(self.note("Branches keep the original chat and share project files."))
            .child(
                self.field(&s.edits, "edit-body", "Message")
                    .w_full()
                    .grow(1.0)
                    .max_len(max)
                    .on_edit(|s: &mut State| &mut s.edits),
            );
        if message.is_some_and(|m| m.edited) {
            page = page.child(
                self.button("history", "Earlier versions", false, move |s| {
                    s.request(Query::Earlier(id, version, 1));
                })
                .w_full(),
            );
        }
        let user = message.is_some_and(|m| m.role == "user");
        let mut actions = row().w_full().gap(8.).flex_wrap().child(self.button(
            "fork",
            "Branch",
            false,
            move |s| {
                s.request(Query::Fork(id, version, s.edits.text.clone(), false));
            },
        ));
        if user || unchanged {
            actions = actions.child(self.button(
                "retry",
                if user {
                    "Resend on branch"
                } else {
                    "Regenerate on branch"
                },
                false,
                move |s| {
                    s.request(Query::Fork(id, version, s.edits.text.clone(), true));
                },
            ));
        }
        page.child(actions).child(
            self.button("save", "Save", true, move |s| {
                s.request(Query::Edit(id, version, s.edits.text.clone()));
            })
            .w_full()
            .disabled(unchanged || s.edits.text.trim().is_empty()),
        )
    }

    pub fn earlier(&self, id: i64, version: i64, prior: &crate::net::Revision) -> El {
        let depth = prior.depth;
        let mut navigation = row().w_full().gap(8.0);
        if depth < prior.total {
            navigation = navigation.child(self.button("older", "Older", false, move |s| {
                s.request(Query::Earlier(id, version, depth.saturating_add(1)));
            }));
        }
        if depth > 1 {
            navigation = navigation.child(self.button("newer", "Newer", false, move |s| {
                s.request(Query::Earlier(id, version, depth.saturating_sub(1)));
            }));
        }
        let number = prior.total.saturating_sub(depth).saturating_add(1);
        col()
            .w_full()
            .grow(1.0)
            .gap(12.0)
            .child(self.note(format!("Version {number} of {} in history", prior.total)))
            .child(viewport(
                pane("revision").child(
                    text(prior.body.clone())
                        .w_full()
                        .wrap_anywhere()
                        .font(self.font(16., 400.))
                        .color(self.text),
                ),
            ))
            .child(navigation)
    }
}
