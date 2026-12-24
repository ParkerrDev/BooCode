use crate::{
    Action, Pane, PaneAction, Panel, Studio,
    controls::{
        BODY, CAPTION, Icon, LABEL, brand, button, named, queue_circle, send_circle, small,
        stop_circle, tool, tool_frame,
    },
};
use rune::{
    Curve, Cx, Easing, Edge, El, Key, ScrollSpec, TextStyle, Transition, col, el, row, text,
    text_input,
};

use crate::find::{Marks, Row};
use crate::frame::{Frame, HEIGHT as TOOLBAR_HEIGHT};
use omarchycode::extensions::Place;
/// T3 Code's own words, with the fourth sign only BooCode has.
const PROMPT_HINT: &str = "Ask anything. @ files, $ skills, / commands, ! actions";
/// The start screen's heading, as T3 Code sets it.
const HEADING: TextStyle = TextStyle::new(30., 400.).tracking(-0.75);
/// Panes from this width on also show the model scores and the fallback order.
const ROOMY: f32 = 515.;

impl Studio {
    pub fn view(&self, cx: &mut Cx<Self>) -> El {
        let c = self.data.colors;
        let scale = self.options.now.scale();
        cx.zoom(scale);
        cx.set_titlebar(crate::frame::titlebar(scale));
        crate::clock::follow(cx.uses_24_hour_time());
        crate::clock::place(self.data.sidebar.offset);
        let (width, height) = cx.window_size();
        self.selector.web.scale.set(cx.env().scale);
        self.holds.begin((width, height), scale);
        let frame = Frame::read(cx);
        let layout = self.workspace(width, height - frame.top, frame);
        frame
            .finish(self.with_part(self.with_selection(layout, cx), cx), c)
            .on_window_focus(Self::window_focused)
    }

    /// The whole window when the data cannot be read: why, and nothing else.
    fn no_store(&self, root: El) -> El {
        let why = text(self.note.clone().unwrap_or_default());
        root.center()
            .padding(32.)
            .child(why.color(self.data.colors.error).font(BODY).wrap())
    }

    fn workspace(&self, width: f32, height: f32, frame: Frame) -> El {
        let c = self.data.colors;
        let mut root = row()
            .key("workspace")
            .w_full()
            .h_full()
            .pt(frame.top)
            .hover_motion_within(
                Curve::tween(0.09, Easing::EASE_OUT),
                Curve::tween(0.18, Easing::EASE_OUT),
            )
            .fill(c.canvas);
        if self.store.is_none() {
            return self.no_store(frame.band(root));
        }
        let settings = matches!(self.panel, Some(Panel::Settings | Panel::Welcome));
        let rail = !settings && self.sidebar && width >= 900.;
        if rail {
            root = root.child(
                self.paced(
                    self.sidebar(frame, self.splits.rail())
                        .key("project-sidebar"),
                    Transition::move_edge(Edge::Leading),
                ),
            );
        }
        let page = self.panel.filter(|p| !self.popup(*p));
        let (main, content_frame) = self.window_header(width, rail, page, frame);
        let available = width - if rail { self.splits.rail() } else { 0. };
        let side = self.side_panel(frame, available, page.is_none());
        let taken = side.as_ref().map_or(0., |_| self.splits.inspector());
        let content = if let Some(panel) = page {
            self.panel_view(panel, available, content_frame)
        } else {
            self.grid(available - taken, height - TOOLBAR_HEIGHT)
        };
        let layout = root.child(main.child(content)).children(side);
        let rows = rail || page == Some(Panel::Navigation);
        let popups = self
            .with_popup(layout, width, height)
            .children(self.stash_menu())
            .children(self.settings_menu())
            .children(self.update_card())
            .children(self.computers_menu())
            .children(self.models_menu())
            .children(self.details_card())
            .children(self.suggest_menu())
            .children(self.usage_popup().filter(|_| rows))
            .children(self.projects_menu())
            .children(self.scores_over())
            .children(self.notice_popup().filter(|_| rows))
            .children(self.tools_menu().filter(|_| rows));
        self.thread_popups(popups, rows, (width, height))
            .children(
                self.password_card(frame.top + TOOLBAR_HEIGHT + 8.)
                    .or_else(|| self.twofa_card(frame.top + TOOLBAR_HEIGHT + 8.)),
            )
            .children(self.holds.finish())
            .children(self.cue_badges())
            .children(self.toast(width - available, frame.top + TOOLBAR_HEIGHT + 8.))
    }

    /// What just happened, over the page and any dialog. Nothing makes room
    /// for it, so it can come and go without moving what is being read.
    fn toast(&self, left: f32, top: f32) -> Option<El> {
        let note = self.note.clone()?;
        let c = self.data.colors;
        let card = c
            .popover(row().key("notice").max_w(560.).shrink().min_w(0.))
            .center_y()
            .gap(8.)
            .pl(14.)
            .pr(6.)
            .py(6.)
            .child(
                text(note)
                    .font(LABEL)
                    .color(c.text)
                    .wrap()
                    .shrink()
                    .min_w(0.),
            )
            .child(small("clear", "Dismiss", Icon::X, c, Action::Clear));
        Some(
            row()
                .key("notice-place")
                .pin(Some(left), Some(top), Some(0.), None)
                .px(16.)
                .center()
                .child(self.paced(card, Transition::move_edge(Edge::Top))),
        )
    }

    fn window_header(
        &self,
        width: f32,
        rail: bool,
        page: Option<Panel>,
        frame: Frame,
    ) -> (El, Frame) {
        let mut main = col().key("main").grow(1.).shrink().min_w(0.).h_full();
        let mut content_frame = frame;
        if page.is_none() {
            main = main.child(self.toolbar(width, frame));
        } else if page == Some(Panel::Welcome) {
            main = main.child(self.welcome_header(frame));
        } else if frame.custom && !rail && page != Some(Panel::Settings) {
            main = main.child(frame.page_bar(self.data.colors));
            content_frame.leading = 0.;
            content_frame.trailing = 0.;
        }
        (main, content_frame)
    }

