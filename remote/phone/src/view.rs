use crate::{
    Page, Query, State,
    agents::{self, Agent},
    net::{DraftOperation, Message},
};
use rune::{
    Color, Cx, El, PhotoRepresentation, ScrollSpec, TextEdit, TextStyle, Tx, col, el, row, text,
    text_input, tok,
};

#[path = "../../../assets/brand.rs"]
mod logo;

struct Style {
    colors: tok::Theme,
    primary: Color,
    body: TextStyle,
    label: TextStyle,
    title: TextStyle,
}

impl Style {
    fn new(cx: &Cx<State>, state: &State) -> Self {
        let dark = state.ws.palette.is_empty() || cx.system_dark();
        let scale = cx.system_text_scale().clamp(0.9, 1.5);
        let mut colors = tok::theme(dark);
        let color = |key: &str, fallback| {
            state
                .ws
                .palette
                .get(key)
                .copied()
                .filter(|v| *v <= 0x00ff_ffff)
                .map_or(fallback, Color::srgb)
        };
        colors.bg = color("background", if dark { Color::BLACK } else { colors.bg });
        colors.card = color("surface", colors.card);
        colors.card_border = color("line", colors.card_border);
        colors.text = color("text", colors.text);
        colors.text_secondary = color("muted", colors.text_secondary);
        Self {
            primary: color(
                "accent",
                if dark {
                    Color::srgb(0x00f2_2980)
                } else {
                    Color::BLACK
                },
            ),
            colors,
            body: TextStyle::new(17.0 * scale, 400.0),
            label: TextStyle::new(15.0 * scale, 500.0),
            title: TextStyle::new(27.0 * scale, 600.0),
        }
    }

    fn button(
        &self,
        key: impl Into<String>,
        name: &str,
        main: bool,
        action: impl Fn(&mut State) + 'static,
    ) -> El {
        self.button_tx(key, name, main, move |s, _| action(s))
    }

    fn button_tx(
        &self,
        key: impl Into<String>,
        name: &str,
        main: bool,
        action: impl Fn(&mut State, &mut Tx) + 'static,
    ) -> El {
        let fg = if main {
            if self.primary.luminance() > 0.179 {
                Color::BLACK
            } else {
                Color::WHITE
            }
        } else {
            self.colors.text
        };
        let bg = if main { self.primary } else { self.colors.card };
        el().key(key.into())
            .label(name.to_owned())
            .role("button")
            .min_h(46.0)
            .px(13.0)
            .py(10.0)
            .center()
            .radius(13.0)
            .fill(bg)
            .on_press(move |s: &mut State, tx: &mut Tx| {
                if !s.busy {
                    tx.blur();
                    action(s, tx);
                }
            })
            .child(text(name.to_owned()).font(self.label).color(fg))
    }

    fn note(&self, body: impl Into<String>) -> El {
        text(body.into())
            .font(self.label)
            .color(self.colors.text_secondary)
            .w_full()
            .wrap_anywhere()
    }

    fn field(&self, edit: &TextEdit, key: &str, label: &str) -> El {
        text_input(edit, self.body)
            .key(key.to_owned())
            .label(label.to_owned())
            .color(self.colors.text)
            .placeholder(label.to_owned(), self.colors.text_secondary)
            .padding(13.0)
            .radius(13.0)
            .fill(self.colors.card)
            .border(1.0, self.colors.card_border)
    }

    fn paired(&self, s: &State) -> El {
        if s.busy {
            return self.note("Loading workspace…");
        }
        col()
            .w_full()
            .gap(12.)
            .child(self.note("Paired. Retry loading your workspace without scanning another code."))
            .child(
                self.button("retry-workspace", "Retry", true, State::connect)
                    .w_full(),
            )
            .child(
                self.button("disconnect", "Disconnect", false, State::disconnect)
                    .w_full(),
            )
    }

