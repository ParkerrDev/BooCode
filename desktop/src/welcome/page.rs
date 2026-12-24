//! How the first page is laid out.
use super::{Input, act, rows::counted};
use crate::{
    Action, Studio,
    controls::{BODY, LABEL, brand, button, primary, scroll},
    fallback::chain::{segment, segments},
    settings::rows::outline,
    storage::size,
};
use omarchycode::setup::{After, Done, Step, T3};
use rune::{Edge, El, TextStyle, Transition, col, row, text};

impl Studio {
    pub fn welcome_header(&self, frame: crate::frame::Frame) -> El {
        let c = self.data.colors;
        let ui = &self.welcome;
        let skip = ui.done.is_none() && ui.step.is_none();
        frame
            .band(row())
            .key("welcome-header")
            .h(crate::frame::HEIGHT)
            .pl(14. + frame.leading)
            .pr(14. + frame.trailing)
            .center_y()
            .justify_end()
            .children(skip.then(|| {
                button("skip-setup", "Skip", c, Action::Dismiss)
                    .child(text("Skip").font(LABEL).color(c.muted))
            }))
    }

    pub fn welcome_page(&self) -> El {
        let ui = &self.welcome;
        let card = col().max_w(520.).w_full().gap(22.).padding(24.);
        let card = if self.account_open() {
            card.child(self.accounts_view(col().gap(10.)))
        } else if let Some(done) = &ui.done {
            self.welcome_done(card, done)
        } else {
            self.welcome_start(card)
        };
        scroll("welcome")
            .center_y()
            .child(rune::el().grow(1.))
            .child(card)
            .child(rune::el().grow(1.))
    }

    fn welcome_title(&self, title: &'static str) -> El {
        col()
            .key("welcome-title")
            .center_y()
            .gap(14.)
            .child(brand(48., None))
            .child(
                text(title)
                    .font(TextStyle::new(26., 620.))
                    .color(self.data.colors.text),
            )
    }

    fn welcome_start(&self, card: El) -> El {
        let ui = &self.welcome;
        let card = card.child(self.welcome_title("Welcome to BooCode"));
        let Some(found) = &ui.found else {
            return card;
        };
        if !ui.moving() {
            let open = wide("welcome-open", "Open BooCode", self, act(Input::Open));
            return card.child(self.accounts_view(col().gap(8.))).child(open);
        }
        let busy = ui.step.is_some();
        let start = wide("welcome-start", self.start_words(), self, act(Input::Start));
        let t3 = found.t3.as_ref().filter(|_| ui.t3_threads());
        card.child(self.welcome_rows(found))
            .children(t3.map(|t3| self.welcome_after(t3)))
            .child(
                col()
                    .gap(10.)
                    .child(start.disabled(busy))
                    .children(self.welcome_error()),
            )
    }

    fn start_words(&self) -> &'static str {
        match self.welcome.step {
            None => "Set up BooCode",
            Some(Step::Accounts | Step::Tools) => "Setting up…",
            Some(Step::Close) => "Closing T3 Code…",
            Some(Step::Threads | Step::Chats) => "Bringing threads…",
            Some(Step::Space) => "Freeing space…",
        }
    }

    /// Keep both apps or move, and what that means in a few words.
    fn welcome_after(&self, t3: &T3) -> El {
        let c = self.data.colors;
        let moving = self.welcome.after == After::Move;
        let words = match (moving, t3.running) {
            (false, _) => "T3 Code stays. Its new threads show up here too.".to_owned(),
            (true, 0) => format!("Closes and empties T3 Code. Frees {}.", size(t3.bytes)),
            (true, n) => format!(
                "Stops {}, then empties T3 Code. Frees {}.",
                counted(n, "running thread"),
                size(t3.bytes)
            ),
        };
        let choice = |key: &str, name, on, after| {
            let key = format!("welcome-{key}");
            segment(key, name, on, c, act(Input::After(after)))
                .h(30.)
                .disabled(self.welcome.step.is_some())
        };
        let line = text(words).font(LABEL).color(c.muted).wrap();
        col()
            .gap(8.)
            .child(
                row().w_full().child(
                    segments("welcome-after", c)
                        .child(choice("both", "Use both", !moving, After::Both))
                        .child(choice("move", "Move here", moving, After::Move)),
                ),
            )
            .child(row().w_full().center().child(line))
    }

    fn welcome_error(&self) -> Option<El> {
        let error = self.welcome.error.as_ref()?;
        Some(
            text(error.clone())
                .key("welcome-error")
                .font(LABEL)
                .color(self.data.colors.error)
                .wrap(),
        )
    }

    fn welcome_done(&self, mut card: El, done: &Done) -> El {
        let c = self.data.colors;
        card = card.child(self.welcome_title("You're all set"));
        if done.waiting {
            card = card.child(self.welcome_waiting());
        } else if let Some(bytes) = done.freed {
            let freed = text(format!("Freed {}", size(bytes)));
            let freed = freed.font(BODY).color(c.muted);
            card = card.child(row().w_full().center().child(freed));
        }
        card.child(self.phone_card())
            .children(self.welcome_error())
            .child(wide("welcome-open", "Open BooCode", self, act(Input::Open)))
    }

    /// The copy is here. T3 Code cannot be emptied while it is open.
    fn welcome_waiting(&self) -> El {
        let c = self.data.colors;
        let busy = self.welcome.step.is_some();
        self.paced(
            row()
                .key("welcome-waiting")
                .w_full()
                .px(16.)
                .py(12.)
                .gap(12.)
                .center_y()
                .radius(c.soft(14.))
                .fill(c.rail)
                .border(1., c.line)
                .child(
                    text("Close T3 Code to finish the move.")
                        .font(BODY)
                        .color(c.text)
                        .grow(1.)
                        .shrink()
                        .min_w(0.)
                        .wrap(),
                )
                .child(outline("welcome-finish", "Finish", c, act(Input::Finish)).disabled(busy)),
            Transition::move_edge(Edge::Top),
        )
    }
}

fn wide(key: &'static str, label: &'static str, s: &Studio, action: Action) -> El {
    primary(key, label, s.data.colors, action).h(44.).w_full()
}