    pub fn blank_draft(&self, pane: &Pane) -> bool {
        let Some(id) = pane.target.thread else {
            return true;
        };
        self.thread(id)
            .is_some_and(|t| t.status == "idle" && t.title == "New thread")
            && self.unsent(pane)
    }

    /// Whether nothing was sent in a pane yet, whatever its thread is called.
    pub fn unsent(&self, pane: &Pane) -> bool {
        let Some(id) = pane.target.thread else {
            return true;
        };
        self.thread(id).is_some_and(|t| t.parent.is_none())
            && self
                .data
                .histories
                .get(&id)
                .is_some_and(|h| h.messages.is_empty() && h.before.is_none() && h.story.is_empty())
            && !self.jobs.contains_key(&id)
            && pane.queue.is_empty()
            && !self.reports.contains_key(&id)
    }

    pub fn pane_view(&self, pane: &Pane, multiple: bool) -> El {
        let c = self.data.colors;
        let number = pane.number;
        let active = number == self.active.number;
        let mut body = col()
            .key(format!("pane-{number}"))
            .w(0.)
            .min_w(0.)
            .shrink()
            .h_full()
            .on_background_press(move |s: &mut Self, tx: &mut rune::Tx| s.focus_pane(number, tx))
            .on_any_press(move |s: &mut Self, _, p, _| {
                if p.x >= 0. && p.y >= 0. && p.x < p.w && p.y < p.h {
                    s.activate(number);
                }
            });
        if multiple {
            body = body.radius(c.soft(15.)).border(
                1.,
                if active {
                    c.signal.alpha(0.44)
                } else {
                    c.line.alpha(0.72)
                },
            );
        }
        if multiple || !self.others.is_empty() {
            body = body.child(self.pane_header(pane, multiple));
        }
        self.landing(pane, self.pane_inside(pane, multiple, body))
    }

    /// Everything in a pane below its title.
    fn pane_inside(&self, pane: &Pane, multiple: bool, mut body: El) -> El {
        let number = pane.number;
        let blank = self.blank_draft(pane);
        let timeline = if let Some(id) = pane.target.thread.filter(|_| !blank) {
            self.history(pane, id)
        } else {
            self.welcome(pane, multiple).key("welcome")
        };
        if self.is_tall(pane) {
            return body.child(self.composer(pane, multiple));
        }
        if !multiple && blank {
            return body.child(self.beside_tasks(pane, self.draft_page(pane, timeline)));
        }
        if number == self.active.number && self.find.open_in(pane.target.thread) {
            body = body.child(self.thread_find_bar());
        }
        if blank || pane.target.thread.is_none() {
            return body.child(timeline).child(self.composer(pane, multiple));
        }
        let stage = col()
            .key(format!("pane-{number}/stage"))
            .grow(1.)
            .min_h(0.)
            .w_full()
            .child(timeline)
            .child(self.dock(pane, multiple));
        body.child(self.beside_tasks(pane, stage))
    }

    /// A new thread: the welcome, the composer and what extensions add.
    fn draft_page(&self, pane: &Pane, welcome: El) -> El {
        let below = if pane.organizing() {
            text("Choose a model and send when ready. You can review every change before applying.")
                .font(LABEL)
                .color(self.data.colors.muted)
                .wrap()
        } else {
            let buttons = self.extension_buttons(Place::Home);
            col()
                .center()
                .gap(12.)
                .children(
                    (!buttons.is_empty())
                        .then(|| row().center().gap(7.).flex_wrap().children(buttons)),
                )
                .children(
                    self.extension_panels(Place::Home)
                        .map(|panels| col().w_full().max_w(560.).pt(10.).child(panels)),
                )
        };
        col()
            .key("draft")
            .grow(1.)
            .min_h(0.)
            .center()
            .gap(6.)
            .child(welcome)
            .child(self.composer(pane, false))
            .child(below)
    }

    /// The composer over the foot of the timeline, so messages pass behind
    /// its glass. The timeline keeps the dock's height clear below the last
    /// message.
    fn dock(&self, pane: &Pane, multiple: bool) -> El {
        let number = pane.number;
        let c = self.data.colors;
        let dock = self.composer(pane, multiple);
        // Messages fade out below the card rather than showing under it.
        let dock = if c.window == crate::theme::Window::Solid {
            dock.linear_gradient(
                std::f32::consts::PI,
                [
                    (0., c.background.alpha(0.)),
                    (0.55, c.background.alpha(0.)),
                    (1., c.background),
                ],
            )
        } else {
            dock
        };
        dock.key(format!("pane-{number}/dock"))
            .pin(Some(0.), None, Some(0.), Some(0.))
            .wheel_passes_below()
            .on_layout_tx(move |s: &mut Self, [_, _, _, h], tx| {
                let kept = s.docks.entry(number).or_default();
                if (*kept - h).abs() < 0.5 {
                    tx.live_only();
                } else {
                    *kept = h;
                }
            })
    }

    /// How much of a pane's foot the composer covers.
    pub fn dock_height(&self, number: u8) -> f32 {
        self.docks.get(&number).copied().unwrap_or(112.)
    }

    fn pane_header(&self, pane: &Pane, multiple: bool) -> El {
        let c = self.data.colors;
        let n = pane.number;
        let tone = self.project_tone(pane.target.project);
        let mut header = self
            .title_bar(pane)
            .radius(c.soft(if multiple { 11. } else { 8. }))
            .fill(tone.alpha(if c.dark() { 0.1 } else { 0.13 }));
        header = header.child(self.title_button(n, None));
        header = header.children(self.tasks_button(pane));
        if !self.others.is_empty() {
            let (label, icon) = if self.expanded {
                ("Restore panes", Icon::Restore)
            } else {
                ("Maximize", Icon::Expand)
            };
            header = header
                .child(self.popout_button(n))
                .child(small(
                    format!("pane-{n}/maximize"),
                    label,
                    icon,
                    c,
                    Action::InPane(n, PaneAction::Zoom),
                ))
                .child(small(
                    format!("pane-{n}/close"),
                    "Close pane",
                    Icon::X,
                    c,
                    Action::Close(n),
                ));
        }
        col().w_full().padding(4.).child(header)
    }