    fn connect(&self, s: &State) -> El {
        if s.paired() {
            return self.paired(s);
        }
        if s.busy && s.gateway.is_none() {
            return self.note("Updating connection…");
        }
        if let Some(link) = &s.invitation {
            let mut fields = col()
                .w_full()
                .gap(12.)
                .child(self.note(format!("Pair for {} access", link.scope.name())))
                .child(self.note(format!("Local · {}", link.local)));
            if link.scope == crate::link::Scope::Control {
                fields = fields.child(self.note("Control lets this phone edit messages, run agents and review their tool requests when enabled."));
            }
            if let Some(secondary) = &link.fallback {
                fields = fields.child(self.note(format!("If offline · {secondary}")));
            }
            return fields
                .child(
                    self.button("pair", "Pair with computer", true, State::connect)
                        .w_full(),
                )
                .child(
                    self.button("cancel-pair", "Cancel", false, |s| s.invitation = None)
                        .w_full(),
                );
        }
        col()
            .w_full()
            .gap(12.0)
            .key("scan-qr")
            .child(self.note("Pair your computer"))
            .child(self.note("Open the pairing QR on your computer. Scan it with iPhone Camera, then tap the BooCode link."))
            .child(self.note("In Settings › Devices, choose View only or Control from phone. Both devices need the same network."))
    }

    fn projects(&self, s: &State) -> El {
        let mut list = scroll("projects", false);
        if !s.ws.control {
            list = list.child(self.note("Read only"));
        }
        let mut projects = agents::projects(&s.ws);
        for project in &s.ws.projects {
            let id = project.id;
            list = list.child(
                text(project.name.clone())
                    .font(self.body)
                    .color(self.colors.text)
                    .pt(8.0),
            );
            if s.ws.control {
                list = list.child(
                    self.button(format!("new-{id}"), "New thread", true, move |s| {
                        s.page = Page::Provider(id, None);
                    })
                    .w_full(),
                );
            }
            let rows = projects.remove(&id).unwrap_or_default();
            for agent in agents::visible(&rows, &s.folded, None) {
                list = list.child(self.agent_row(s, agent));
            }
        }
        list = list.child(self.note("Providers").pt(12.0));
        for provider in &s.ws.providers {
            let mut entry = col()
                .w_full()
                .gap(5.0)
                .padding(14.0)
                .radius(13.0)
                .fill(self.colors.card)
                .child(
                    text(provider.name.clone())
                        .font(self.body)
                        .color(self.colors.text),
                )
                .child(
                    self.note(
                        provider
                            .usage
                            .as_deref()
                            .or(provider.usage_status.as_deref())
                            .unwrap_or("Usage unavailable"),
                    ),
                );
            if let Some(reset) = &provider.reset {
                entry = entry.child(self.note(reset.clone()));
            }
            list = list.child(entry);
        }
        viewport(list)
    }

    fn agents(&self, s: &State) -> El {
        let mut list = scroll("agents-list", false);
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
            let color = self.colors.text_secondary;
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
            .radius(13.)
            .fill(self.colors.card)
            .disabled(busy)
            .on_press(move |s: &mut State| {
                if !s.busy && !s.folded.remove(&id) {
                    s.folded.insert(id);
                }
            })
            .child(rune::icon(symbol, 22.).color(self.colors.text))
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
            .fill(self.colors.card)
            .radius(13.)
            .on_press(move |s: &mut State| s.select_agent(id));
        if current {
            card = card.border(1.5, self.primary);
        }
        card.child(
            text(title.to_owned())
                .font(self.body)
                .color(self.colors.text)
                .max_lines(2)
                .wrap_anywhere()
                .w_full(),
        )
        .child(self.note(detail))
    }

    fn providers(&self, s: &State, project: i64, parent: Option<i64>) -> El {
        let mut list = scroll("providers", false);
        for p in &s.ws.providers {
            let name = p.name.clone();
            list = list.child(
                self.button(format!("choose-{name}"), &p.name, false, move |s| {
                    if parent.is_some() {
                        s.save_draft();
                    }
                    s.request(Query::Create(project, name.clone(), parent));
                })
                .w_full(),
            );
        }
        viewport(list)
    }

