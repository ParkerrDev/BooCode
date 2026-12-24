//! Where a message is written, for an open thread and for a new one.
use super::{Icon, Room, Style, home::project_name};
use crate::{
    Page, Query, State,
    aside::{Next, Sheet},
    outbox::Queue,
    send_grace::MAX_PROMPT_BYTES,
    unsend::Held,
};
use rune::{Align, El, ScrollSpec, TextEdit, Tx, auto_grow, col, el, row, text, text_input};

const LINES: usize = 7;

impl Style {
    fn words_field(&self, edit: &TextEdit, key: &str, hint: &str) -> El {
        text_input(edit, self.font(16., 400.))
            .key(key.to_owned())
            .label(hint.to_owned())
            .color(self.text)
            .placeholder(hint.to_owned(), self.muted)
            .w_full()
            .max_len(MAX_PROMPT_BYTES)
    }

    /// The glass card: words on top, tools under them.
    fn card(&self, field: El, tools: El) -> El {
        col()
            .key("phone-composer")
            .w_full()
            .padding(8.)
            .gap(6.)
            .radius(26.)
            .fill(self.composer)
            .border(0.5, self.line)
            .child(
                row()
                    .w_full()
                    .pl(8.)
                    .gap(4.)
                    .child(
                        col()
                            .grow(1.)
                            .flex_basis(0.)
                            .min_w(0.)
                            .pt(6.)
                            .child(auto_grow(field, 1, LINES)),
                    )
                    .child(
                        self.press("expand", "Write on the whole screen", State::write_large)
                            .w(32.)
                            .h(32.)
                            .center()
                            .child(Icon::Expand.draw(16., self.muted)),
                    ),
            )
            .child(tools)
    }

    fn mini(
        &self,
        key: &str,
        name: &str,
        icon: Icon,
        action: impl Fn(&mut State, &mut Tx) + 'static,
    ) -> El {
        self.press(key, name, action)
            .w(36.)
            .h(36.)
            .center()
            .radius(18.)
            .child(icon.draw(20., self.muted))
    }

    /// The round button that sends.
    fn go(
        &self,
        key: &str,
        (name, icon): (&str, Icon),
        ready: bool,
        action: impl Fn(&mut State, &mut Tx) + 'static,
    ) -> El {
        self.press(key, name, action)
            .w(36.)
            .h(36.)
            .center()
            .radius(18.)
            .fill(if ready { self.ink } else { self.track })
            .disabled(!ready)
            .child(icon.draw(19., if ready { self.on_ink } else { self.muted }))
    }

    fn model_chip(&self, provider: &str, model: &str) -> El {
        self.press("model", &format!("Model: {model}"), |s, tx| {
            s.show_sheet(Sheet::Models, tx);
        })
        .min_w(0.)
        .shrink()
        .child(
            row()
                .h(36.)
                .px(8.)
                .gap(7.)
                .center_y()
                .child(self.mark(provider, 16.))
                .child(self.small(model).min_w(0.).shrink().max_lines(1).truncate())
                .child(Icon::Down.draw(12., self.muted)),
        )
    }

    pub fn composer(&self, s: &State) -> El {
        let whole = col().w_full().px(10.).gap(8.);
        if let Some(held) = &s.held {
            return whole.child(self.pending_send(held));
        }
        let mut whole = whole;
        if let Some(request) = s.pending_review() {
            let ticket = request.ticket.clone();
            whole = whole.child(
                self.press("review-tool", "Review request", move |s, _| {
                    s.open_review(&ticket);
                })
                .w_full()
                .h(46.)
                .center()
                .radius(23.)
                .fill(self.warn.alpha(0.16))
                .child(self.words("Approval needed", 15., 600.).color(self.warn)),
            );
        }
        whole = whole.children(self.task_strip(s));
        if let Some(queue) = s.queue() {
            whole = whole.child(self.queue_strip(queue, s.queue_changed()));
        }
        whole.child(self.card(self.draft_field(s), self.draft_tools(s)))
    }

    /// The step the agent is on, until the list is done. Opens the list.
    fn task_strip(&self, s: &State) -> Option<El> {
        let tasks = &s.aside.tasks;
        let now = tasks
            .iter()
            .find(|t| t.state == "doing")
            .or_else(|| tasks.iter().find(|t| t.state != "done"))?;
        let done = tasks.iter().filter(|t| t.state == "done").count();
        let mark = if now.state == "doing" {
            col().w(16.).center().child(self.pulse(9., self.blue))
        } else {
            Icon::Tasks.draw(16., self.muted)
        };
        let line = row()
            .w_full()
            .h(38.)
            .px(14.)
            .gap(8.)
            .center_y()
            .child(mark)
            .child(
                self.words(now.title.clone(), 14., 500.)
                    .grow(1.)
                    .min_w(0.)
                    .shrink()
                    .max_lines(1)
                    .truncate(),
            )
            .child(self.small(format!("{done}/{}", tasks.len())));
        let label = format!("Tasks, {done} of {} done", tasks.len());
        Some(
            self.press("task-strip", &label, |s, tx| {
                s.show_sheet(Sheet::Tasks, tx);
            })
            .w_full()
            .radius(19.)
            .fill(self.group)
            .child(line),
        )
    }