    fn title_bar(&self, pane: &Pane) -> El {
        let n = pane.number;
        let thread = pane.target.thread.and_then(|id| self.thread(id));
        let fallback = if pane.target.parent.is_some() {
            "New subagent"
        } else {
            "New thread"
        };
        let title = thread.map_or(fallback, |t| self.display_title(t));
        row()
            .key(format!("pane-{n}/head"))
            .px(6.)
            .h(46.)
            .center_y()
            .gap(3.)
            .child(self.pane_title(pane, title))
            .child(self.status(pane))
            .child(el().w(4.))
    }

    fn status(&self, pane: &Pane) -> El {
        let c = self.data.colors;
        let thread = pane.target.thread.and_then(|id| self.thread(id));
        let running = pane
            .target
            .thread
            .is_some_and(|id| self.jobs.contains_key(&id));
        let status = if running {
            "running"
        } else {
            thread.map_or("new", |t| t.status.as_str())
        };
        let (state, color) = match status {
            "running" => ("Working", c.signal),
            "failed" => ("Failed", c.error),
            "stopped" => ("Stopped", c.muted),
            "new" => ("Draft", c.muted),
            _ => ("Idle", c.muted),
        };
        text(state).font(CAPTION).color(color)
    }

    fn welcome(&self, pane: &Pane, multiple: bool) -> El {
        let c = self.data.colors;
        if multiple {
            // On another computer the project was chosen with it.
            let project = if self.is_away(pane) {
                text(self.project_name(pane.target.project).to_owned())
                    .font(BODY)
                    .color(c.text)
            } else {
                self.project_pick(pane)
            };
            return col()
                .grow(1.)
                .min_h(0.)
                .center()
                .gap(8.)
                .child(self.project_mark(pane.target.project, 30.))
                .child(project)
                .children(
                    (!self.devices.computers.list.is_empty()).then(|| self.device_top(pane)),
                );
        }
        if pane.organizing() {
            return col()
                .center()
                .gap(14.)
                .child(Icon::Organize.draw(40., c.signal))
                .child(text("Organize threads").font(HEADING).color(c.text));
        }
        let title = if pane.target.parent.is_some() {
            "What should this agent do?"
        } else {
            "What should we work on?"
        };
        col()
            .center()
            .gap(15.)
            .child(brand(46., None))
            .child(text(title).font(HEADING).color(c.text))
    }

    /// What extensions show over the prompt that is in use.
    fn prompt_panels(&self, pane: &Pane) -> Option<El> {
        if pane.number != self.active.number {
            return None;
        }
        let panels = self.extension_panels(Place::Prompt)?;
        Some(panels.max_w(self.column_width()).px(8.))
    }

    /// Names a file in the prompt without attaching a copy of it.
    pub fn choose_path(&self, tx: &mut rune::Tx) {
        let (n, target) = (self.active.number, self.active.target);
        tx.open_file(
            rune::FileDialogOptions::default(),
            move |s: &mut Self, result, tx| match result {
                Ok(Some(path)) => {
                    if s.active.number != n || s.active.target != target || s.panel.is_some() {
                        s.note = Some("Conversation changed. Choose the file again.".into());
                        return;
                    }
                    let path = s
                        .working_folder()
                        .and_then(|root| path.strip_prefix(root).ok())
                        .unwrap_or(&path);
                    let Some(path) = path.to_str().filter(|v| !v.chars().any(char::is_control))
                    else {
                        s.note = Some("This file path cannot be inserted as text.".into());
                        return;
                    };
                    s.active.draft.insert(&format!(" {path:?} "));
                    s.draft_changed(tx);
                    s.focus_editor(tx);
                }
                Ok(None) => (),
                Err(error) => s.note = Some(error.to_string()),
            },
        );
    }

    fn page_bar(&self, id: i64, older: Option<i64>, reading: &crate::reading::Reading) -> El {
        let c = self.data.colors;
        let link = |key: &str, label: &str, before| {
            button(
                format!("{key}-{id}"),
                label,
                c,
                Action::ReadPage(id, before),
            )
            .child(text(label.to_owned()).font(CAPTION).color(c.muted))
        };
        let mut bar = row().w_full().px(10.).h(34.).center_y().gap(4.);
        if older.is_some() {
            bar = bar.child(link("more", "Older", older));
        }
        if reading.before.is_some() {
            bar = bar.child(el().grow(1.));
            if let Some(cursor) = reading.newer.back() {
                bar = bar.child(link("newer", "Newer", Some(*cursor)));
            }
            bar = bar.child(link("latest", "Latest", None));
        }
        bar
    }

    fn history(&self, pane: &Pane, id: i64) -> El {
        let c = self.data.colors;
        let Some(batch) = self.data.histories.get(&id) else {
            return el().grow(1.);
        };
        let reading = self.reading.get(&id).cloned().unwrap_or_default();
        if reading.before != batch.before {
            return el()
                .grow(1.)
                .center()
                .child(text("Loading messages…").font(LABEL).color(c.muted));
        }
        let messages = &batch.messages;
        let mut stream = col()
            .h(0.)
            .grow(1.)
            .min_h(0.)
            .shrink()
            .gap(16.)
            .px(18.)
            .py(12.)
            .center_y();
        let job = self.jobs.get(&id);
        let busy = job.is_some() || self.thread(id).is_some_and(|t| t.status == "running");
        stream = stream.children(self.saved_rows(pane, id, batch, busy));
        if !busy && batch.before.is_none() {
            stream = self.collect_button(id, messages.last(), stream);
        }
        if let Some(job) = job.filter(|_| batch.before.is_none()) {
            stream = self.live_messages(pane, job, messages.last(), stream);
        } else if busy
            && batch.before.is_none()
            && let Some(work) = self.outside_work(id)
        {
            stream = stream.child(work);
        }
        if let Some(report) = self.reports.get(&id).filter(|_| batch.before.is_none()) {
            stream = stream.child(self.knowledge_report(id, report));
        }
        if batch.before.is_none() {
            stream = stream.children(self.queued_rows(pane));
        }
        let clear = (self.dock_height(pane.number) - 22.).max(0.);
        let stream = stream.child(
            el().key(format!("dock-space-{id}"))
                .w_full()
                .h(clear)
                .min_h(clear),
        );
        let stream = self.with_minimap(pane.number, id, batch, reading.observe(id, stream));
        if batch.before.is_some() || batch.older.is_some() {
            col()
                .h(0.)
                .grow(1.)
                .w_full()
                .min_h(0.)
                .child(self.page_bar(id, batch.older, &reading))
                .child(stream)
        } else {
            stream
        }
    }

