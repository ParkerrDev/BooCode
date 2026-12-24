//! The Experimental panel: what a request may leave out to be smaller.
use crate::{
    Action, Event, Studio,
    controls::{CAPTION, Icon, LABEL, TITLE, button, scroll, small},
    fallback::chain::{segment, segments},
    frame::Frame,
    harness::tokens,
    settings::{Display, switch},
};
use omarchycode::lab::{History, Lab, Preview, Trick};
use rune::{Color, El, TextStyle, Tx, col, el, row, text};
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
pub enum Input {
    Set(Lab),
    /// The next prompt of this thread goes without history.
    Alone(i64, bool),
}

impl Input {
    pub fn apply(self, store: &omarchycode::Store) -> omarchycode::Result<()> {
        match self {
            Self::Set(lab) => store.set_lab(&lab),
            Self::Alone(thread, on) => store.set_lab_alone(thread, on),
        }
    }
}

/// What the preview was asked for: a thread and its draft.
type Asked = (i64, String);

#[derive(Default)]
pub struct State {
    preview: Option<(i64, Preview)>,
    asked: Option<Asked>,
    wait: Option<Instant>,
}

impl State {
    /// The workspace changed, so what a prompt carries may have.
    pub fn stale(&mut self) {
        self.asked = None;
    }
}

const KEEP: [u8; 6] = [0, 1, 2, 3, 5, 10];
const BUDGET: [u32; 7] = [500, 1_000, 2_000, 4_000, 8_000, 16_000, 24_000];
const SHORTEN: [u32; 5] = [0, 250, 500, 1_000, 2_000];

/// The value beside this one in a list of steps.
fn beside<T: Copy + PartialOrd>(all: &[T], now: T, up: bool) -> Option<T> {
    if up {
        all.iter().copied().find(|v| *v > now)
    } else {
        all.iter().rev().copied().find(|v| *v < now)
    }
}

impl Studio {
    pub(crate) fn lab_open(&self) -> bool {
        self.display.lab.0 && !self.display.inspector
    }

    pub fn lab_toggle(&self) -> El {
        let c = self.data.colors;
        let open = self.lab_open();
        let action = Action::Display(Display {
            lab: crate::expert::Shown(!open),
            inspector: false,
            activity: crate::expert::Shown(false),
            ..self.display
        });
        let ink = if self.data.lab.on { c.signal } else { c.text };
        let label = if self.data.lab.on {
            "Experimental, on"
        } else {
            "Experimental"
        };
        button("lab", label, c, action)
            .checked(open)
            .w(28.)
            .h(28.)
            .px(0.)
            .center()
            .help(label)
            .fill(if open { c.tint } else { Color::TRANSPARENT })
            .child(Icon::Flask.draw(16., ink))
    }

    /// Works out what the draft would carry, a moment after typing.
    pub(crate) fn poll_lab(&mut self, tx: &mut Tx) -> bool {
        const PAUSE: Duration = Duration::from_millis(300);
        let Some(thread) = self.active.target.thread.filter(|_| self.lab_open()) else {
            return false;
        };
        let draft = &self.active.draft.text;
        if self
            .lab
            .asked
            .as_ref()
            .is_some_and(|(id, text)| *id == thread && text == draft)
        {
            return false;
        }
        let now = Instant::now();
        if self.lab.wait.is_some_and(|until| until > now) {
            tx.wake_after(PAUSE);
            return false;
        }
        let Some(worker) = &self.worker else {
            return false;
        };
        let prompt = draft.clone();
        self.lab.wait = now.checked_add(PAUSE);
        self.lab.asked = Some((thread, prompt.clone()));
        let task = worker.task(move |store| match store.lab_preview(thread, &prompt) {
            Ok(preview) => Event::Lab(thread, preview),
            Err(e) => Event::Failed(e.to_string()),
        });
        if let Err(e) = task {
            self.note = Some(e.to_string());
        }
        false
    }

    pub(crate) fn lab_read(&mut self, thread: i64, preview: Preview) {
        self.lab.preview = Some((thread, preview));
    }