    fn message(&self, m: &Message, editable: bool) -> El {
        let id = m.id;
        let version = m.version;
        let sender = match m.role.as_str() {
            "user" => "You",
            "assistant" => "Agent",
            _ => "Error",
        };
        let label = if m.edited {
            format!("{sender} · Edited")
        } else {
            sender.to_string()
        };
        let mut header = row()
            .w_full()
            .gap(8.0)
            .center_y()
            .child(self.note(label).grow(1.0).shrink());
        if editable {
            if m.edited {
                header = header.child(self.button(format!("undo-{id}"), "Undo", false, move |s| {
                    s.request(Query::Undo(id, version));
                }));
            }
            if m.can_redo {
                header = header.child(self.button(format!("redo-{id}"), "Redo", false, move |s| {
                    s.request(Query::Redo(id, version));
                }));
            }
            header = header.child(self.button(format!("edit-{id}"), "Edit", false, move |s| {
                if let Some(msg) = s.transcript.messages.iter().find(|msg| msg.id == id) {
                    s.edits = TextEdit::new(msg.body.clone());
                    s.page = Page::Editor(id, msg.version);
                }
            }));
        }
        let mut bubble = col().w_full().gap(5.0).py(7.0).child(header).child(
            text(m.body.clone())
                .font(self.body)
                .color(self.colors.text)
                .wrap_anywhere()
                .w_full(),
        );
        for file in m.files.iter().take(100) {
            let info = if file.available {
                file_size(file.bytes)
            } else {
                "Unavailable".into()
            };
            bubble = bubble.child(self.note(format!("{} · {info}", file.name)));
        }
        bubble
    }

    fn history_controls(&self, s: &State) -> El {
        let mut bar = row().w_full().gap(8.0).center_y();
        if let Some(before) = s.transcript.older {
            bar = bar.child(self.button("older", "Older", false, move |s| {
                s.request(Query::Messages(s.thread, before));
            }));
        }
        if s.before != 0 {
            bar = bar.child(el().grow(1.0));
            if let Some(before) = s.newer.back().copied() {
                bar = bar.child(self.button("newer", "Newer", false, move |s| {
                    s.request(Query::Messages(s.thread, before));
                }));
            }
            bar = bar.child(self.button("latest", "Latest", false, |s| {
                s.request(Query::Messages(s.thread, 0));
            }));
        }
        bar
    }

    fn message_list(&self, s: &State) -> El {
        let mut list = scroll("messages", true);
        let running = s.transcript.running;
        for msg in &s.transcript.messages {
            list = list.child(self.message(msg, s.ws.control && !running));
        }
        if running {
            list = list.child(self.activity(s));
        } else if s.transcript.messages.is_empty() && !s.busy {
            list = list.child(self.note("No messages yet"));
        }
        viewport(list)
    }

    fn activity(&self, s: &State) -> El {
        let Some(live) = s.activity() else {
            return self.note(if s.transcript.stopping {
                "Stopping…"
            } else {
                "Working…"
            });
        };
        let mut block = col().w_full().gap(6.).child(self.note(live.summary()));
        if !live.preview.is_empty() {
            let prefix = if live.clipped { "… " } else { "" };
            if live.tools > 0 || live.waiting {
                block = block.child(self.note("Live preview"));
            }
            block = block.child(
                text(format!("{prefix}{}", live.preview))
                    .key("live-preview")
                    .font(self.body)
                    .color(self.colors.text)
                    .w_full()
                    .wrap_anywhere(),
            );
        }
        block
    }

    fn review(&self, s: &State) -> El {
        let Some(request) = s.pending_review() else {
            return self.note("Go back to the conversation to check for new requests.");
        };
        let source = s.review_source();
        let mut list = scroll("tool-request", false)
            .child(self.note(source).max_lines(3).truncate())
            .child(
                col()
                    .w_full()
                    .gap(8.)
                    .padding(14.)
                    .radius(13.)
                    .fill(self.colors.card)
                    .child(self.note("Requested by the agent"))
                    .child(
                        text(crate::review::description(&request.what))
                            .key("request-text")
                            .font(self.body)
                            .w_full()
                            .wrap_anywhere()
                            .color(self.colors.text),
                    ),
            )
            .child(self.note("Allow this request once on your computer?"));
        for (key, label, allow) in [
            ("allow-once", "Allow once", true),
            ("decline", "Decline", false),
        ] {
            let ticket = request.ticket.clone();
            list = list.child(
                self.button(key, label, allow, move |s| s.answer(&ticket, allow))
                    .w_full(),
            );
        }
        viewport(list)
    }

    fn pending_send(&self, held: &crate::unsend::Held) -> El {
        let started = held.started;
        let preview = col()
            .w_full()
            .gap(4.)
            .padding(12.)
            .min_h(78.)
            .fill(self.colors.card)
            .radius(13.)
            .child(self.note(format!("Sending in {}s", held.seconds)))
            .child(
                text(held.item.preview(180))
                    .font(self.body)
                    .color(self.colors.text)
                    .w_full()
                    .max_lines(1),
            );
        let actions = row()
            .w_full()
            .gap(8.)
            .flex_wrap()
            .child(
                self.button("send-now", "Send now", false, move |s| s.send_now(started))
                    .grow(1.),
            )
            .child(
                self.button_tx("undo-send", "Undo send", true, State::undo_send)
                    .grow(1.),
            );
        col()
            .key(format!("pending-{started:?}"))
            .w_full()
            .gap(8.)
            .child(preview)
            .child(actions)
    }