    /// The page's messages with everything that happened around them.
    fn saved_rows(
        &self,
        pane: &Pane,
        id: i64,
        batch: &crate::worker::History,
        busy: bool,
    ) -> Vec<El> {
        let mut rows = Vec::new();
        rows.extend(self.story_start(id, &batch.messages, batch.older));
        if batch.older.is_none() {
            rows.extend(self.switches_after(id, 0));
        }
        for message in batch.messages.iter().take(128) {
            rows.extend(self.compaction_rows(id, message.id));
            let bubble = self
                .goal_mark(message)
                .or_else(|| self.task_mark_line(message))
                .unwrap_or_else(|| self.bubble(pane, message, busy));
            rows.push(Self::observe_message(id, message.id, bubble));
            if let Some(transfer) = batch.transfers.get(&message.id)
                && self.shows_handoff(transfer)
            {
                rows.push(self.handoff_row(message.id, transfer));
            }
            rows.extend(self.story_rows(id, Some(message.id)));
            rows.extend(self.switches_after(id, message.id));
        }
        rows
    }

    fn live_messages(
        &self,
        pane: &Pane,
        job: &crate::Job,
        last: Option<&omarchycode::Message>,
        mut stream: El,
    ) -> El {
        let Some(id) = pane.target.thread else {
            return stream;
        };
        if let Some(saved) = last.and_then(|m| m.work.as_ref())
            && job.live.turn.as_ref() == Some(&saved.turn)
        {
            return stream;
        }
        let live = |row| {
            if self.find.open_in(Some(id)) {
                self.find.marks(row, 0)
            } else {
                Marks::default()
            }
        };
        if self.unseen(id, job, last) {
            stream = stream.child(
                self.user_bubble(&job.input.prompt, live(Row::Prompt))
                    .key(format!("live-prompt-{id}")),
            );
        }
        let mut block = col()
            .w_full()
            .max_w(self.column_width())
            .gap(8.)
            .key(format!("running-{id}"))
            .child(self.working(id, job));
        if !job.live.reply.is_empty() {
            let marks = self.live_marks(id, job);
            let body = self.prose(&job.live.reply, false, marks);
            block = block.child(Self::selectable_stream(body, pane, id, job));
        }
        stream = stream.child(block);
        if let Some(request) = &job.permission
            && !job.stopping()
        {
            stream = stream.child(self.decisions(id, request));
        }
        stream
    }

    /// Whether the prompt that runs is not yet among the messages above.
    fn unseen(&self, id: i64, job: &crate::Job, last: Option<&omarchycode::Message>) -> bool {
        if self.origin(id).is_none() {
            return last.is_none_or(|m| m.role != "user" || m.body != job.input.prompt);
        }
        // There the message comes back with what was attached to it, and the
        // answer may be here before the turn is over.
        let recent = self.data.histories.get(&id).map(|h| h.messages.iter());
        let sent = recent.is_some_and(|all| {
            all.rev()
                .take(2)
                .any(|m| m.role == "user" && m.body.starts_with(&job.input.prompt))
        });
        !job.input.listens && !sent
    }

    fn collect_button(&self, id: i64, last: Option<&omarchycode::Message>, stream: El) -> El {
        if let Some(parent) = self.thread(id).and_then(|t| t.parent)
            && let Some(reply) = last.filter(|m| m.role == "assistant")
        {
            return stream.child(named(
                format!("collect-{id}"),
                "Add reply to parent draft",
                Icon::Back,
                self.data.colors,
                Action::Collect(parent, id, reply.id, reply.version),
            ));
        }
        stream
    }

    fn knowledge_report(&self, id: i64, report: &str) -> El {
        let c = self.data.colors;
        let (title, body) = report.split_once('\n').unwrap_or(("pbrain", report));
        let mut block = col()
            .key(format!("pbrain-{id}"))
            .max_w(self.column_width())
            .w_full()
            .gap(4.)
            .child(text(title.to_owned()).font(LABEL).color(c.signal));
        for (position, line) in body.lines().take(128).enumerate() {
            let answer = matches!(title, "pbrain · run" | "pbrain · pick")
                && position == 1
                && line.parse::<u64>().is_ok();
            let (font, color) = if answer {
                (TextStyle::new(24., 610.), c.text)
            } else if line.starts_with("Reused ") || line.starts_with("Review with /brain") {
                (CAPTION, c.muted)
            } else {
                (BODY, c.text)
            };
            block = block.child(
                text(line.to_owned())
                    .font(font)
                    .color(color)
                    .wrap_anywhere(),
            );
        }
        block
    }