    pub(crate) fn lab_panel(&self, frame: Frame) -> El {
        let c = self.data.colors;
        let lab = &self.data.lab;
        let title = frame
            .band(row())
            .center_y()
            .gap(8.)
            .px(6.)
            .pr(frame.trailing + 6.)
            .h(crate::frame::HEIGHT)
            .child(Icon::Flask.draw(16., c.muted))
            .child(text("Experimental").font(TITLE).color(c.text).grow(1.))
            .child(self.lab_master());
        let mut body = col().w_full().gap(10.).pb(16.);
        if !lab.on {
            body = body.child(
                text("These may change answers.")
                    .font(CAPTION)
                    .color(c.muted)
                    .wrap()
                    .px(6.),
            );
        }
        let rest = col()
            .w_full()
            .gap(10.)
            .opacity(if lab.on { 1. } else { 0.45 })
            .children(self.lab_next())
            .child(self.lab_history())
            .children(self.lab_cards());
        let body = body.child(rest);
        row().h_full().child(self.edge(true)).child(
            col()
                .key("lab-panel")
                .w(self.splits.inspector() - 5.)
                .h_full()
                .px(8.)
                .child(title)
                .child(scroll("lab-settings").child(body)),
        )
    }

    fn lab_cards(&self) -> [El; 2] {
        [
            self.lab_card(
                "Leave out",
                &[
                    (
                        Trick::Code,
                        "Code in old replies",
                        "Earlier replies go along without their code blocks",
                    ),
                    (
                        Trick::Lean,
                        "MCP servers and skills",
                        "For Claude and Codex. Your instructions stay",
                    ),
                    (
                        Trick::Tools,
                        "BooCode tools",
                        "Agents cannot see or change this app, its tasks included",
                    ),
                ],
            ),
            self.lab_card(
                "Ask for",
                &[
                    (Trick::Brief, "Short answers", "Adds one line to the prompt"),
                    (
                        Trick::Diffs,
                        "Only changed lines",
                        "Adds one line to the prompt",
                    ),
                ],
            ),
        ]
    }

    fn lab_master(&self) -> El {
        let c = self.data.colors;
        let lab = &self.data.lab;
        let next = Lab {
            on: !lab.on,
            ..lab.clone()
        };
        let label = if lab.on {
            "Experiments, on"
        } else {
            "Experiments, off"
        };
        button("lab-on", label, c, Action::Lab(Input::Set(next)))
            .role("switch")
            .px(4.)
            .child(switch(c, lab.on))
    }

    /// How much history the draft would carry.
    fn lab_next(&self) -> Option<El> {
        let c = self.data.colors;
        let thread = self.active.target.thread?;
        let (_, preview) = self.lab.preview.as_ref().filter(|(id, _)| *id == thread)?;
        let alone = self.data.lab_alone.contains(&thread);
        let size = |n: usize| tokens(u64::try_from(n).unwrap_or_default());
        let whole = if preview.plain == preview.tokens {
            format!("{} messages", preview.messages)
        } else {
            format!("{} messages, not {}", preview.messages, size(preview.plain))
        };
        let card = self.lab_section("Next prompt carries").child(
            row()
                .center_y()
                .gap(8.)
                .child(
                    text(format!("≈ {} tokens", size(preview.tokens)))
                        .key("lab-carries")
                        .font(TextStyle::new(22., 600.))
                        .color(c.text),
                )
                .child(
                    text(whole)
                        .font(CAPTION)
                        .color(c.muted)
                        .wrap()
                        .grow(1.)
                        .w(0.),
                ),
        );
        Some(card.child(self.lab_line(
            "lab-alone",
            ("Send it without history", "This prompt only"),
            alone,
            Input::Alone(thread, !alone),
        )))
    }

    fn lab_modes(&self) -> El {
        let c = self.data.colors;
        let lab = &self.data.lab;
        let mut modes = segments("lab-history", c);
        for (history, name, about) in [
            (
                History::Relevant,
                "Relevant",
                "Only messages about what the prompt is about",
            ),
            (History::Newest, "Newest", "The latest messages that fit"),
            (History::None, "None", "Every prompt starts fresh"),
        ] {
            let next = Lab {
                history,
                ..lab.clone()
            };
            let key = format!("lab-history-{name}").to_ascii_lowercase();
            let on = lab.history == history;
            modes =
                modes.child(segment(key, name, on, c, Action::Lab(Input::Set(next))).help(about));
        }
        modes
    }

