//! Refine prompt: the filler goes at once, a model puts the rest in order,
//! and the person edits it, asks for changes and goes back and forth until
//! it says exactly what they mean. Only then it replaces the prompt.
pub mod inline;

use crate::{
    Action, Panel, Studio,
    controls::{BODY, CAPTION, Icon, LABEL, TITLE, button, primary, scroll, small, spinning},
    settings::rows::{Choice, Line, card, outline, toggle},
    storage::{Input as Stored, pill},
};
use omarchycode::{
    interface::Preset,
    refine::{Ask, missing, tidy},
    switches::Switch,
};
use rune::{El, TextEdit, Tx, col, el, row, text, text_input};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

const VERSIONS: usize = 40;
/// What people ask for most, one press each.
const ASKS: [(&str, &str); 4] = [
    ("Shorter", "Make it shorter. Keep every request."),
    ("As a list", "Put it in one flat list."),
    ("As text", "Write it as plain text without a list."),
    (
        "Closer to mine",
        "Stay closer to my own words and order. Only cut what is empty.",
    ),
];

#[derive(Clone)]
pub enum Input {
    /// Refines what is selected in the prompt, or opens all of it.
    Open,
    StopPart,
    UndoPart,
    /// Asks the model, with what to change.
    Ask(Option<&'static str>),
    Stop,
    Version(usize),
    Use,
    Options,
    Model(Option<Preset>),
    StockStyle,
    ForgetLessons,
}

struct Version {
    text: String,
    /// What the model wrote, before the person changed it.
    given: Option<String>,
}

#[derive(Default)]
pub struct State {
    pane: u8,
    original: String,
    versions: Vec<Version>,
    at: usize,
    editor: TextEdit,
    want: TextEdit,
    busy: Option<Arc<AtomicBool>>,
    error: Option<String>,
    options: bool,
    style: TextEdit,
    model: Option<Preset>,
    lessons: u32,
    pub inline: inline::State,
}

impl State {
    pub fn sample(original: &str, refined: &str) -> Self {
        Self {
            pane: 1,
            original: original.into(),
            versions: vec![
                Version {
                    text: tidy(original),
                    given: None,
                },
                Version {
                    text: refined.into(),
                    given: Some(refined.into()),
                },
            ],
            at: 1,
            editor: TextEdit::new(refined),
            ..Self::default()
        }
    }

    /// Keeps what the person wrote into the version on show.
    fn keep(&mut self) {
        if let Some(version) = self.versions.get_mut(self.at) {
            version.text.clone_from(&self.editor.text);
        }
    }

    fn show(&mut self, at: usize) {
        self.keep();
        if let Some(version) = self.versions.get(at) {
            self.at = at;
            self.editor = TextEdit::new(version.text.clone());
        }
    }

    fn add(&mut self, version: Version) {
        self.keep();
        if self.versions.len() >= VERSIONS {
            self.versions.remove(0);
        }
        self.versions.push(version);
        self.at = self.versions.len().saturating_sub(1);
        let text = self.versions.last().map(|v| v.text.clone());
        self.editor = TextEdit::new(text.unwrap_or_default());
    }

    pub fn stop(&mut self) {
        if let Some(stop) = self.busy.take() {
            stop.store(true, Ordering::Release);
        }
    }
}

fn words(text: &str) -> usize {
    text.split_whitespace().count()
}

fn act(input: Input) -> Action {
    Action::Refine(input)
}

impl Studio {
    pub fn refine_input(&mut self, input: Input, tx: &mut Tx) {
        match input {
            Input::Open => {
                if !self.refine_part(tx) {
                    self.open_refine(tx);
                }
            }
            Input::StopPart => self.refine.inline.stop(),
            Input::UndoPart => self.undo_part(tx),
            Input::Ask(change) => self.ask_refine(change),
            Input::Stop => self.refine.stop(),
            Input::Version(at) => self.refine.show(at),
            Input::Use => self.use_refined(tx),
            Input::Options => {
                self.refine.options = !self.refine.options;
                if !self.refine.options {
                    self.save_style();
                }
            }
            Input::Model(model) => {
                self.refine.model.clone_from(&model);
                self.keep(move |s| s.set_refine_model(model.as_ref()));
            }
            Input::StockStyle => {
                self.refine.style = TextEdit::new(omarchycode::refine::DEFAULT_STYLE);
                self.save_style();
            }
            Input::ForgetLessons => self.ask(
                |store| store.refine_lessons(true),
                |s, answer, _| {
                    s.refine.lessons = s.got(answer).unwrap_or_default();
                },
            ),
        }
    }

