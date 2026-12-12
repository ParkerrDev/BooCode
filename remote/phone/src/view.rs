use crate::{Page, Query, State, net::Message};
use rune::{
    Color, Cx, El, ScrollSpec, TextEdit, TextStyle, Tx, col, el, row, text, text_input, tok,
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
        let dark = cx.system_dark();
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
            primary: color("accent", if dark { Color::WHITE } else { Color::BLACK }),
            colors,
            body: TextStyle::new(17.0 * scale, 400.0),
            label: TextStyle::new(15.0 * scale, 600.0),
            title: TextStyle::new(27.0 * scale, 650.0),
        }
    }

    fn button(
        &self,
        key: impl Into<String>,
        name: &str,
        main: bool,
        action: impl Fn(&mut State) + 'static,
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
                    action(s);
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
            .child(self.note("Scan the pairing QR with Camera or connect manually."))
            .child(
                self.field(&s.server, "server", "https://computer.example")
                    .single_line()
                    .w_full()
                    .min_h(52.0)
                    .max_len(320)
                    .on_edit(|s: &mut State| &mut s.server),
            )
            .child(
                self.field(&s.key, "key", "Access key")
                    .single_line()
                    .secure()
                    .w_full()
                    .min_h(52.0)
                    .max_len(66)
                    .on_edit(|s: &mut State| &mut s.key),
            )
            .child(
                self.button(
                    "connect",
                    if s.busy { "Connecting…" } else { "Connect" },
                    true,
                    State::connect,
                )
                .w_full()
                .disabled(s.busy),
            )
            .child(self.note("Use a private HTTPS address. Disconnect to forget your key."))
    }

    fn projects(&self, s: &State) -> El {
        let mut list = scroll("projects", false);
        if !s.ws.control {
            list = list.child(self.note("Read only"));
        }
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
            for thread in s.ws.threads.iter().filter(|t| t.project == id) {
                list = list.child(self.thread_button(s, thread));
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

    fn thread_button(&self, s: &State, thread: &crate::net::Thread) -> El {
        let thread_id = thread.id;
        let title = if thread.title.is_empty() {
            "New thread"
        } else {
            &thread.title
        };
        let draft = if s.saved.contains_key(&thread_id) {
            " · Draft"
        } else {
            ""
        };
        let detail = format!("{} · {}{draft}", thread.provider, thread.status);
        col()
            .key(format!("thread-{thread_id}"))
            .role("button")
            .label(format!("{title}, {detail}"))
            .w_full()
            .padding(14.0)
            .gap(5.0)
            .fill(self.colors.card)
            .radius(13.0)
            .on_press(move |s: &mut State| {
                if !s.busy {
                    s.chat(thread_id);
                }
            })
            .child(
                text(title.to_owned())
                    .font(self.body)
                    .color(self.colors.text)
                    .max_lines(2),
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
        col().w_full().gap(5.0).py(7.0).child(header).child(
            text(m.body.clone())
                .font(self.body)
                .color(self.colors.text)
                .wrap_anywhere()
                .w_full(),
        )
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
            let note = if s.transcript.stopping {
                "Stopping…"
            } else {
                "Working…"
            };
            list = list.child(self.note(note));
        } else if s.transcript.messages.is_empty() && !s.busy {
            list = list.child(self.note("No messages yet"));
        }
        viewport(list)
    }

    fn chat(&self, s: &State) -> El {
        let mut page = col().grow(1.0).shrink().w_full().gap(8.0);
        if s.before != 0 || s.transcript.older.is_some() {
            page = page.child(self.history_controls(s));
        }
        page = page.child(self.message_list(s));
        if s.ws.control {
            let mut buttons = row().w_full().center_y().gap(8.0).child(self.button(
                "catalog",
                "Prompts",
                false,
                |s| s.request(Query::Catalog(String::new())),
            ));
            if let Some(t) = s.ws.threads.iter().find(|t| t.id == s.thread) {
                let project = t.project;
                buttons = buttons.child(self.button("delegate", "Delegate", false, move |s| {
                    s.page = Page::Provider(project, Some(s.thread));
                }));
            }
            if !s.transcript.running {
                buttons = buttons.child(
                    self.button("send", "Send", true, |s| {
                        s.request(Query::Run(s.thread, s.draft.text.clone()));
                    })
                    .disabled(s.draft.text.trim().is_empty())
                    .grow(1.0),
                );
            } else if let Some(turn) = s.transcript.turn.clone() {
                let id = s.thread;
                buttons = buttons.child(
                    self.button("stop", "Stop", true, move |s| {
                        s.request(Query::Stop(id, turn.clone()));
                    })
                    .grow(1.0),
                );
            }
            page = page
                .child(
                    self.field(&s.draft, "draft", "Message")
                        .w_full()
                        .h(78.0)
                        .max_len(131_072)
                        .on_edit(|s: &mut State| &mut s.draft),
                )
                .child(buttons);
        }
        page
    }

    fn prompt_results(&self, s: &State) -> El {
        let search = s.search.text.to_lowercase();
        let mut list = scroll("prompts", false);
        let mut matches = 0_usize;
        for (idx, prompt) in s.ws.prompts.iter().enumerate() {
            if prompt.to_lowercase().contains(&search) {
                matches = matches.saturating_add(1);
                list = list.child(
                    text(prompt.clone())
                        .key(format!("prompt-{idx}"))
                        .role("button")
                        .font(self.body)
                        .color(self.colors.text)
                        .max_lines(5)
                        .wrap_anywhere()
                        .w_full()
                        .padding(14.0)
                        .min_h(48.0)
                        .radius(13.0)
                        .fill(self.colors.card)
                        .on_press(move |s: &mut State, tx: &mut Tx| {
                            if let Some(prompt) = s.ws.prompts.get(idx) {
                                let mut draft = s.draft.text.clone();
                                if !draft.is_empty() {
                                    draft.push('\n');
                                }
                                draft.push_str(prompt);
                                if draft.len() > 131_072 {
                                    s.error = "Combined prompt is too long.".into();
                                    return;
                                }
                                s.draft = TextEdit::new(draft);
                                tx.blur();
                                s.page = Page::Chat;
                            }
                        }),
                );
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

    fn branches(&self, s: &State) -> El {
        let mut list = scroll("tree", false);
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
            131_072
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
    if matches!(s.page, Page::Projects | Page::Chat) {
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
    let (title, page) = match s.page {
        Page::Connect => ("pBrainCode", ui.connect(s)),
        Page::Projects => ("Projects", ui.projects(s)),
        Page::Provider(id, parent) => ("Choose a provider", ui.providers(s, id, parent)),
        Page::Chat => {
            let provider =
                s.ws.threads
                    .iter()
                    .find(|t| t.id == s.thread)
                    .map_or("Thread", |t| t.provider.as_str());
            (provider, ui.chat(s))
        }
        Page::Tree => ("Branches", ui.branches(s)),
        Page::Catalog => ("Insert prompt", ui.catalog(s)),
        Page::Editor(id, version) => match &s.prior {
            Some(prior) => ("Earlier versions", ui.earlier(id, version, prior)),
            None => ("Edit message", ui.editor(s, id, version)),
        },
        Page::Disconnect => (
            "Discard drafts?",
            ui.button(
                "disconnect",
                "Discard drafts and disconnect",
                true,
                State::disconnect,
            )
            .w_full(),
        ),
    };
    let heading = text(title.to_owned())
        .font(ui.title)
        .color(ui.colors.text)
        .max_lines(1)
        .shrink();
    root = root.child(
        row()
            .w_full()
            .center_y()
            .gap(12.0)
            .child(logo::brand(30.0, ui.primary))
            .child(heading),
    );
    if !s.error.is_empty() {
        root = root.child(ui.note(s.error.clone()));
    }
    root.child(page)
}