    fn bubble(&self, pane: &Pane, message: &omarchycode::Message, busy: bool) -> El {
        let id = message.id;
        let user = message.role == "user";
        let error = message.role == "error";
        // T3 Code names nobody at the top of a reply, and neither does this.
        let mut head = row().center_y().gap(4.).h(26.).w_full();
        let mut actions = Some(self.turn_actions(pane, message, busy));
        if user && let Some(tools) = actions.take() {
            head = head.child(el().grow(1.)).child(tools);
            let note = pane
                .target
                .thread
                .and_then(|id| self.data.histories.get(&id))
                .and_then(|h| self.model_switch_note(h, message));
            if let Some(note) = note {
                head = head.gap(8.).child(note);
            }
        }
        let line = col()
            .key(format!("message-{id}"))
            .hover_group()
            .max_w(self.column_width())
            .w_full()
            .gap(if user { 4. } else { 6. });
        let line = if message.attachments.is_empty() {
            line
        } else {
            line.child(self.sent_files(pane.number, message))
        };
        if let Some(editor) = self.message_editor(message) {
            line.child(editor)
        } else if user {
            self.quoted_bubble(line, pane, message).child(head)
        } else {
            let body = self.prose(
                &message.body,
                error,
                self.response_marks(pane.target.thread, message),
            );
            let line = self
                .saved_work(line, pane.target.thread, message)
                .child(Self::selectable_reply(body, pane, message))
                .children(self.sign_in_again(&pane.provider, message))
                .child(actions.unwrap_or_else(el))
                .children(self.reply_readout(pane.target.thread, id));
            self.with_review_button(line, pane, message)
        }
    }

    fn turn_actions(&self, pane: &Pane, message: &omarchycode::Message, busy: bool) -> El {
        if self.is_away(pane) {
            return self.guest_actions(pane, message);
        }
        let mut actions = self.message_actions(pane, message, busy);
        if !busy
            && let Some(thread) = pane.target.thread
            && let Some(work) = &message.work
            && self.is_latest(pane, message.id)
        {
            actions = self.review_reply(actions, pane, message);
            actions = actions.child(
                tool(
                    format!("rewind-{thread}"),
                    "Rewind before the last prompt",
                    Icon::UndoEdit,
                    self.data.colors,
                    Action::Rewind(thread, work.turn.clone()),
                )
                .help("Continue before this turn. The original and file changes remain."),
            );
        }
        actions
    }

    /// T3 Code's row: ghost buttons 2 apart, revealed on hover, kept for the latest reply.
    fn message_actions(&self, pane: &Pane, message: &omarchycode::Message, busy: bool) -> El {
        let user = message.role == "user";
        let shown =
            message.edited || message.can_redo || (!user && self.is_latest(pane, message.id));
        let mut head = row()
            .center_y()
            .gap(2.)
            .group_opacity(if shown { 1. } else { 0. }, 1.);
        head = self.edit_history(head, message, busy);
        if user {
            head = head.children(self.written_at(pane, message.id));
            head = self.edit_button(head, message, busy);
            head = head.child(self.copy_button(message.id));
            self.fork_button(head, pane.number, message)
        } else {
            head = head.child(self.copy_button(message.id));
            head = self.fork_button(head, pane.number, message);
            head = self.response_tools(head, pane.number, message);
            self.edit_button(head, message, busy)
                .children(self.written_at(pane, message.id))
        }
    }

    /// What can be done with a message of another computer's thread. It is
    /// changed there only.
    fn guest_actions(&self, pane: &Pane, message: &omarchycode::Message) -> El {
        let shown = message.role != "user" && self.is_latest(pane, message.id);
        let head = row()
            .center_y()
            .gap(2.)
            .group_opacity(if shown { 1. } else { 0. }, 1.)
            .child(self.copy_button(message.id));
        self.response_tools(head, pane.number, message)
    }

    fn is_latest(&self, pane: &Pane, id: i64) -> bool {
        pane.target
            .thread
            .and_then(|thread| self.data.histories.get(&thread))
            .is_some_and(|page| {
                page.before.is_none() && page.messages.last().is_some_and(|m| m.id == id)
            })
    }

    fn edit_history(&self, mut head: El, message: &omarchycode::Message, busy: bool) -> El {
        let id = message.id;
        let c = self.data.colors;
        if message.edited {
            head = head.child(
                text("Edited")
                    .key(format!("edited-{id}"))
                    .font(CAPTION)
                    .color(c.muted),
            );
            if !busy {
                head = head.child(tool(
                    format!("undo-{id}"),
                    "Undo edit",
                    Icon::Back,
                    c,
                    Action::Undo(id, message.version),
                ));
            }
        }
        if !busy && message.can_redo {
            head = head.child(tool(
                format!("redo-{id}"),
                "Redo edit",
                Icon::Refresh,
                c,
                Action::Redo(id, message.version),
            ));
        }
        head
    }

    fn edit_button(&self, head: El, message: &omarchycode::Message, busy: bool) -> El {
        if busy {
            return head;
        }
        let id = message.id;
        head.child(tool(
            format!("edit-{id}"),
            "Edit",
            Icon::Edit,
            self.data.colors,
            Action::InPlace(crate::inplace::Input::Open(id, message.version)),
        ))
    }

    /// Copy turns into an accent check until the copy expires, as in T3 Code.
    fn copy_button(&self, id: i64) -> El {
        let c = self.data.colors;
        let key = format!("copy-{id}");
        if self.pending.copied.is_some_and(|(copy, _)| copy == id) {
            tool_frame(key, "Copied", c, Action::Copy(id)).child(Icon::Check.draw(12., c.accent))
        } else {
            tool(key, "Copy message", Icon::Copy, c, Action::Copy(id))
        }
    }

    fn fork_button(&self, head: El, number: u8, message: &omarchycode::Message) -> El {
        if message.role == "error" {
            return head;
        }
        let id = message.id;
        let title = if message.role == "user" {
            "Fork from this prompt"
        } else {
            "Fork from this response"
        };
        head.child(tool(
            format!("fork-{id}"),
            title,
            Icon::Branch,
            self.data.colors,
            Action::InPane(number, PaneAction::Fork(id, message.version)),
        ))
    }

    fn response_tools(&self, head: El, number: u8, message: &omarchycode::Message) -> El {
        if message.role != "assistant" || message.body.trim().is_empty() {
            return head;
        }
        let id = message.id;
        let head = head.child(tool(
            format!("reply-{id}"),
            "Reply to this response",
            Icon::Reply,
            self.data.colors,
            Action::InPane(number, PaneAction::Reply(id, message.version)),
        ));
        if self.speech.enabled() {
            head.child(self.speech_button(number, message))
        } else {
            head
        }
    }