    /// Nothing goes on once the dialog closes, and what was not used is in
    /// the prompt history.
    pub fn leave_refine(&mut self) {
        self.refine.stop();
        self.refine.keep();
        let versions = std::mem::take(&mut self.refine.versions);
        let place = self
            .pane(self.refine.pane)
            .map(|p| (p.target.project, p.target.thread));
        if let Some((project, thread)) = place {
            for version in versions.into_iter().skip(1) {
                let save = omarchycode::typed::Save {
                    over: None,
                    body: version.text,
                    end: omarchycode::typed::End::Typed,
                };
                self.keep(move |s| s.keep_typed(project, thread, &save).map(drop));
            }
        }
        if std::mem::take(&mut self.refine.options) {
            self.save_style();
        }
    }

    fn save_style(&mut self) {
        let text = self.refine.style.text.clone();
        self.keep(move |s| s.set_refine_style(&text));
    }

    fn open_refine(&mut self, tx: &mut Tx) {
        let original = crate::references::markdown(&self.active.draft);
        if original.trim().is_empty() {
            self.note = Some("Write a prompt first.".into());
            return;
        }
        self.show(Panel::Refine, tx);
        if self.panel != Some(Panel::Refine) {
            return;
        }
        self.refine.stop();
        self.refine.inline.stop();
        *self.refine = State {
            pane: self.active.number,
            ..State::default()
        };
        // The free part shows at once, so there is something to work with.
        self.refine.add(Version {
            text: tidy(&original),
            given: None,
        });
        self.refine.original = original;
        tx.focus("refined", false);
        self.ask(
            |store| {
                Ok((
                    store.refine_style(),
                    store.refine_model()?,
                    store.refine_lessons(false)?,
                ))
            },
            |s, answer, _| {
                if let Some((style, model, lessons)) = s.got(answer) {
                    s.refine.style = TextEdit::new(style);
                    s.refine.model = model;
                    s.refine.lessons = lessons;
                    s.ask_refine(None);
                }
            },
        );
    }

    /// The model that refines: the chosen one, or else the lightest of the
    /// person's presets that has usage left.
    fn refiner(&self) -> Preset {
        if let Some(chosen) = &self.refine.model {
            return chosen.clone();
        }
        let light = self.presets().into_iter().find(|p| self.preset_open(p));
        light.unwrap_or_else(|| Preset {
            provider: self.active.provider.clone(),
            ..Preset::default()
        })
    }

    fn ask_refine(&mut self, change: Option<&'static str>) {
        if self.refine.busy.is_some() || self.panel != Some(Panel::Refine) {
            return;
        }
        self.refine.keep();
        let typed = self.refine.want.text.trim().to_owned();
        let change = change
            .map(str::to_owned)
            .or(Some(typed))
            .filter(|c| !c.is_empty());
        let version = self.refine.editor.text.clone();
        let aware = self.data.switch(Switch::RefineThread) != 0;
        let ask = Ask {
            prompt: self.refine.original.clone(),
            change: change.map(|c| (version, c)),
            whole: None,
            thread: self.active.target.thread.filter(|_| aware),
            with: self.refiner(),
        };
        let stop = Arc::new(AtomicBool::new(false));
        self.refine.busy = Some(Arc::clone(&stop));
        self.refine.error = None;
        let mine = Arc::clone(&stop);
        self.ask(
            move |store| Ok(store.refine(&ask, &stop)),
            move |s, answer, _| {
                let current = s
                    .refine
                    .busy
                    .as_ref()
                    .is_some_and(|b| Arc::ptr_eq(b, &mine));
                if !current {
                    return;
                }
                s.refine.busy = None;
                match s.got(answer) {
                    Some(Ok(text)) => {
                        s.refine.want.clear();
                        s.refine.add(Version {
                            given: Some(text.clone()),
                            text,
                        });
                    }
                    Some(Err(error)) => s.refine.error = Some(error.to_string()),
                    None => (),
                }
            },
        );
    }

    fn use_refined(&mut self, tx: &mut Tx) {
        self.refine.keep();
        let Some(version) = self.refine.versions.get(self.refine.at) else {
            return;
        };
        let text = version.text.trim().to_owned();
        if text.is_empty() {
            return;
        }
        if let Some(given) = version.given.clone() {
            let kept = text.clone();
            self.keep(move |s| s.learn_refine(&given, &kept));
        }
        let number = self.refine.pane;
        self.refine.versions.clear();
        self.dismiss(tx);
        self.focus_pane(number, tx);
        self.put_prompt(&text, tx);
    }

    pub fn refine_button(&self, number: u8) -> El {
        let label = if self.part_chosen() {
            "Refine selection"
        } else {
            "Refine prompt"
        };
        small(
            format!("pane-{number}/refine"),
            label,
            Icon::Wand,
            self.data.colors,
            act(Input::Open),
        )
        .help(self.keys.hint(label, "refine"))
        .w(24.)
        .h(24.)
    }

