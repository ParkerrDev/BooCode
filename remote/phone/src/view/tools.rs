//! The pages a conversation opens: its agents, requests, files and follow-ups.
use super::{
    Icon, Room, Style,
    apple::{Bar, Item},
    scroll, viewport,
};
use crate::{
    Page, Query, State,
    agents::{self, Agent},
};
use rune::{Align, El, PhotoRepresentation, col, el, row, text};

/// The way back, in the bar of an inner page.
pub fn back() -> Item {
    Item::new("back", "Back", |s, _| s.back()).icon(Icon::Left)
}

/// A list with room between its rows.
pub fn pane(key: &str) -> El {
    scroll(key, false).gap(10.).pt(6.).pb(24.)
}

impl Style<'_> {
    pub fn tool(&self, s: &State, room: Room) -> El {
        let (title, inner) = self.content(s);
        let mut page = col()
            .w_full()
            .h_full()
            .pt(room.top)
            .pb(room.bottom.max(12.))
            .child(self.tool_bar(s, title));
        if s.recovery.failed {
            page =
                page.child(col().w_full().px(16.).pb(8.).child(
                    self.trouble("Drafts are not kept on this phone now. Send or copy them."),
                ));
        }
        if !s.error.is_empty() {
            page = page.child(col().w_full().px(16.).pb(8.).child(self.trouble(&s.error)));
        }
        page.child(
            col()
                .w_full()
                .grow(1.)
                .min_h(0.)
                .shrink()
                .px(16.)
                .child(inner),
        )
    }

    fn tool_bar(&self, s: &State, title: &str) -> El {
        if self.native.is_some() {
            let again = Item::new("refresh", "Refresh", |s, _| s.request(Query::Projects));
            let trailing = (s.page == Page::Agents).then(|| again.icon(Icon::Refresh));
            let bar = Bar {
                title: title.into(),
                leading: vec![back()],
                trailing: trailing.into_iter().collect(),
                ..Bar::default()
            };
            return self.nav("tool/nav", &bar);
        }
        let end = if s.page == Page::Agents {
            self.round("refresh", "Refresh", Icon::Refresh, |s, _| {
                s.request(Query::Projects);
            })
        } else {
            el().w(44.)
        };
        row()
            .w_full()
            .h(54.)
            .px(14.)
            .gap(10.)
            .center_y()
            .child(self.round("back", "Back", Icon::Left, |s, _| s.back()))
            .child(
                self.words(title, 17., 600.)
                    .grow(1.)
                    .min_w(0.)
                    .shrink()
                    .max_lines(1)
                    .align(Align::Center),
            )
            .child(end)
    }

    fn content(&self, s: &State) -> (&'static str, El) {
        match s.page {
            Page::Agents => ("Agents", self.agents(s)),
            Page::Provider(project, parent) => ("New agent", self.providers(s, project, parent)),
            Page::Review => ("Approval", self.review(s)),
            Page::Files => ("Attachments", self.attachment_list(s)),
            Page::Tree => ("Branches", self.branches(s)),
            Page::Outbox => ("Queue", self.outbox(s)),
            Page::QueueEdit(opened) => ("Edit message", self.queue_editor(s, opened)),
            Page::Catalog => ("Prompts", self.catalog(s)),
            Page::Drafts => ("Saved drafts", self.project_drafts(s)),
            Page::DraftEditor => ("Edit draft", self.draft_editor(s)),
            Page::Editor(id, version) => match &s.prior {
                Some(prior) => ("Earlier versions", self.earlier(id, version, prior)),
                None => ("Edit message", self.editor(s, id, version)),
            },
            Page::Disconnect => ("Forget this computer?", self.farewell(s)),
            Page::Connect | Page::Projects | Page::Start | Page::Chat => ("", el()),
        }
    }

    /// Leaving while there is unsent work on the phone.
    fn farewell(&self, s: &State) -> El {
        let what = if s.queues.is_empty() {
            "The drafts on this phone will be deleted."
        } else {
            "The drafts and queued messages on this phone will be deleted."
        };
        col()
            .w_full()
            .gap(18.)
            .pt(10.)
            .child(self.note(what))
            .child(self.wide("disconnect", "Delete and forget", true, |s, _| {
                s.disconnect();
            }))
            .child(self.wide("stay", "Cancel", false, |s, _| s.back()))
    }

    fn agents(&self, s: &State) -> El {
        let mut list = pane("agents-list");
        let Some(project) = s.project() else {
            return viewport(list.child(self.note("Thread no longer listed on the computer.")));
        };
        let rows = agents::tree(&s.ws, project);
        let root = rows
            .iter()
            .find(|a| a.thread.id == s.thread)
            .map(|a| a.root);
        for agent in agents::visible(&rows, &s.folded, root) {
            list = list.child(self.agent_row(s, agent));
        }
        if !rows
            .iter()
            .any(|a| Some(a.root) == root && a.parent.is_some())
        {
            list = list.child(self.note(if s.ws.control {
                "Use Delegate in the chat to start a child agent."
            } else {
                "No child agents yet."
            }));
        }
        viewport(list)
    }

    fn agent_row(&self, s: &State, agent: &Agent<'_>) -> El {
        let id = agent.thread.id;
        let mut line = row().center_y().w_full();
        if agent.parent.is_some() {
            let inset = match agent.depth {
                1 => 0.,
                2 => 16.,
                _ => 32.,
            };
            let color = self.muted;
            line = line.pl(inset).child(
                col()
                    .w(16.)
                    .pb(18.)
                    .child(el().w(1.5).h(18.).fill(color))
                    .child(el().w(12.).h(1.5).fill(color)),
            );
        }
        let folded = s.folded.contains(&id);
        let current = s.page == Page::Agents && s.thread == id;
        let detail = agent_detail(s, agent, current, folded);
        line = line.child(self.thread_button(agent, detail, current));
        if agent.children.total > 0 {
            line = line
                .child(el().w(6.))
                .child(self.disclosure(id, folded, s.busy));
        }
        line.disabled(s.busy)
    }

    fn disclosure(&self, id: i64, folded: bool, busy: bool) -> El {
        const RIGHT: rune::Icon = rune::Icon {
            name: "Expand",
            view: 24.,
            body: r#"<path d="M9 6l6 6-6 6" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>"#,
        };
        const DOWN: rune::Icon = rune::Icon {
            name: "Collapse",
            view: 24.,
            body: r#"<path d="M6 9l6 6 6-6" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>"#,
        };
        let symbol = if folded { &RIGHT } else { &DOWN };
        el().key(format!("fold-{id}"))
            .role("button")
            .label(format!("{} agents under thread {id}", symbol.name))
            .w(46.)
            .h(46.)
            .center()
            .radius(16.)
            .fill(self.group)
            .disabled(busy)
            .on_press(move |s: &mut State| {
                if !s.busy && !s.folded.remove(&id) {
                    s.folded.insert(id);
                }
            })
            .child(rune::icon(symbol, 22.).color(self.text))
    }

    fn thread_button(&self, agent: &Agent<'_>, detail: String, current: bool) -> El {
        let thread = agent.thread;
        let id = thread.id;
        let title = if thread.title.is_empty() {
            "New thread"
        } else {
            &thread.title
        };
        let relation = agent
            .parent
            .map_or_else(String::new, |p| format!(", child of thread {p}"));
        let mut card = col()
            .key(format!("thread-{id}"))
            .role("button")
            .label(format!("{title}, thread {id}{relation}, {detail}"))
            .grow(1.)
            .min_w(0.)
            .shrink()
            .padding(14.)
            .gap(5.)
            .fill(self.group)
            .radius(16.)
            .on_press(move |s: &mut State| s.select_agent(id));
        if current {
            card = card.border(1.5, self.blue);
        }
        card.child(
            text(title.to_owned())
                .font(self.font(16., 400.))
                .color(self.text)
                .max_lines(2)
                .wrap_anywhere()
                .w_full(),
        )
        .child(self.note(detail))
    }

    fn providers(&self, s: &State, project: i64, parent: i64) -> El {
        let mut list = pane("providers");
        for p in &s.ws.providers {
            let name = p.name.clone();
            list = list.child(
                self.button(format!("choose-{name}"), &p.name, false, move |s| {
                    s.save_draft();
                    s.request(Query::Create(project, name.clone(), Some(parent)));
                })
                .w_full(),
            );
        }
        viewport(list)
    }

    fn review(&self, s: &State) -> El {
        let Some(request) = s.pending_review() else {
            return self.note("Go back to the conversation to check for new requests.");
        };
        let source = s.review_source();
        let list = pane("tool-request")
            .child(self.note(source).max_lines(3).truncate())
            .child(
                col()
                    .w_full()
                    .gap(8.)
                    .padding(14.)
                    .radius(16.)
                    .fill(self.group)
                    .child(self.note("Requested by the agent"))
                    .child(
                        text(crate::review::description(&request.what))
                            .key("request-text")
                            .font(self.font(16., 400.))
                            .w_full()
                            .wrap_anywhere()
                            .color(self.text),
                    ),
            )
            .child(self.note("Allow this request once on your computer?"));
        let answer = |key, label, allow: bool| {
            let ticket = request.ticket.clone();
            self.wide(key, label, allow, move |s, _| s.answer(&ticket, allow))
        };
        col()
            .w_full()
            .grow(1.)
            .min_h(0.)
            .shrink()
            .gap(10.)
            .child(viewport(list))
            .child(answer("allow-once", "Allow once", true))
            .child(answer("decline", "Decline", false))
    }

    fn outbox(&self, s: &State) -> El {
        let mut list = pane("queue-list");
        let Some(queue) = s.queue() else {
            return self.note("No queued messages");
        };
        list = list.child(self.note(s.queue_note()));
        for (i, body) in queue.items.iter().enumerate().take(8) {
            let number = i.saturating_add(1);
            let preview = format!("{number}. {}", body.preview(320));
            let actions = row()
                .w_full()
                .gap(8.)
                .flex_wrap()
                .child(
                    self.button(format!("earlier-{i}"), "Earlier", false, move |s| {
                        s.move_queued(i, true);
                    })
                    .opacity(if i == 0 { 0.4 } else { 1. })
                    .disabled(i == 0),
                )
                .child(
                    self.button(format!("later-{i}"), "Later", false, move |s| {
                        s.move_queued(i, false);
                    })
                    .opacity(if number >= queue.items.len() { 0.4 } else { 1. })
                    .disabled(number >= queue.items.len()),
                )
                .child(
                    self.button_tx(format!("edit-queued-{i}"), "Edit", true, move |s, tx| {
                        s.edit_queued(i, tx);
                    })
                    .grow(1.),
                )
                .child(
                    self.button_tx(format!("withdraw-{i}"), "Take back", false, move |s, tx| {
                        s.withdraw(i, tx);
                    })
                    .grow(1.),
                );
            list = list.child(
                col()
                    .w_full()
                    .gap(8.)
                    .py(6.)
                    .child(
                        text(preview)
                            .font(self.font(16., 400.))
                            .color(self.text)
                            .w_full()
                            .max_lines(5)
                            .wrap_anywhere(),
                    )
                    .child(actions),
            );
        }
        viewport(list)
    }

    fn queue_editor(&self, s: &State, opened: std::time::Instant) -> El {
        let item = s.editing_queued();
        let detail = match item.map(crate::files::Pending::parts) {
            None => "Queue changed. Copy your text and reopen the message.".to_owned(),
            Some([]) => "Saving keeps the queue paused.".to_owned(),
            Some([one]) => format!("Keeping {} · Queue paused", one.name),
            Some(files) => format!("Keeping {} files · Queue paused", files.len()),
        };
        let disabled = s.busy
            || item.is_none_or(|i| i.text() == s.edits.text)
            || s.edits.text.trim().is_empty();
        let editor = self
            .field(&s.edits, "queue-body", "Follow-up")
            .w_full()
            .grow(1.)
            .max_len(crate::send_grace::MAX_PROMPT_BYTES)
            .on_edit(|s: &mut State| &mut s.edits)
            .disabled(s.busy);
        let save = Item::new("queue-save", "Save changes", move |s, _| {
            s.save_queued(opened);
        });
        col()
            .w_full()
            .grow(1.)
            .gap(12.)
            .child(self.note(detail))
            .child(editor)
            .child(self.last(save.when("off", disabled)))
    }

    fn pickers(&self, s: &State) -> El {
        let files = Item::new("pick-files", "Files", |s, tx| s.pick(None, tx));
        let photos = Item::new("pick-photos", "Photos", |s, tx| {
            s.pick(Some(PhotoRepresentation::Compatible), tx);
        });
        let mut all = vec![files, photos];
        if s.files.originals {
            all.push(Item::new("originals", "Choose originals", |s, tx| {
                s.pick(Some(PhotoRepresentation::Current), tx);
            }));
        }
        self.buttons("tool/pickers", all)
    }

    fn attachment_list(&self, s: &State) -> El {
        let mut list = pane("attached");
        for (index, part) in s.selected().iter().enumerate().take(crate::upload::COUNT) {
            let details = col()
                .grow(1.)
                .shrink()
                .gap(3.)
                .child(
                    text(part.name.clone())
                        .font(self.font(16., 400.))
                        .color(self.text)
                        .max_lines(3)
                        .wrap_anywhere()
                        .w_full(),
                )
                .child(self.note(file_size(part.bytes)));
            list = list.child(
                row()
                    .key(format!("selected-{index}"))
                    .w_full()
                    .center_y()
                    .gap(8.)
                    .py(6.)
                    .child(details)
                    .child(self.button(
                        format!("remove-file-{index}"),
                        "Remove",
                        false,
                        move |s| s.remove_file(index),
                    )),
            );
        }
        let note = if s.busy {
            "Copying to this phone…"
        } else {
            "Up to 16 files, 50 MiB total. Photos up to 10 MiB each. Files stay on this phone until you send."
        };
        let list = viewport(list.child(self.note(note).key("attachment-note")));
        let pickers = s.can_attach().then(|| self.pickers(s));
        col()
            .w_full()
            .grow(1.)
            .min_h(0.)
            .shrink()
            .gap(6.)
            .children(pickers)
            .child(list)
    }
}