    pub fn user_bubble(&self, source: &str, marks: Marks<'_>) -> El {
        let c = self.data.colors;
        row()
            .w_full()
            .max_w(self.column_width())
            .justify_end()
            .child(el().w(28.))
            .child(
                col()
                    .shrink()
                    .min_w(0.)
                    .max_w((self.column_width() * 0.8).min(900.))
                    .padding(12.)
                    .radius(c.round(16.))
                    .fill(c.bubble)
                    .child(
                        marks.plain(
                            text(source.to_owned())
                                .font(self.message_style())
                                .color(c.text)
                                .wrap_anywhere()
                                .selectable(true),
                            c.background.luminance() < 0.35,
                        ),
                    ),
            )
    }

    /// Enter sends. Shift with it, or the setting for it, breaks the line.
    fn prompt_key(&mut self, n: u8, ev: &rune::KeyEvent, tx: &mut rune::Tx) -> bool {
        if self.active.number == n && self.suggest_key(ev, tx) {
            return true;
        }
        self.typed_undo(n, ev, tx);
        if matches!(&ev.key, Key::Text(ch) if ch=="!")
            && self.active.number == n
            && self.active.draft.text.is_empty()
        {
            self.show(Panel::Actions, tx);
            return true;
        }
        if ev.key != Key::Enter {
            return false;
        }
        if ev.mods.shift && ev.mods.cmd {
            self.activate(n);
            self.send_now(tx);
        } else if ev.mods.shift || (!ev.mods.cmd && self.enter_breaks(n)) {
            if let Some(pane) = self.pane_mut(n) {
                pane.draft.insert("\n");
                self.draft_changed(tx);
            }
        } else {
            self.act(Action::InPane(n, PaneAction::Send), tx);
        }
        true
    }

    fn prompt_editor(&self, pane: &Pane, multiple: bool) -> El {
        let c = self.data.colors;
        let n = pane.number;
        let prompt = text_input(&pane.draft, self.prompt_style())
            .key(pane.prompt())
            .label("Prompt")
            .placeholder(
                self.extend.hint().unwrap_or(PROMPT_HINT).to_owned(),
                c.muted,
            )
            .color(c.text)
            .wrap_anywhere()
            .w_full()
            .on_edit_opt(move |s: &mut Self| s.pane_mut(n).map(|p| &mut p.draft))
            .on_input_change(Self::draft_changed)
            .on_input_key(move |s: &mut Self, ev, tx| s.prompt_key(n, ev, tx));
        let prompt = prompt.spans(self.draft_spans(pane));
        let prompt = crate::references::thread_chips(prompt, n, c);
        let mark = self.runs_action(pane).then(|| {
            let bolt = Icon::Actions
                .draw(15., crate::inline::acting(c))
                .key(format!("pane-{n}/runs-action"))
                .shrink_by(0.)
                .mt(2.);
            self.paced(bolt, Transition::opacity())
        });
        let field = col()
            .key(format!("pane-{n}/input"))
            .scroll(ScrollSpec::default())
            .px(6.);
        let field = if self.is_tall(pane) {
            field.h(0.).min_h(0.).grow(1.).shrink().pt(26.)
        } else {
            field
                .min_h(if multiple { 30. } else { 50. })
                .max_h(if multiple { 84. } else { 208. })
                .pr(if self.can_refine(pane) { 52. } else { 26. })
        };
        field.child(
            row()
                .w_full()
                .gap(6.)
                .children(mark)
                .child(prompt.min_w(0.).shrink()),
        )
    }