    pub fn refine_view(&self) -> El {
        let c = self.data.colors;
        let state = &self.refine;
        let with = self.refiner();
        let head = row()
            .w_full()
            .center_y()
            .gap(8.)
            .child(Icon::Wand.draw(16., c.muted))
            .child(text("Refine prompt").font(TITLE).color(c.text).grow(1.))
            .child(
                button("refine-options", "How it refines", c, act(Input::Options))
                    .help("Model, style and what it learned")
                    .fill(if state.options {
                        c.tint
                    } else {
                        c.text.alpha(0.)
                    })
                    .child(self.provider_mark(&with.provider, 15.))
                    .child(text(self.preset_word(&with)).font(LABEL).color(c.muted))
                    .child(Icon::Sliders.draw(14., c.muted)),
            )
            .child(small("close-panel", "Close", Icon::X, c, Action::Dismiss));
        let body = row().grow(1.).min_h(0.).gap(12.);
        let body = if state.options {
            body.child(self.refine_options())
        } else {
            body.child(self.refine_original())
        };
        col()
            .grow(1.)
            .min_h(0.)
            .padding(14.)
            .gap(12.)
            .child(head)
            .child(body.child(self.refine_editor()))
            .child(self.refine_want())
            .child(self.refine_foot())
    }

    fn refine_side(&self, title: &str, count: usize) -> El {
        let c = self.data.colors;
        col()
            .grow(1.)
            .w(0.)
            .min_w(0.)
            .h_full()
            .padding(12.)
            .gap(8.)
            .radius(c.round(12.))
            .border(1., c.line)
            .child(
                row()
                    .child(text(title.to_owned()).font(CAPTION).color(c.muted).grow(1.))
                    .child(text(format!("{count} words")).font(CAPTION).color(c.muted)),
            )
    }

    fn refine_original(&self) -> El {
        let c = self.data.colors;
        let mine = &self.refine.original;
        self.refine_side("Yours", words(mine)).child(
            scroll("refine-original").child(
                text(mine.clone())
                    .font(BODY)
                    .color(c.muted)
                    .wrap_anywhere()
                    .selectable(true)
                    .w_full(),
            ),
        )
    }

    fn refine_editor(&self) -> El {
        let c = self.data.colors;
        let state = &self.refine;
        let editor = text_input(&state.editor, BODY)
            .key("refined")
            .label("Refined prompt")
            .color(c.text)
            .wrap_anywhere()
            .w_full()
            .on_edit(|s: &mut Self| &mut s.refine.editor);
        let side = self
            .refine_side("Refined, edit as you like", words(&state.editor.text))
            .border(
                1.,
                if state.editor.focused {
                    c.signal
                } else {
                    c.line
                },
            )
            .child(scroll("refine-editor").child(editor));
        let lost = missing(&state.original, &state.editor.text);
        side.children((!lost.is_empty()).then(|| {
            row()
                .gap(6.)
                .center_y()
                .child(Icon::Alert.draw(13., c.error))
                .child(
                    text(format!("Left out: {}", lost.join(", ")))
                        .font(CAPTION)
                        .color(c.error)
                        .truncate()
                        .min_w(0.)
                        .shrink(),
                )
        }))
    }

    /// Where the person says what is still wrong.
    fn refine_want(&self) -> El {
        let c = self.data.colors;
        let state = &self.refine;
        let field = row()
            .grow(1.)
            .min_w(0.)
            .h(34.)
            .px(10.)
            .center_y()
            .radius(c.round(9.))
            .border(1., if state.want.focused { c.signal } else { c.line })
            .child(
                text_input(&state.want, LABEL)
                    .key("refine-want")
                    .label("What should change?")
                    .placeholder("What should change?", c.muted)
                    .single_line()
                    .color(c.text)
                    .grow(1.)
                    .on_edit(|s: &mut Self| &mut s.refine.want)
                    .on_submit(|s: &mut Self, tx| s.act(act(Input::Ask(None)), tx)),
            );
        let mut line = row()
            .w_full()
            .gap(4.)
            .center_y()
            .child(field)
            .child(el().w(4.));
        for (name, ask) in ASKS {
            line = line.child(
                button(
                    format!("refine-{name}").to_ascii_lowercase(),
                    name,
                    c,
                    act(Input::Ask(Some(ask))),
                )
                .disabled(state.busy.is_some())
                .child(text(name).font(LABEL).color(c.muted)),
            );
        }
        line
    }