    /// The whole screen for a long message, down to the keyboard.
    pub fn writing(&self, s: &State, room: Room) -> El {
        let first = s.page == Page::Start;
        let send = if first {
            Some(self.begin_button(s))
        } else {
            self.send_button(s)
        };
        let bar = row()
            .w_full()
            .h(54.)
            .pl(14.)
            .pr(18.)
            .center_y()
            .child(self.round("shrink", "Smaller", Icon::Restore, |s, _| s.back()))
            .child(el().grow(1.))
            .children(send);
        let field = if first {
            self.first_field(s)
        } else {
            self.draft_field(s)
        };
        // Short text can be tapped anywhere on the page.
        let tall = (room.height - room.top - room.bottom - 80.).max(120.);
        let mut page = col()
            .w_full()
            .h_full()
            .pt(room.top)
            .pb(room.bottom.max(10.))
            .child(bar)
            .child(
                col()
                    .key("writing")
                    .scroll(ScrollSpec::default())
                    .w_full()
                    .h(0.)
                    .min_h(0.)
                    .grow(1.)
                    .px(20.)
                    .pt(8.)
                    .child(field.min_h(tall)),
            );
        if !s.error.is_empty() {
            page = page.child(col().w_full().px(12.).pt(8.).child(self.trouble(&s.error)));
        }
        page
    }

    fn draft_field(&self, s: &State) -> El {
        self.words_field(&s.draft, "draft", "Ask for changes or anything else")
            .on_edit(|s: &mut State| &mut s.draft)
            .on_input_change(State::defer_draft)
    }

    fn draft_tools(&self, s: &State) -> El {
        let mut bar = row().w_full().center_y().gap(2.);
        let files = s.selected().len();
        if s.can_attach() || files > 0 {
            let mut add = self.mini("attach", "Attachments", Icon::Add, |s, _| {
                s.pause_queue();
                s.page = Page::Files;
            });
            if files > 0 {
                add = add
                    .fill(self.track)
                    .child(self.words(files.to_string(), 11., 600.).pin(
                        None,
                        Some(1.),
                        Some(2.),
                        None,
                    ));
            }
            bar = bar.child(add);
        }
        let provider =
            s.ws.threads
                .iter()
                .find(|t| t.id == s.thread)
                .map_or("", |t| t.provider.as_str());
        let model = s
            .fact(s.thread)
            .and_then(|f| f.model.as_deref())
            .unwrap_or(provider);
        bar = bar
            .child(self.model_chip(s.command(provider), model))
            .child(el().grow(1.));
        if s.transcript.running
            && let Some(turn) = s.transcript.turn.clone()
        {
            let id = s.thread;
            bar = bar.child(
                self.press("stop", "Stop", move |s, _| {
                    s.request(Query::Stop(id, turn.clone()));
                })
                .w(36.)
                .h(36.)
                .center()
                .radius(18.)
                .fill(self.danger)
                .child(el().w(12.).h(12.).radius(3.).fill(self.screen)),
            );
        }
        bar.children(self.send_button(s))
    }

    fn send_button(&self, s: &State) -> Option<El> {
        let ready = !s.busy && !s.draft.text.trim().is_empty();
        let queue = s.can_queue() && (!s.draft.text.is_empty() || s.queue().is_some());
        let button = if queue {
            self.go("queue", ("Queue", Icon::Queue), ready, |s, _| s.enqueue())
        } else if s.can_send_separately() {
            self.go("send-draft", ("Send", Icon::ArrowUp), ready, |s, _| {
                s.hold_send();
            })
        } else if !s.transcript.running && !s.transcript.stopping && s.queue().is_none() {
            self.go("send", ("Send", Icon::ArrowUp), ready, |s, _| s.hold_send())
        } else {
            return None;
        };
        Some(button.ml(8.))
    }