    pub fn effective_selection<'a>(&'a self, pane: &'a Pane) -> (Option<&'a str>, Option<&'a str>) {
        let current = pane.target.thread.and_then(|id| self.thread(id));
        let defaults = self.selector.defaults.get(&pane.provider);
        // Another computer's accounts have defaults of their own.
        let defaults = defaults.filter(|_| !self.is_away(pane));
        let model = current
            .and_then(|t| t.model.as_deref())
            .or_else(|| defaults.map(|v| v.0.as_str()).filter(|v| !v.is_empty()));
        let level = current
            .and_then(|t| t.effort.as_deref())
            .or_else(|| defaults.map(|v| v.1.as_str()).filter(|v| !v.is_empty()))
            .or_else(|| {
                let id = model?;
                self.selector
                    .available
                    .get(&pane.provider)?
                    .iter()
                    .find(|c| c.id == id && c.levels.contains(&c.default))
                    .map(|c| c.default.as_str())
            });
        (model, level)
    }

    /// The model a pane will use and its effort, named as the composer shows them.
    pub fn model_label(&self, pane: &Pane) -> (String, Option<String>) {
        let (model, level) = self.effective_selection(pane);
        let Some(id) = model else {
            return (
                format!("{} default", pane.provider),
                level.map(crate::picker::effort_label),
            );
        };
        let (base, level) = self.selection_parts(&pane.provider, id, level);
        (
            self.short_model(&pane.provider, base),
            level.map(crate::picker::effort_label),
        )
    }

    fn model_trigger(&self, pane: &Pane) -> El {
        let c = self.data.colors;
        let n = pane.number;
        let chosen = self.chosen_stop(pane);
        let preview = chosen.as_ref();
        let provider = preview.map_or(pane.provider.as_str(), |p| &p.provider);
        let (name, effort) = preview.map_or_else(
            || self.model_label(pane),
            |p| {
                let (base, level) = self.selection_parts(provider, &p.model, p.effort.as_deref());
                (
                    self.short_model(provider, base),
                    level.map(crate::picker::effort_label),
                )
            },
        );
        let model_id = preview
            .map(|p| p.model.as_str())
            .or_else(|| self.effective_selection(pane).0);
        let model = model_id.map_or_else(
            || "Provider default".to_owned(),
            |id| self.model_name(provider, id),
        );
        let mut trigger = button(
            format!("pane-{n}/providers"),
            "Choose a model or provider",
            c,
            match pane.target.thread.filter(|_| self.is_away(pane)) {
                Some(id) => Action::Guest(crate::guests::Input::Models(id)),
                None => Action::InPane(n, PaneAction::Show(Panel::Presets)),
            },
        )
        .help(format!("{provider} · {model}"))
        .hover_group()
        .gap(6.)
        .shrink()
        .min_w(0.)
        .child(self.provider_mark(provider, 16.))
        .child(
            text(name)
                .font(LABEL)
                .color(c.text)
                .truncate()
                .min_w(0.)
                .shrink(),
        );
        // In a narrow pane the model's name needs that room itself.
        if let Some(effort) = effort.filter(|_| self.has_room_for_all(pane)) {
            trigger = trigger.child(self.effort_mark(provider, model_id, effort));
        }
        if provider == pane.provider && self.fast_on(pane) {
            trigger = trigger.child(Icon::Bolt.draw(14., c.accent));
        }
        trigger
            .children(self.auto_mark(pane))
            .child(Icon::Down.draw(14., c.muted))
    }

    fn prompt_tools(&self, pane: &Pane) -> El {
        let c = self.data.colors;
        let n = pane.number;
        let trigger = self.model_trigger(pane);
        // A narrow pane keeps what a prompt needs, down to the send button.
        let roomy = self.places.fits(n, ROOMY);
        let tools = if pane.organizing() {
            self.organizer_options()
        } else {
            self.insert_tools(pane)
        };
        tools
            .key(format!("pane-{n}/tools"))
            .child(el().grow(1.))
            .children((roomy && !self.extend.hides("scores")).then(|| {
                crate::models::site::analysis_button(
                    format!("pane-{n}/model"),
                    "Model scores",
                    c,
                    Action::InPane(n, PaneAction::Show(Panel::Models)),
                )
            }))
            .child(trigger)
            .children((roomy && !self.is_away(pane)).then(|| self.fallback_trigger(pane)))
            .children(
                self.dictation_button(n)
                    .filter(|_| !self.extend.hides("voice")),
            )
            .child(el().w(4.))
            .child(self.send_button(pane))
    }

    fn send_button(&self, pane: &Pane) -> El {
        let c = self.data.colors;
        let n = pane.number;
        if let Some(id) = pane.target.thread
            && let Some(job) = self.jobs.get(&id)
        {
            let worker = job.handle.thread().id();
            let stop = row().key(format!("stop-{worker:?}")).child(stop_circle(
                format!("pane-{n}/stop"),
                c,
                Action::InPane(n, PaneAction::Stop(worker)),
            ));
            if self.can_queue(pane) && pane.composing() {
                row().center_y().gap(8.).child(stop).child(queue_circle(
                    format!("pane-{n}/queue"),
                    c,
                    Action::InPane(n, PaneAction::Send),
                ))
            } else {
                stop
            }
        } else {
            self.idle_send_button(pane)
        }
    }
    fn idle_send_button(&self, pane: &Pane) -> El {
        let c = self.data.colors;
        let n = pane.number;
        let enabled =
            !pane.draft.text.trim().is_empty() || !pane.files.is_empty() || !pane.quotes.is_empty();
        send_circle(
            format!("pane-{n}/send"),
            enabled,
            c,
            Action::InPane(n, PaneAction::Send),
        )
    }

    /// The composer's glass, with its outline.
    fn prompt_card(&self, pane: &Pane, multiple: bool) -> El {
        let c = self.data.colors;
        let outline = if c.corner.is_none() {
            c.text.alpha(if c.dark() { 0.05 } else { 0.08 })
        } else if pane.draft.focused {
            c.accent
        } else {
            c.text.alpha(0.4)
        };
        let card = c
            .frost(col().key(format!("pane-{}/card", pane.number)))
            .max_w(self.column_width())
            .w_full()
            .gap(if multiple { 4. } else { 8. })
            .px(8.)
            .pt(if multiple { 8. } else { 12. })
            .pb(8.)
            .radius(c.round(16.))
            .border(1., outline);
        if pane.number == self.active.number {
            let card = card.on_layout_tx(|s: &mut Self, [_, _, w, _], tx| {
                if (s.suggest.width - w).abs() < 0.5 {
                    tx.live_only();
                } else {
                    s.suggest.width = w;
                }
            });
            self.with_player(card, multiple)
        } else {
            card
        }
    }

    fn composer(&self, pane: &Pane, multiple: bool) -> El {
        let card = self.prompt_card(pane, multiple);
        let card = if pane.files.is_empty() {
            card
        } else {
            card.child(
                self.draft_files(pane)
                    .key(format!("pane-{}/attachments", pane.number)),
            )
        };
        let card = if pane.quotes.is_empty() {
            card
        } else {
            card.child(self.draft_quotes(pane))
        };
        let card = if pane.organizing() {
            card.child(
                self.organizer_scope(pane)
                    .key(format!("pane-{}/organizer", pane.number)),
            )
        } else {
            card
        };
        let card = self.goal_strip(pane, card);
        let card = self
            .action_hint(pane, card)
            .on_key_preview(Self::composer_escape)
            .child(
                self.stretched(pane, col().w_full())
                    .child(self.prompt_editor(pane, multiple))
                    .child(self.tall_button(pane)),
            )
            .child(self.prompt_tools(pane));
        let card = self.stretched(pane, card);
        self.stretched(pane, col())
            .center_y()
            .w_full()
            .px(if multiple { 10. } else { 18. })
            .pt(if multiple { 4. } else { 8. })
            .pb(if multiple { 10. } else { 16. })
            .gap(5.)
            .children(self.task_strip(pane))
            .children(
                self.stash_tab(pane, multiple)
                    .filter(|_| !self.extend.hides("stash")),
            )
            .children(self.prompt_panels(pane))
            .child(card)
    }
}

impl Panel {
    /// A choice that belongs to the composer, which a saved change leaves open.
    pub(crate) fn over_composer(self) -> bool {
        matches!(
            self,
            Self::Fallback | Self::Presets | Self::Picker | Self::Access
        )
    }
}