    /// The way between the versions, once there are some.
    fn refine_steps(&self, mut line: El) -> El {
        let c = self.data.colors;
        let state = &self.refine;
        let count = state.versions.len();
        if count > 1 {
            let step = |key: &str, label, icon, to: Option<usize>| {
                small(
                    key,
                    label,
                    icon,
                    c,
                    act(Input::Version(to.unwrap_or(state.at))),
                )
                .disabled(to.is_none())
            };
            let next = state.at.saturating_add(1);
            line = line
                .child(step(
                    "refine-before",
                    "Version before",
                    Icon::Back,
                    state.at.checked_sub(1),
                ))
                .child(
                    text(format!("{next} of {count}"))
                        .font(LABEL)
                        .color(c.muted),
                )
                .child(step(
                    "refine-after",
                    "Version after",
                    Icon::Forward,
                    (next < count).then_some(next),
                ));
        }
        line
    }

    fn refine_foot(&self) -> El {
        let c = self.data.colors;
        let state = &self.refine;
        let mut line = self.refine_steps(row().w_full().h(32.).gap(8.).center_y());
        line = if state.busy.is_some() {
            line.child(spinning(15., c.muted))
                .child(text("Refining…").font(LABEL).color(c.muted).grow(1.))
                .child(outline("refine-stop", "Stop", c, act(Input::Stop)))
        } else if let Some(error) = &state.error {
            line.child(
                text(error.clone())
                    .font(LABEL)
                    .color(c.error)
                    .truncate()
                    .grow(1.)
                    .min_w(0.)
                    .shrink(),
            )
            .child(outline(
                "refine-again",
                "Try again",
                c,
                act(Input::Ask(None)),
            ))
        } else {
            line.child(el().grow(1.))
                .child(outline("refine-cancel", "Cancel", c, Action::Dismiss))
        };
        let empty = state.editor.text.trim().is_empty();
        line.child(primary("refine-use", "Use this", c, act(Input::Use)).disabled(empty))
    }

    fn refine_toggles(&self) -> El {
        let c = self.data.colors;
        let learns = self.data.switch(Switch::RefineLearns) != 0;
        let thread = self.data.switch(Switch::RefineThread) != 0;
        let flip = |switch, on: bool| Action::Storage(Stored::Set(switch, i64::from(!on)));
        let lessons = match self.refine.lessons {
            0 => "Nothing learned yet".to_owned(),
            1 => "1 edit learned".into(),
            n => format!("{n} edits learned"),
        };
        let rows = [
            Line::new("refine-learns", "Learn from my edits", &lessons)
                .reset(self.refine.lessons > 0, || act(Input::ForgetLessons))
                .show(
                    c,
                    toggle(
                        "refine-learns-on",
                        "Learn from my edits",
                        learns,
                        c,
                        flip(Switch::RefineLearns, learns),
                    ),
                ),
            Line::new(
                "refine-thread",
                "See the open thread",
                "Costs a few more tokens",
            )
            .show(
                c,
                toggle(
                    "refine-thread-on",
                    "See the open thread",
                    thread,
                    c,
                    flip(Switch::RefineThread, thread),
                ),
            ),
        ];
        card(c, rows)
    }

    fn refine_options(&self) -> El {
        let c = self.data.colors;
        let style = text_input(&self.refine.style, LABEL)
            .key("refine-style")
            .label("How I like my prompts")
            .color(c.text)
            .wrap_anywhere()
            .w_full()
            .min_h(90.)
            .on_edit(|s: &mut Self| &mut s.refine.style);
        let title = |words: &str| text(words.to_owned()).font(CAPTION).color(c.muted);
        let changed = self.refine.style.text.trim() != omarchycode::refine::DEFAULT_STYLE.trim();
        col().grow(1.).w(0.).min_w(0.).h_full().child(
            scroll("refine-setup")
                .gap(8.)
                .child(title("Model"))
                .child(self.refine_models())
                .child(el().h(4.))
                .child(
                    row()
                        .h(20.)
                        .center_y()
                        .child(title("How I like my prompts").grow(1.))
                        .children(changed.then(|| {
                            crate::controls::tool(
                                "refine-stock",
                                "Reset to default",
                                Icon::UndoEdit,
                                c,
                                act(Input::StockStyle),
                            )
                        })),
                )
                .child(
                    col()
                        .w_full()
                        .padding(10.)
                        .radius(c.round(10.))
                        .border(1., c.line)
                        .child(style),
                )
                .child(self.refine_toggles()),
        )
    }

    fn refine_models(&self) -> El {
        let c = self.data.colors;
        let chosen = self.refine.model.as_ref();
        let mut all = row().w_full().gap(4.).flex_wrap().child(pill(
            c,
            Choice::new(
                "refine-model-auto",
                "Lightest",
                chosen.is_none(),
                act(Input::Model(None)),
            ),
        ));
        for (i, preset) in self.presets().into_iter().take(10).enumerate() {
            let word = self.preset_word(&preset);
            let on = chosen == Some(&preset);
            all = all.child(pill(
                c,
                Choice::new(
                    format!("refine-model-{i}"),
                    word,
                    on,
                    act(Input::Model(Some(preset))),
                ),
            ));
        }
        all
    }
}
