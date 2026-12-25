//! The iPhone's card for a message: the system's text view and buttons on one
//! piece of glass, and what stands over it.
use super::{
    Icon, Room, Style,
    apple::{BAR, Bar, Item},
    composer::Go,
    tools::back,
};
use crate::{
    Page, Query, State,
    aside::{Next, Sheet},
    outbox::Queue,
    send_grace::MAX_PROMPT_BYTES,
};
use rune::{Align, El, TextEdit, col, el, text};
use serde_json::{Value, json};

/// The card with one line of text.
const LEAST: f32 = 96.;
const GAP: f32 = 8.;
/// One capsule over the card.
const STRIP: f32 = 44.;

fn values(items: &[Item]) -> Vec<Value> {
    items.iter().map(Item::json).collect()
}

fn write_first(s: &mut State, text: &str) {
    s.aside.first = TextEdit::new(text);
}

impl Style<'_> {
    /// The field for the open thread, or for a new one.
    fn words_item(&self, s: &State, place: &str) -> Item {
        if s.page == Page::Start {
            let field =
                Item::still(place, "Describe a task").hears(|s, text, _| write_first(s, text));
            return self.typed(field, "first", &s.aside.first.text);
        }
        let field = Item::still(place, "Ask for changes or anything else").hears(|s, text, tx| {
            s.draft = TextEdit::new(text);
            s.defer_draft(tx);
        });
        self.typed(field, "draft", &s.draft.text)
    }

    /// The card. `place` is the page's own, so each keeps its text view.
    fn writer(&self, s: &State, place: &str, tools: (Vec<Item>, Vec<Item>)) -> (El, f32) {
        let Some(native) = self.native else {
            return (el(), 0.);
        };
        let (leading, trailing) = tools;
        let field = self.words_item(s, place);
        let expand = Item::new("expand", "Write on the whole screen", State::write_large)
            .icon(Icon::Expand)
            .when("small", true)
            .color("ink", self.muted);
        let spec = json!({
            "kind": "composer",
            "field": field.json(),
            "max": MAX_PROMPT_BYTES,
            "expand": expand.json(),
            "leading": values(&leading),
            "trailing": values(&trailing),
        });
        self.teach(&[field, expand]);
        self.teach(&leading);
        self.teach(&trailing);
        let tall = native.tall(place, LEAST);
        (self.host(place, tall, spec), tall)
    }

    /// The round button that sends or queues.
    fn go_item(&self, go: Go) -> Item {
        let act = go.act;
        Item::new(go.key, go.name, move |s, _| act(s))
            .icon(go.icon)
            .with("style", "filled")
            .color("tint", self.ink)
            .color("ink", self.on_ink)
            .when("off", !go.ready)
    }

    fn model_item(&self, s: &State, model: &str) -> Item {
        // The list is read again each time the menu opens, as the sheet did.
        self.teach(&[Item::new("models-open", "", |s, _| s.ask_models())
            .always()
            .quiet()]);
        Item::still("model", format!("Model: {model}"))
            .with("title", model)
            .with("opens", "models-open")
            .with("style", "plain")
            .color("ink", self.muted)
            .when("small", true)
            .menu(Self::model_menu(s))
    }

    fn draft_items(&self, s: &State) -> (Vec<Item>, Vec<Item>) {
        let mut leading = Vec::new();
        let files = s.selected().len();
        if s.can_attach() || files > 0 {
            let add = Item::new("attach", "Attachments", |s, _| {
                s.pause_queue();
                s.page = Page::Files;
            });
            let mut add = add.icon(Icon::Add).color("ink", self.muted);
            if files > 0 {
                add = add.with("title", files.to_string());
            }
            leading.push(add);
        }
        let mut all = s.ws.threads.iter();
        let provider = all
            .find(|t| t.id == s.thread)
            .map_or("", |t| t.provider.as_str());
        let model = s
            .fact(s.thread)
            .and_then(|f| f.model.as_deref())
            .unwrap_or(provider);
        leading.push(self.model_item(s, model));
        let mut trailing = Vec::new();
        if s.transcript.running
            && let Some(turn) = s.transcript.turn.clone()
        {
            let id = s.thread;
            let stop = Item::new("stop", "Stop", move |s, _| {
                s.request(Query::Stop(id, turn.clone()));
            });
            trailing.push(
                stop.icon(Icon::Stop)
                    .with("style", "filled")
                    .color("tint", self.danger)
                    .color("ink", self.screen),
            );
        }
        trailing.extend(Self::sends(s).map(|go| self.go_item(go)));
        (leading, trailing)
    }

    /// The card of the open thread with what stands over it, and how high it is.
    pub(super) fn native_composer(&self, s: &State) -> (El, f32) {
        let (card, tall) = self.writer(s, "chat/draft", self.draft_items(s));
        let mut whole = col().w_full().px(10.).gap(GAP);
        let mut height = tall;
        if let Some(request) = s.pending_review() {
            let ticket = request.ticket.clone();
            let review = Item::new("review-tool", "Review request", move |s, _| {
                s.open_review(&ticket);
            });
            let review = review
                .with("title", "Approval needed")
                .when("wide", true)
                .with("style", "prominent")
                .color("tint", self.warn)
                .color("ink", self.screen);
            whole = whole.child(self.single("chat/review", STRIP, review));
            height += STRIP + GAP;
        }
        if let Some(tasks) = task_items(s) {
            whole = whole.child(self.together(("bar", "chat/tasks"), STRIP, &tasks));
            height += STRIP + GAP;
        }
        if let Some(queue) = s.queue() {
            let items = self.queue_items(s, queue);
            whole = whole.child(self.together(("bar", "chat/queue"), STRIP, &items));
            height += STRIP + GAP;
        }
        (whole.child(card), height)
    }

    fn queue_items(&self, s: &State, queue: &Queue) -> Vec<Item> {
        let changed = s.queue_changed();
        let last = queue.items.len().saturating_sub(1);
        let open = Item::new(
            "follow-ups",
            super::composer::queue_name(s, queue),
            |s, _| {
                s.review_queue();
            },
        );
        let mut all = vec![open.titled().icon(Icon::Queue)];
        if s.can_hurry() {
            let now = Item::new("send-now", "Send now", |s, _| s.hurry_queue());
            all.push(now.titled().color("ink", self.blue));
        }
        if !changed {
            let (icon, name) = if queue.running {
                (Icon::Pause, "Pause")
            } else {
                (Icon::Play, "Resume")
            };
            all.push(Item::new("toggle-queue", name, |s, _| s.toggle_queue()).icon(icon));
        }
        let back = Item::new("withdraw-last", "Take back the last one", move |s, tx| {
            s.withdraw(last, tx);
        });
        all.push(back.icon(Icon::UndoEdit));
        all
    }

    /// The whole screen for a long message, down to the keyboard.
    pub(super) fn native_writing(&self, s: &State, room: Room) -> El {
        let small = Item::new("shrink", "Smaller", |s, _| s.back()).always();
        let send = if s.page == Page::Start {
            Some(begin(s))
        } else {
            Self::sends(s)
        };
        let send = send.map(|go| self.go_item(go).with("style", "prominent"));
        let bar = Bar {
            leading: vec![small.icon(Icon::Restore)],
            trailing: send.into_iter().collect(),
            ..Bar::default()
        };
        let place = if s.page == Page::Start {
            "writing/first"
        } else {
            "writing/draft"
        };
        let field = self.words_item(s, place);
        let spec = json!({
            "kind": "composer",
            "whole": true,
            "field": field.json(),
            "max": MAX_PROMPT_BYTES,
        });
        self.teach(&[field]);
        let words = self.native.map(|native| native.place(place, &spec));
        let words = words.map(|el| el.w_full().grow(1.).min_h(0.).shrink());
        let mut page = col()
            .w_full()
            .h_full()
            .pt(room.top)
            .pb(room.bottom.max(10.))
            .child(self.nav("writing/nav", &bar))
            .child(
                col()
                    .w_full()
                    .grow(1.)
                    .min_h(0.)
                    .shrink()
                    .px(15.)
                    .children(words),
            );
        if !s.error.is_empty() {
            page = page.child(col().w_full().px(12.).pt(8.).child(self.trouble(&s.error)));
        }
        page
    }

    /// A new thread: what it is about, where, and on what.
    pub(super) fn native_start(&self, s: &State, room: Room) -> El {
        let id = s.aside.project.unwrap_or_default();
        let name = super::home::place_name(s, id);
        let project = Item::still("start-project", "Choose the project")
            .with("title", name)
            .icon(if s.loose(id) {
                Icon::Chat
            } else {
                Icon::Folder
            })
            .with("style", "glass")
            .menu(self.projects(s));
        let bar = Bar {
            leading: vec![back()],
            middle: Some(project),
            ..Bar::default()
        };
        let ask = text("What should we build?")
            .font(self.font(26., 600.))
            .color(self.text)
            .align(Align::Center);
        let mut page = col()
            .w_full()
            .h_full()
            .pt(room.top)
            .pb(room.bottom.max(10.))
            .child(self.nav("start/nav", &bar))
            .child(col().w_full().grow(1.).px(30.).center().child(ask));
        if !s.error.is_empty() {
            page = page.child(col().w_full().px(12.).pb(8.).child(self.trouble(&s.error)));
        }
        let pick = &s.aside.pick;
        let model = pick
            .model
            .as_ref()
            .map_or(pick.provider.as_str(), |m| m.name.as_str());
        let mut leading = Vec::new();
        if s.ws.file_uploads {
            let add = Item::new("begin-files", "Attach files", |s, _| s.begin(Next::Files));
            leading.push(add.icon(Icon::Add).color("ink", self.muted));
        }
        leading.push(self.model_item(s, model));
        let send = self
            .go_item(begin(s))
            .when("busy", s.aside.starting.is_some());
        let (card, _) = self.writer(s, "start/first", (leading, vec![send]));
        page.child(col().w_full().px(10.).child(card))
    }

    /// The bar of a conversation: its name, where it is, and its tools.
    pub(super) fn native_chat_bar(&self, s: &State) -> El {
        let id = s.thread;
        let thread = s.ws.threads.iter().find(|t| t.id == id);
        let title = thread.map_or("Thread", |t| match t.title.as_str() {
            "" => "New thread",
            title => title,
        });
        let project = thread.map_or("", |t| super::home::project_name(s, t.project));
        let computer = super::computers::known_name(s, crate::fleet::ids::slot(id));
        let (words, toned) = if s.aside.offline {
            ("Reconnecting…".to_owned(), 0)
        } else {
            let places: Vec<&str> = [Some(project), computer]
                .into_iter()
                .flatten()
                .filter(|name| !name.is_empty())
                .collect();
            (places.join(" · "), project.encode_utf16().count())
        };
        let mut trailing = Vec::new();
        if super::chat::family(s) {
            trailing.push(Item::new("agents", "Agents", |s, _| s.open_agents()).icon(Icon::Branch));
        }
        let open = s.aside.tasks.iter().filter(|t| t.state != "done").count();
        let mut tasks = Item::new("tasks", "Tasks", |s, tx| s.show_sheet(Sheet::Tasks, tx));
        if open > 0 {
            tasks = tasks.with("badge", open.to_string());
        }
        trailing.push(tasks.icon(Icon::Tasks));
        let more = Item::still("more", "Thread options").icon(Icon::More);
        trailing.push(more.menu(super::sheets::thread(s, id)));
        let bar = Bar {
            title: title.into(),
            under: (!words.is_empty()).then(|| (words, toned, self.tone(project))),
            leading: vec![back()],
            trailing,
            ..Bar::default()
        };
        self.nav("chat/nav", &bar)
    }

    /// A conversation that runs under its bar and its card.
    pub(super) fn native_chat(&self, s: &State, room: Room) -> El {
        let mut head = room.top + BAR;
        let mut bars = col().w_full().child(self.native_chat_bar(s));
        if let Some(pages) = self.native_history(s) {
            bars = bars.child(col().w_full().px(16.).child(pages));
            head += 44.;
        }
        let (card, mut foot) = if s.ws.control {
            self.native_composer(s)
        } else {
            (el(), 0.)
        };
        let mut end = col().w_full().gap(GAP).pb(room.bottom.max(10.));
        let kept = "Drafts are not kept on this phone now. Send or copy them.";
        let mut troubles = vec![s.error.as_str()];
        if s.recovery.failed {
            troubles.push(kept);
        }
        for words in troubles.into_iter().filter(|words| !words.is_empty()) {
            end = end.child(col().w_full().px(12.).child(self.trouble(words)));
            foot += STRIP + GAP;
        }
        end = end.children(self.looking(s)).child(card);
        let foot = foot + room.bottom.max(10.) + GAP;
        let list = self.message_list(s, room, (head + 6., foot + 14.));
        let edge = Some(0.);
        self.under(room, head + 10., list, bars)
            .child(end.pin(edge, None, edge, edge))
    }

    fn native_history(&self, s: &State) -> Option<El> {
        let jump = |key: &str, name: &str, before: i64| {
            Item::new(key, name, move |s, _| {
                s.request(Query::Messages(s.thread, before));
            })
        };
        let away = s.before != 0;
        let newer = s.newer.back().copied().filter(|_| away);
        let mut all = Vec::new();
        all.extend(s.transcript.older.map(|id| jump("older", "Older", id)));
        all.extend(newer.map(|id| jump("newer", "Newer", id)));
        all.extend(away.then(|| jump("latest", "Latest", 0)));
        (!all.is_empty()).then(|| self.buttons("chat/history", all))
    }
}

/// Sends the first message of a new thread.
fn begin(s: &State) -> Go {
    Go {
        key: "begin",
        name: "Send",
        icon: Icon::ArrowUp,
        ready: !s.aside.first.text.trim().is_empty(),
        act: |s| s.begin(Next::Send),
    }
}

/// The step the agent is on, until the list is done. Opens the list.
fn task_items(s: &State) -> Option<Vec<Item>> {
    let tasks = &s.aside.tasks;
    let mut open = tasks.iter().filter(|t| t.state != "done");
    let now = tasks
        .iter()
        .find(|t| t.state == "doing")
        .or_else(|| open.next())?;
    let done = tasks.iter().filter(|t| t.state == "done").count();
    let all = tasks.len();
    let show =
        |key: &str, label: String| Item::new(key, label, |s, tx| s.show_sheet(Sheet::Tasks, tx));
    Some(vec![
        show("task-strip", format!("Tasks, {done} of {all} done"))
            .with("title", now.title.clone())
            .icon(Icon::Tasks),
        show("task-count", format!("{done} of {all} done")).with("title", format!("{done}/{all}")),
    ])
}