impl Studio {
    pub fn popup(&self, panel: Panel) -> bool {
        !matches!(
            panel,
            Panel::Welcome
                | Panel::Settings
                | Panel::Skills
                | Panel::Navigation
                | Panel::Pulls
                | Panel::Issues
                | Panel::Tasks
                | Panel::Storage
                | Panel::Talk
                | Panel::Market
        ) && (!matches!(panel, Panel::Actions | Panel::Catalog | Panel::Models)
            || !self.library_ui.page_mode)
    }

    fn with_popup(&self, layout: El, width: f32, height: f32) -> El {
        if self.panel.is_none_or(|p| p == Panel::Settings)
            && let Some(dialog) = self.reset_dialog(width, height)
        {
            return layout
                .children(self.reset_scrim(width, height))
                .child(dialog);
        }
        if self.panel == Some(Panel::Actions) && self.experiments.open {
            return layout.child(self.pop_centred(self.experiment_panel(width, height)));
        }
        let Some(panel) = self.panel.filter(|p| self.popup(*p)) else {
            return layout;
        };
        if panel.over_composer() {
            let shown = layout.child(self.choice_panel(panel, (width, height)));
            let menu = (panel == Panel::Presets).then(|| self.preset_menu());
            return shown.children(menu.flatten());
        }
        let c = if panel == Panel::Models {
            self.scores_colors()
        } else {
            self.data.colors
        };
        let (anchor, mw, mut mh) = panel_size(panel);
        match panel {
            Panel::Actions => mh = self.action_menu_height(),
            Panel::Stash if !self.editing_draft() => mh = self.stash_height(),
            Panel::Catalog if !self.editing_draft() => mh = self.catalog_height(),
            _ => (),
        }
        let w = (width - 24.).min(mw);
        let h = (height - if anchor.is_empty() { 60. } else { 106. }).min(mh);
        let mut overlay = col().key("quick-panel").w(w).h(h);
        overlay = c.popover(overlay);
        overlay = overlay.modal_tx(true, |s: &mut Self, tx| s.dismiss(tx));
        let overlay = overlay.child(self.panel_view(panel, w, Frame::default()));
        // A search stays where it opened, whatever it finds.
        let searches = panel == Panel::Stash && !self.editing_draft();
        let top = (height - h) / 2.;
        let top = if searches {
            top.min(height * 0.13)
        } else {
            top
        };
        layout.child(if anchor.is_empty() {
            self.pop_centred(overlay.pin(Some((width - w) / 2.), Some(top), None, None))
        } else {
            self.attach(
                overlay,
                format!("pane-{}/{anchor}", self.active.number),
                (rune::Side::Top, rune::Align::Center, 6.),
            )
        })
    }
}

/// The open thread's name. A double-click opens it for writing.
fn panel_size(panel: Panel) -> (&'static str, f32, f32) {
    match panel {
        Panel::Catalog => ("prompts", 300., 340.),
        Panel::Actions => ("actions", 320., 340.),
        Panel::Models => ("model", 730., 364.),
        Panel::Quit | Panel::Discard | Panel::Update | Panel::Fresh => ("", 400., 208.),
        Panel::Project => ("", 520., 480.),
        Panel::Folder => ("", 490., 330.),
        Panel::Stash => ("", 620., 400.),
        Panel::Typed => ("", 900., 600.),
        Panel::Refine => ("", 960., 620.),
        Panel::Manage => ("", 520., 300.),
        Panel::Providers => ("", 490., 396.),
        Panel::Help => ("", 530., 460.),
        Panel::Combine | Panel::Organize => ("", 590., 444.),
        Panel::AddProfile | Panel::Import => ("", 620., 540.),
        _ => ("", 728., 560.),
    }
}

impl Studio {
    fn insert_tools(&self, pane: &Pane) -> El {
        let n = pane.number;
        let away = self.is_away(pane);
        let shown = |part: &str| !self.extend.hides(part);
        // "/" and "!" open these two as well, so they make room first.
        let room = self.has_room_for_all(pane);
        let prompts = (shown("prompts") && room).then(|| {
            let show = Action::InPane(n, PaneAction::Show(Panel::Catalog));
            let words = ("prompts", "Prompts", "Prompt catalog");
            self.prompt_tool(pane, words, Icon::Catalog, show)
        });
        let actions = (shown("actions") && !away && room).then(|| {
            let show = Action::InPane(n, PaneAction::Show(Panel::Actions));
            let words = ("actions", "Actions", "Actions  !");
            self.prompt_tool(pane, words, Icon::Actions, show)
        });
        let select = Action::InPane(n, PaneAction::File(crate::files::Input::Select));
        let attach = ("attach", "Attach", "Attach files");
        let own = n == self.active.number;
        row()
            .center_y()
            .gap(3.)
            .child(self.prompt_tool(pane, attach, Icon::Clip, select))
            .children(prompts)
            .children(actions)
            .children((!away).then(|| self.access_tool(pane)))
            .children(
                (own && shown("history"))
                    .then(|| self.typed_button(n))
                    .flatten(),
            )
            .children(
                self.extension_buttons(Place::Prompt)
                    .into_iter()
                    .filter(|_| own),
            )
    }
}

#[cfg(test)]
mod dock_tests {
    use crate::tests::fixture;
    use anyhow::{Context, Result};

    #[test]
    fn the_last_reply_ends_above_the_composer() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut rt = fixture(&dir, 1, 5)?;
        let check = |rt: &mut rune::Runtime<crate::Studio>| -> Result<()> {
            for _ in 0..6 {
                rt.frame(0.04);
            }
            let rect = |rt: &rune::Runtime<crate::Studio>, key: &str| {
                rt.elements()
                    .into_iter()
                    .find(|e| e.key.as_deref() == Some(key))
                    .map(|e| e.rect)
            };
            let [_, y, _, h] = rect(rt, "response-10").context("reply")?;
            let [_, top, _, tall] = rect(rt, "pane-1/dock").context("dock")?;
            assert!(
                y + h <= top + 1.,
                "reply {y}+{h}, dock {top}+{tall}, kept {:?}",
                rt.state.docks
            );
            Ok(())
        };
        check(&mut rt)?;
        rt.paste("One\nTwo\nThree\nFour");
        check(&mut rt)
    }
}