    fn queue_strip(&self, queue: &crate::outbox::Queue, changed: bool) -> El {
        let count = queue.items.len();
        let last = count.saturating_sub(1);
        let toggle = if queue.running { "Pause" } else { "Resume" };
        let state = if queue.running { "queued" } else { "paused" };
        let label = if changed {
            format!("Review {count} paused")
        } else {
            format!("{count} {state}")
        };
        let mut strip = row().w_full().center_y().gap(6.).flex_wrap().child(
            self.button("follow-ups", &label, false, State::review_queue)
                .grow(1.),
        );
        if !changed {
            strip = strip.child(self.button("toggle-queue", toggle, false, State::toggle_queue));
        }
        strip.child(
            self.button_tx("withdraw-last", "Undo", false, move |s, tx| {
                s.withdraw(last, tx);
            }),
        )
    }

    fn outbox(&self, s: &State) -> El {
        let mut list = scroll("queue-list", false);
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
                            .font(self.body)
                            .color(self.colors.text)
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
        let save = self
            .button("queue-save", "Save changes", true, move |s| {
                s.save_queued(opened);
            })
            .disabled(disabled)
            .opacity(if disabled { 0.45 } else { 1. })
            .w_full();
        col()
            .w_full()
            .grow(1.)
            .gap(12.)
            .child(self.note(detail))
            .child(editor)
            .child(save)
    }

    fn compose_actions(&self, s: &State) -> El {
        let mut buttons = row()
            .w_full()
            .center_y()
            .gap(8.0)
            .flex_wrap()
            .child(self.button("catalog", "Prompts", false, |s| {
                s.request(Query::Catalog(String::new()));
            }));
        let queue = s.can_queue() && (!s.draft.text.is_empty() || s.queue().is_some());
        if !queue
            && s.queue().is_none()
            && let Some(project) = s.project()
        {
            buttons = buttons.child(self.button("delegate", "Delegate", false, move |s| {
                s.pause_queue();
                s.page = Page::Provider(project, Some(s.thread));
            }));
        }
        if s.transcript.running
            && let Some(turn) = s.transcript.turn.clone()
        {
            let id = s.thread;
            buttons = buttons.child(
                self.button(
                    "stop",
                    "Stop",
                    !queue && s.pending_review().is_none(),
                    move |s| {
                        s.request(Query::Stop(id, turn.clone()));
                    },
                )
                .grow(1.0),
            );
        }
        let action = if queue {
            self.button("queue", "Queue", true, State::enqueue)
        } else if s.can_send_separately() {
            self.button("send-draft", "Send draft", true, State::hold_send)
        } else if !s.transcript.running && !s.transcript.stopping && s.queue().is_none() {
            self.button("send", "Send", true, State::hold_send)
        } else {
            return buttons;
        };
        let disabled = s.busy || s.draft.text.trim().is_empty();
        buttons.child(
            action
                .opacity(if disabled { 0.45 } else { 1. })
                .disabled(disabled)
                .grow(1.),
        )
    }

    fn picker_actions(&self) -> El {
        row()
            .key("picker-actions")
            .w_full()
            .center_y()
            .gap(10.)
            .child(
                self.button_tx("pick-files", "Files", false, |s, tx| s.pick(None, tx))
                    .grow(1.),
            )
            .child(
                self.button_tx("pick-photos", "Photos", false, |s, tx| {
                    s.pick(Some(PhotoRepresentation::Compatible), tx);
                })
                .grow(1.),
            )
    }