fn agent_detail(s: &State, a: &Agent<'_>, current: bool, folded: bool) -> String {
    let thread = a.thread;
    let status = if a.review {
        "Review requested"
    } else {
        &thread.status
    };
    let mut detail = vec![format!("{} · {status}", thread.provider)];
    if current {
        detail.insert(0, "Here".into());
    }
    if s.saved.contains_key(&thread.id) || (current && !s.draft.text.is_empty()) {
        detail.push("Draft".into());
    }
    if let Some(q) = s.queues.get(&thread.id) {
        detail.push(format!("{} paused", q.items.len()));
    }
    if a.depth >= 3 {
        detail.push(format!("#{}", thread.id));
    }
    if a.depth > 3
        && let Some(parent) = a.parent
    {
        detail.push(format!("From #{parent}"));
    }
    if folded && a.children.total > 0 {
        let n = a.children.total;
        detail.push(format!("{n} {}", if n == 1 { "agent" } else { "agents" }));
        if a.children.running > 0 {
            detail.push(format!("{} running", a.children.running));
        }
        if a.children.reviews > 0 {
            detail.push(format!("{} to review", a.children.reviews));
        }
    }
    detail.join(" · ")
}

pub fn file_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{} KiB", bytes.div_ceil(1024))
    } else {
        let tenths = bytes.saturating_mul(10).saturating_add(524_288) / 1_048_576;
        format!("{}.{} MiB", tenths / 10, tenths % 10)
    }
}
