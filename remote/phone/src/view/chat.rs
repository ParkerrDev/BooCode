//! A conversation: your words in bubbles, the agent's on the page.
use super::{Icon, Room, Style, computers::known_name, home::project_name, scroll, viewport};
use crate::{
    Page, Query, State, agents,
    aside::Sheet,
    net::{Attachment, Message},
};
use rune::{El, Haptic, TextEdit, Tx, col, el, row, text};
use rune_kit_core::{Markdown, MarkdownStyle};

impl Style<'_> {
    pub fn chat(&self, s: &State, room: Room) -> El {
        if self.native.is_some() {
            return self.native_chat(s, room);
        }
        let mut page = col()
            .w_full()
            .h_full()
            .pt(room.top)
            .pb(room.bottom.max(10.))
            .child(self.chat_bar(s));
        if s.recovery.failed {
            page =
                page.child(col().w_full().px(16.).child(
                    self.trouble("Drafts are not kept on this phone now. Send or copy them."),
                ));
        }
        if s.before != 0 || s.transcript.older.is_some() {
            page = page.child(self.history_bar(s));
        }
        page = page.child(self.message_list(s, room, (10., 14.)));
        if !s.error.is_empty() {
            page = page.child(col().w_full().px(12.).pb(8.).child(self.trouble(&s.error)));
        }
        page.children(self.looking(s))
            .children(s.ws.control.then(|| self.composer(s)))
    }

    fn chat_bar(&self, s: &State) -> El {
        let thread = s.ws.threads.iter().find(|t| t.id == s.thread);
        let id = s.thread;
        let title = thread.map_or("Thread", |t| match t.title.as_str() {
            "" => "New thread",
            title => title,
        });
        let under = |words: &str, ink| {
            self.words(words, 13., 500.)
                .color(ink)
                .max_lines(1)
                .truncate()
                .min_w(0.)
        };
        // The project, and the computer it is on to its right.
        let mut place = row().gap(8.).center_y().min_w(0.);
        if s.aside.offline {
            place = place.child(under("Reconnecting…", self.muted));
        } else {
            let project = thread.map_or("", |t| project_name(s, t.project));
            if !project.is_empty() {
                place = place.child(under(project, self.tone(project)).shrink());
            }
            if let Some(name) = known_name(s, crate::fleet::ids::slot(id)) {
                let mark = Icon::Devices.draw(13., self.muted);
                let name = under(name, self.muted).shrink();
                place = place.child(row().gap(4.).center_y().min_w(0.).child(mark).child(name));
            }
        }
        let names = col()
            .key("chat-title")
            .role("button")
            .label(format!("{title}, thread options"))
            .grow(1.)
            .min_w(0.)
            .shrink()
            .on_press(move |s: &mut State, tx: &mut Tx| s.show_sheet(Sheet::Thread(id), tx))
            .child(self.words(title, 16., 600.).max_lines(1).truncate())
            .child(place);
        row()
            .w_full()
            .h(54.)
            .px(14.)
            .gap(12.)
            .center_y()
            .child(self.round("back", "Back", Icon::Left, |s, _| s.back()))
            .child(names)
            .child(self.chat_tools(s))
    }

    /// What belongs to this thread, in its top right.
    fn chat_tools(&self, s: &State) -> El {
        let id = s.thread;
        let mut bar = row().h(44.).px(5.).center_y();
        if family(s) {
            bar = bar.child(self.tool_icon("agents", "Agents", Icon::Branch, |s, _| {
                s.open_agents();
            }));
        }
        let open = s.aside.tasks.iter().filter(|t| t.state != "done").count();
        let mut tasks = self.tool_icon("tasks", "Tasks", Icon::Tasks, |s, tx| {
            s.show_sheet(Sheet::Tasks, tx);
        });
        if open > 0 {
            tasks = tasks.child(self.words(open.to_string(), 13., 600.).pl(5.));
        }
        bar = bar.child(tasks).child(self.tool_icon(
            "more",
            "Thread options",
            Icon::More,
            move |s, tx| s.show_sheet(Sheet::Thread(id), tx),
        ));
        self.frost(bar, 22.)
    }

    fn tool_icon(
        &self,
        key: &str,
        name: &str,
        icon: Icon,
        action: impl Fn(&mut State, &mut Tx) + 'static,
    ) -> El {
        row()
            .key(key.to_owned())
            .role("button")
            .label(name.to_owned())
            .min_w(38.)
            .h(38.)
            .px(9.)
            .radius(19.)
            .center()
            .press_scale(0.95)
            .on_press(move |s: &mut State, tx: &mut Tx| {
                if !s.busy {
                    action(s, tx);
                }
            })
            .child(icon.draw(20., self.text))
    }

    fn history_bar(&self, s: &State) -> El {
        let jump = |key: &str, name: &str, before: i64| {
            self.button(key, name, false, move |s| {
                s.request(Query::Messages(s.thread, before));
            })
            .min_h(30.)
            .radius(15.)
        };
        let away = s.before != 0;
        let newer = s.newer.back().copied().filter(|_| away);
        row()
            .w_full()
            .px(16.)
            .pb(6.)
            .gap(8.)
            .justify_center()
            .children(s.transcript.older.map(|id| jump("older", "Older", id)))
            .children(newer.map(|id| jump("newer", "Newer", id)))
            .children(away.then(|| jump("latest", "Latest", 0)))
    }

    pub(super) fn message_list(&self, s: &State, room: Room, (top, bottom): (f32, f32)) -> El {
        let mut list = scroll("messages", true).px(18.).pt(top).gap(16.);
        if self.native.is_none() {
            list = list.scroll_edge_fade(14.);
        }
        let running = s.transcript.running;
        for msg in &s.transcript.messages {
            list = list.child(self.message(msg, s.ws.control && !running, room));
        }
        if running {
            list = list.child(self.activity(s));
        } else if s.transcript.messages.is_empty() && !s.busy {
            list = list.child(self.nothing(Icon::Chats, "No messages yet"));
        }
        // A row and not padding: the list follows its end only as rows grow, and
        // the keyboard makes this one grow.
        viewport(list.child(el().w_full().h((bottom - 16.).max(0.))))
    }

    fn message(&self, m: &Message, editable: bool, room: Room) -> El {
        let whole = col()
            .key(format!("message-{}-{}", m.id, m.version))
            .w_full()
            .gap(6.);
        match m.role.as_str() {
            "user" => {
                let bubble = col()
                    .max_w(room.width * 0.82)
                    .px(14.)
                    .py(9.)
                    .gap(6.)
                    .radius(20.)
                    .fill(self.bubble)
                    .child(
                        text(m.body.clone())
                            .font(self.font(16., 400.))
                            .color(self.text)
                            .wrap_anywhere()
                            .selectable(true),
                    )
                    .children(m.files.iter().take(100).map(|f| self.file_line(f)));
                whole
                    .items_end()
                    .child(bubble)
                    .child(self.message_tools(m, editable))
            }
            "assistant" => whole
                .child(self.prose(&m.body))
                .children(m.files.iter().take(100).map(|f| self.file_line(f)))
                .child(self.message_tools(m, editable)),
            _ => whole.child(self.trouble(&m.body)),
        }
    }

    pub fn prose(&self, body: &str) -> El {
        Markdown::new(body)
            .selectable(true)
            .wrap_code(true)
            .on_link_tx(|s: &mut State, url: &str, tx: &mut Tx| s.browse(url, tx))
            .render(
                &MarkdownStyle::neutral(self.dark)
                    .text(self.text)
                    .muted(self.muted)
                    .link(self.blue)
                    .body_font(self.font(16., 400.))
                    .heading_font(1, self.font(21., 600.))
                    .heading_font(2, self.font(18., 600.))
                    .heading_font(3, self.font(17., 600.))
                    .heading_font(4, self.font(16., 600.))
                    .code_block_font(self.font(13., 400.).mono())
                    .code_block(self.group, self.line)
                    .inline_code_bg(self.group)
                    .inline_code_text(self.text)
                    .rule(self.line)
                    .code_block_radius(12.),
            )
    }

    fn file_line(&self, file: &Attachment) -> El {
        let info = if file.available {
            super::tools::file_size(file.bytes)
        } else {
            "Unavailable".into()
        };
        row()
            .gap(6.)
            .center_y()
            .child(Icon::Clip.draw(13., self.muted))
            .child(
                self.small(format!("{} · {info}", file.name))
                    .min_w(0.)
                    .shrink()
                    .max_lines(1)
                    .truncate(),
            )
    }

    /// Small icons under a message, quiet until wanted.
    fn message_tools(&self, m: &Message, editable: bool) -> El {
        let (id, version) = (m.id, m.version);
        let icon = |key: String, name: &str, icon: Icon, act: fn(&mut State, i64, i64, &mut Tx)| {
            self.press(key, name, move |s, tx| act(s, id, version, tx))
                .w(30.)
                .h(26.)
                .center()
                .child(icon.draw(15., self.muted))
        };
        let mut bar = row().center_y().child(icon(
            format!("copy-{id}"),
            "Copy",
            Icon::Copy,
            |s, id, _, tx| {
                if let Some(m) = s.transcript.messages.iter().find(|m| m.id == id) {
                    tx.copy(m.body.clone());
                    tx.haptic(Haptic::Selection);
                }
            },
        ));
        if editable {
            bar = bar.child(icon(format!("edit-{id}"), "Edit", Icon::Edit, edit_message));
            if m.edited {
                bar = bar.child(icon(
                    format!("undo-{id}"),
                    "Undo edit",
                    Icon::UndoEdit,
                    |s, id, version, _| s.request(Query::Undo(id, version)),
                ));
            }
            if m.can_redo {
                bar = bar.child(icon(
                    format!("redo-{id}"),
                    "Redo edit",
                    Icon::Refresh,
                    |s, id, version, _| s.request(Query::Redo(id, version)),
                ));
            }
        }
        if m.edited {
            bar = bar.child(self.words("Edited", 12., 400.).color(self.muted).pl(4.));
        }
        bar
    }

    fn activity(&self, s: &State) -> El {
        let live = s.activity();
        let words = match live {
            Some(live) => live.summary(),
            None if s.transcript.stopping => "Stopping…".into(),
            None => "Working…".into(),
        };
        let status = row()
            .w_full()
            .gap(9.)
            .center_y()
            .child(self.pulse(8., self.blue))
            .child(self.small(words).grow(1.).min_w(0.).shrink().max_lines(2));
        let mut block = col().key("activity").w_full().gap(10.);
        if let Some(live) = live.filter(|l| !l.preview.is_empty()) {
            let lead = if live.clipped { "… " } else { "" };
            block = block.child(
                el().key("live-preview")
                    .w_full()
                    .child(self.prose(&format!("{lead}{}", live.preview))),
            );
        }
        block.child(status)
    }
}

/// This thread has agents, or is one of another thread.
pub fn family(s: &State) -> bool {
    s.project().is_some_and(|p| {
        let rows = agents::tree(&s.ws, p);
        rows.iter()
            .any(|a| a.thread.id == s.thread && (a.parent.is_some() || a.children.total > 0))
    })
}

impl State {
    /// Open a web page in the phone's browser.
    pub fn browse(&mut self, url: &str, tx: &mut Tx) {
        let web = url.starts_with("https://") || url.starts_with("http://");
        if web && tx.open_url(url).is_err() {
            self.error = "Could not open the page.".into();
        }
    }
}

fn edit_message(s: &mut State, id: i64, _: i64, _: &mut Tx) {
    if let Some(m) = s.transcript.messages.iter().find(|m| m.id == id) {
        s.edits = TextEdit::new(m.body.clone());
        s.page = Page::Editor(id, m.version);
    }
}