    fn attachment_list(&self, s: &State) -> El {
        let mut list = scroll("attached", false);
        if s.can_attach() {
            list = list.child(self.picker_actions());
            if s.files.originals {
                list = list.child(
                    self.button_tx("originals", "Choose originals", false, |s, tx| {
                        s.pick(Some(PhotoRepresentation::Current), tx);
                    })
                    .w_full(),
                );
            }
        }
        for (index, part) in s.selected().iter().enumerate().take(crate::upload::COUNT) {
            let details = col()
                .grow(1.)
                .shrink()
                .gap(3.)
                .child(
                    text(part.name.clone())
                        .font(self.body)
                        .color(self.colors.text)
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
        viewport(list.child(self.note(note).key("attachment-note")))
    }

    fn composer(&self, s: &State) -> El {
        let mut line = row().key("phone-composer").w_full().gap(8.).center_y();
        if s.can_attach() || !s.selected().is_empty() {
            let label = if s.selected().is_empty() {
                "+".to_owned()
            } else {
                format!("+{}", s.selected().len())
            };
            line = line.child(
                self.button_tx("attach", &label, false, |s, tx| {
                    s.pause_queue();
                    s.page = Page::Files;
                    tx.blur();
                })
                .w(48.)
                .h(48.)
                .label("Attachments"),
            );
        }
        line.child(
            self.field(&s.draft, "draft", "Message")
                .grow(1.)
                .shrink()
                .h(78.)
                .max_len(crate::send_grace::MAX_PROMPT_BYTES)
                .on_edit(|s: &mut State| &mut s.draft)
                .on_input_change(State::defer_draft),
        )
    }

    fn chat(&self, s: &State) -> El {
        let mut page = col().grow(1.0).shrink().w_full().gap(8.0);
        if s.before != 0 || s.transcript.older.is_some() {
            page = page.child(self.history_controls(s));
        }
        page = page.child(self.message_list(s));
        if s.ws.control {
            if let Some(held) = &s.held {
                return page.child(self.pending_send(held));
            }
            if let Some(request) = s.pending_review() {
                let ticket = request.ticket.clone();
                page = page.child(
                    self.button("review-tool", "Review tool request", true, move |s| {
                        s.open_review(&ticket);
                    })
                    .w_full(),
                );
            }
            if let Some(queue) = s.queue() {
                page = page.child(self.queue_strip(queue, s.queue_changed()));
            }
            if let Some(first) = s.selected().first() {
                let extra = s.selected().len().saturating_sub(1);
                let name = if extra == 0 {
                    first.name.clone()
                } else {
                    format!("{} and {extra} more", first.name)
                };
                page = page.child(
                    self.note(name)
                        .key("attached-summary")
                        .max_lines(1)
                        .truncate(),
                );
            }
            page = page.child(self.composer(s)).child(self.compose_actions(s));
        }
        page
    }

    fn insert_row(&self, key: String, body: &str, idx: usize) -> El {
        text(body.chars().take(320).collect::<String>())
            .key(key)
            .role("button")
            .font(self.body)
            .color(self.colors.text)
            .max_lines(5)
            .wrap_anywhere()
            .w_full()
            .padding(14.)
            .min_h(48.)
            .radius(13.)
            .fill(self.colors.card)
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

    fn draft_editor(&self, s: &State) -> El {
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

    fn project_drafts(&self, s: &State) -> El {
        let mut list = scroll("saved-drafts", false);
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
        let mut list = scroll("prompts", false);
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

    fn catalog(&self, s: &State) -> El {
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
                    s.request(Query::Catalog(s.search.text.clone()));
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
                .font(self.body).color(self.colors.text).max_lines(3).wrap_anywhere().w_full())
            .child(self.button("rewind", label, false, move |s| {
                if s.thread == target.thread && s.transcript.rewind.as_ref() == Some(&target) {
                    s.request(Query::Rewind(target.clone()));
                }
            }).w_full()))
    }

    fn branches(&self, s: &State) -> El {
        let mut list = scroll("tree", false);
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

    fn editor(&self, s: &State, id: i64, version: i64) -> El {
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

    fn earlier(&self, id: i64, version: i64, prior: &crate::net::Revision) -> El {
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
                scroll("revision", false).child(
                    text(prior.body.clone())
                        .w_full()
                        .wrap_anywhere()
                        .font(self.body)
                        .color(self.colors.text),
                ),
            ))
            .child(navigation)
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

// UIKit needs a stationary clipping box even while Rune translates the list.
fn viewport(list: El) -> El {
    col()
        .role("group")
        .a11y_clip()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .shrink()
        .child(list.a11y_omit_bounds())
}

fn scroll(key: &str, stick_bottom: bool) -> El {
    col()
        .key(key.to_owned())
        .w_full()
        .grow(1.0)
        .shrink()
        .gap(10.0)
        .scroll(ScrollSpec { stick_bottom })
        .scroll_edge_fade(8.0)
}

fn navigation(s: &State, ui: &Style) -> El {
    let action = if s.page == Page::Projects {
        "Disconnect"
    } else {
        "Back"
    };
    let mut nav =
        row()
            .w_full()
            .gap(10.0)
            .center_y()
            .child(ui.button("back", action, false, State::back));
    if s.page == Page::Chat && s.ws.control {
        nav = nav.child(ui.button("branches", "Branches", false, |s| {
            s.request(Query::Tree(s.thread, 0));
        }));
    }
    if matches!(s.page, Page::Projects | Page::Chat | Page::Agents) {
        nav = nav.child(el().grow(1.0)).child(ui.button(
            "refresh",
            if s.busy { "Loading…" } else { "Refresh" },
            false,
            |s| {
                if s.page == Page::Chat {
                    s.reload();
                } else {
                    s.request(Query::Projects);
                }
            },
        ));
    }
    nav
}

pub fn screen(s: &State, cx: &mut Cx<State>) -> El {
    let ui = Style::new(cx, s);
    let [top, right, bottom, left] = cx.safe_area();
    let mut root = col()
        .w_full()
        .h_full()
        .pt(12.0 + top)
        .pr(18.0 + right)
        .pb(12.0 + bottom.max(cx.keyboard_inset()))
        .pl(18.0 + left)
        .fill(ui.colors.bg)
        .gap(12.0);
    if s.page != Page::Connect {
        root = root.child(navigation(s, &ui));
    }
    let (title, page) = content(s, &ui);
    let heading = text(title.to_owned())
        .font(ui.title)
        .color(ui.colors.text)
        .max_lines(1)
        .shrink();
    let mut header = row()
        .w_full()
        .center_y()
        .gap(12.0)
        .child(logo::brand(30.0, None))
        .child(heading);
    if s.page == Page::Chat && s.held.is_none() {
        header = header.child(el().grow(1.)).child(ui.button(
            "agents",
            "Agents",
            false,
            State::open_agents,
        ));
    }
    root = root.child(header);
    if s.recovery.failed {
        root = root.child(ui.note("Draft recovery unavailable. Save a copy before leaving."));
    }
    if !s.error.is_empty() {
        root = root.child(ui.note(s.error.clone()));
    }
    root.child(page)
}

fn content<'a>(s: &'a State, ui: &Style) -> (&'a str, El) {
    match s.page {
        Page::Connect => ("BooCode", ui.connect(s)),
        Page::Projects => ("Projects", ui.projects(s)),
        Page::Agents => ("Agents", ui.agents(s)),
        Page::Provider(id, parent) => ("Choose a provider", ui.providers(s, id, parent)),
        Page::Chat => {
            let provider =
                s.ws.threads
                    .iter()
                    .find(|t| t.id == s.thread)
                    .map_or("Thread", |t| t.provider.as_str());
            (provider, ui.chat(s))
        }
        Page::Review => ("Tool request", ui.review(s)),
        Page::Files => ("Attachments", ui.attachment_list(s)),
        Page::Tree => ("Branches", ui.branches(s)),
        Page::Outbox => ("Follow-ups", ui.outbox(s)),
        Page::QueueEdit(opened) => ("Edit follow-up", ui.queue_editor(s, opened)),
        Page::Catalog => ("Insert prompt", ui.catalog(s)),
        Page::Drafts => ("Project drafts", ui.project_drafts(s)),
        Page::DraftEditor => ("Edit project draft", ui.draft_editor(s)),
        Page::Editor(id, version) => match &s.prior {
            Some(prior) => ("Earlier versions", ui.earlier(id, version, prior)),
            None => ("Edit message", ui.editor(s, id, version)),
        },
        Page::Disconnect => (
            if s.queues.is_empty() {
                "Discard drafts?"
            } else {
                "Discard drafts and queues?"
            },
            ui.button(
                "disconnect",
                "Discard drafts and disconnect",
                true,
                State::disconnect,
            )
            .w_full(),
        ),
    }
}

fn file_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{} KiB", bytes.div_ceil(1024))
    } else {
        let tenths = bytes.saturating_mul(10).saturating_add(524_288) / 1_048_576;
        format!("{}.{} MiB", tenths / 10, tenths % 10)
    }
}