    fn lab_history(&self) -> El {
        let lab = &self.data.lab;
        let modes = self.lab_modes();
        let card = self.lab_section("History").child(row().child(modes));
        if lab.history == History::None {
            return card;
        }
        let set = |edit: fn(&mut Lab, u32), value: Option<u32>| {
            value.map(|v| {
                let mut next = lab.clone();
                edit(&mut next, v);
                Input::Set(next)
            })
        };
        let keep = |up| {
            beside(&KEEP, lab.keep, up).map(|keep| {
                Input::Set(Lab {
                    keep,
                    ..lab.clone()
                })
            })
        };
        let budget = |up| set(|l, v| l.budget = v, beside(&BUDGET, lab.budget, up));
        let shorten = |up| set(|l, v| l.shorten = v, beside(&SHORTEN, lab.shorten, up));
        let most = |n: u32| {
            if n == 0 {
                "Off".to_owned()
            } else {
                tokens(u64::from(n))
            }
        };
        let card = if lab.history == History::Relevant {
            card.child(self.lab_step(
                "keep",
                ("Always keep the last", "Prompts with their replies"),
                lab.keep.to_string(),
                [keep(false), keep(true)],
            ))
        } else {
            card
        };
        card.child(self.lab_step(
            "budget",
            ("Most tokens", "Of history in one prompt"),
            most(lab.budget),
            [budget(false), budget(true)],
        ))
        .child(self.lab_step(
            "shorten",
            ("Shorten messages to", "Keeps the start and the end of each"),
            most(lab.shorten),
            [shorten(false), shorten(true)],
        ))
    }

    fn lab_card(&self, title: &str, tricks: &[(Trick, &'static str, &'static str)]) -> El {
        let lab = &self.data.lab;
        let mut card = self.lab_section(title);
        for (trick, name, about) in tricks {
            let on = lab.tricks.contains(trick);
            let mut next = lab.clone();
            if on {
                next.tricks.remove(trick);
            } else {
                next.tricks.insert(*trick);
            }
            let key = format!("lab-{trick:?}").to_ascii_lowercase();
            card = card.child(self.lab_line(&key, (name, about), on, Input::Set(next)));
        }
        card
    }

    fn lab_section(&self, title: &str) -> El {
        let c = self.data.colors;
        col()
            .w_full()
            .padding(12.)
            .gap(6.)
            .radius(c.round(12.))
            .fill(c.rail)
            .border(1., c.line.alpha(0.65))
            .child(text(title.to_owned()).font(CAPTION).color(c.muted))
    }

    fn lab_line(&self, key: &str, (name, about): (&str, &str), on: bool, input: Input) -> El {
        let c = self.data.colors;
        let label = format!("{name}, {}", if on { "on" } else { "off" });
        button(key.to_owned(), label, c, Action::Lab(input))
            .role("switch")
            .disabled(!self.data.lab.on)
            .help(about.to_owned())
            .w_full()
            .h(28.)
            .px(0.)
            .hover(c.text.alpha(0.))
            .child(text(name.to_owned()).font(LABEL).color(c.text).grow(1.))
            .child(switch(c, on))
    }

    fn lab_step(
        &self,
        key: &str,
        (name, about): (&str, &str),
        value: String,
        steps: [Option<Input>; 2],
    ) -> El {
        let c = self.data.colors;
        let [less, more] = steps.map(|step| step.filter(|_| self.data.lab.on));
        let press = |key: String, label: &'static str, icon: Icon, input: Option<Input>| {
            let off = input.is_none();
            let input = input.unwrap_or_else(|| Input::Set(self.data.lab.clone()));
            small(key, label, icon, c, Action::Lab(input))
                .w(24.)
                .h(24.)
                .disabled(off)
        };
        row()
            .h(28.)
            .center_y()
            .help(about.to_owned())
            .child(text(name.to_owned()).font(LABEL).color(c.text).grow(1.))
            .child(press(format!("lab-{key}-less"), "Less", Icon::Minus, less))
            .child(
                row()
                    .w(38.)
                    .center()
                    .child(text(value).font(LABEL).color(c.text)),
            )
            .child(press(format!("lab-{key}-more"), "More", Icon::Add, more))
            .child(el())
    }
}