    fn pending_send(&self, held: &Held) -> El {
        let started = held.started;
        let words = col()
            .w_full()
            .px(8.)
            .pt(6.)
            .gap(3.)
            .child(self.small(format!("Sending in {}s", held.seconds)))
            .child(
                self.words(held.item.preview(180), 16., 400.)
                    .w_full()
                    .max_lines(2),
            );
        let actions = row()
            .w_full()
            .gap(8.)
            .child(
                self.button_tx("undo-send", "Undo", false, State::undo_send)
                    .grow(1.)
                    .flex_basis(0.)
                    .fill(self.track),
            )
            .child(
                self.button("send-now", "Send now", true, move |s| s.send_now(started))
                    .grow(1.)
                    .flex_basis(0.),
            );
        col()
            .key(format!("pending-{started:?}"))
            .w_full()
            .padding(8.)
            .gap(12.)
            .radius(26.)
            .fill(self.composer)
            .border(0.5, self.line)
            .child(words)
            .child(actions)
    }

    fn queue_strip(&self, queue: &Queue, changed: bool) -> El {
        let count = queue.items.len();
        let last = count.saturating_sub(1);
        let state = if changed {
            "to review"
        } else if queue.running {
            "queued"
        } else {
            "paused"
        };
        let name = format!("{count} {state}");
        let open = self
            .press("follow-ups", &name, |s, _| s.review_queue())
            .grow(1.)
            .child(
                row()
                    .h(38.)
                    .pl(14.)
                    .gap(8.)
                    .center_y()
                    .child(Icon::Queue.draw(16., self.muted))
                    .child(self.words(name.clone(), 14., 500.)),
            );
        let mut strip = row()
            .w_full()
            .pr(4.)
            .center_y()
            .radius(19.)
            .fill(self.group)
            .child(open);
        if !changed {
            let (icon, name) = if queue.running {
                (Icon::Pause, "Pause")
            } else {
                (Icon::Play, "Resume")
            };
            strip = strip.child(self.mini("toggle-queue", name, icon, |s, _| s.toggle_queue()));
        }
        strip.child(self.mini(
            "withdraw-last",
            "Take back the last one",
            Icon::UndoEdit,
            move |s, tx| s.withdraw(last, tx),
        ))
    }

    /// A new thread: what it is about, where, and on what.
    pub fn start(&self, s: &State, room: Room) -> El {
        let project = s.aside.project.map_or("", |id| project_name(s, id));
        let place = self.press("start-project", "Choose the project", |s, tx| {
            s.show_sheet(Sheet::Projects, tx);
        });
        let place = place.child(
            row()
                .h(44.)
                .px(16.)
                .gap(8.)
                .center_y()
                .child(self.letters(project, 18.))
                .child(
                    self.words(project, 15., 500.)
                        .max_lines(1)
                        .max_w(190.)
                        .truncate(),
                )
                .child(Icon::Down.draw(13., self.muted)),
        );
        let bar = row()
            .w_full()
            .h(54.)
            .px(14.)
            .center_y()
            .child(self.round("back", "Back", Icon::Left, |s, tx| {
                tx.blur();
                s.back();
            }))
            .child(el().grow(1.))
            .child(self.frost(place, 22.))
            .child(el().grow(1.))
            .child(el().w(44.));
        let ask = text("What should we build?")
            .font(self.font(26., 600.))
            .color(self.text)
            .align(Align::Center);
        let mut page = col()
            .w_full()
            .h_full()
            .pt(room.top)
            .pb(room.bottom.max(10.))
            .child(bar)
            .child(col().w_full().grow(1.).px(30.).center().child(ask));
        if !s.error.is_empty() {
            page = page.child(col().w_full().px(12.).pb(8.).child(self.trouble(&s.error)));
        }
        page.child(col().w_full().px(10.).child(self.first_card(s)))
    }

    fn first_card(&self, s: &State) -> El {
        let pick = &s.aside.pick;
        let model = pick
            .model
            .as_ref()
            .map_or(pick.provider.as_str(), |m| m.name.as_str());
        let mut tools = row().w_full().center_y().gap(2.);
        if s.ws.file_uploads {
            tools = tools.child(self.mini("begin-files", "Attach files", Icon::Add, |s, _| {
                s.begin(Next::Files);
            }));
        }
        tools = tools
            .child(self.model_chip(s.command(&pick.provider), model))
            .child(el().grow(1.));
        self.card(self.first_field(s), tools.child(self.begin_button(s)))
    }

    fn first_field(&self, s: &State) -> El {
        self.words_field(&s.aside.first, "first", "Describe a task")
            .on_edit(|s: &mut State| &mut s.aside.first)
    }

    fn begin_button(&self, s: &State) -> El {
        if s.aside.starting.is_some() {
            return self.pulse(10., self.blue).mr(12.);
        }
        let ready = !s.aside.first.text.trim().is_empty();
        self.go("begin", ("Send", Icon::ArrowUp), ready, |s, _| {
            s.begin(Next::Send);
        })
    }
}
