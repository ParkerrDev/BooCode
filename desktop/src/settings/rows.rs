//! T3 Code's settings rows: a titled section, its card, and one line per
//! setting with the control on the right and a reset beside a changed title.
use super::prefs::{Input, Prefs, Range};
use super::switch;
use crate::{
    Action, Studio,
    controls::{CAPTION, Icon, LABEL, TITLE, button, scroll},
    theme::Colors,
};
use rune::{
    Align, Cursor, Drag, El, Key, Phase, Side, TextEdit, TextStyle, Tx, col, el, row, text,
    text_input,
};

const HEADING: TextStyle = TextStyle::new(16., 600.);
const SELECT: f32 = 176.;
const SLIDER: f32 = 208.;

/// What a setting's line says, and how to put it back when it was changed.
pub struct Line<'a> {
    pub key: &'a str,
    pub title: &'a str,
    pub detail: &'a str,
    pub reset: Option<Action>,
    /// The title while it is being written.
    pub edit: Option<El>,
}

impl<'a> Line<'a> {
    pub fn new(key: &'a str, title: &'a str, detail: &'a str) -> Self {
        Self {
            key,
            title,
            detail,
            reset: None,
            edit: None,
        }
    }

    pub fn edit(mut self, field: Option<El>) -> Self {
        self.edit = field;
        self
    }

    /// Offer a reset while the setting is `changed`.
    pub fn reset(mut self, changed: bool, action: impl FnOnce() -> Action) -> Self {
        self.reset = changed.then(action);
        self
    }

    pub fn show(self, c: Colors, control: El) -> El {
        let words = text(self.title.to_owned())
            .font(TITLE)
            .color(c.text)
            .shrink()
            .min_w(0.)
            .wrap();
        let mut title = row()
            .center_y()
            .gap(6.)
            .min_h(20.)
            .child(self.edit.unwrap_or(words));
        if let Some(action) = self.reset {
            title = title.child(
                button(
                    format!("reset-{}", self.key),
                    format!("Reset {} to default", self.title.to_lowercase()),
                    c,
                    action,
                )
                .w(20.)
                .h(20.)
                .px(0.)
                .center()
                .radius(c.soft(5.))
                .help("Reset to default")
                .child(Icon::UndoEdit.draw(12., c.muted)),
            );
        }
        let mut words = col().grow(1.).shrink().min_w(0.).gap(4.).child(title);
        if !self.detail.is_empty() {
            words = words.child(
                text(self.detail.to_owned())
                    .font(CAPTION.lh(17.))
                    .color(c.muted)
                    .wrap(),
            );
        }
        row()
            .key(format!("setting-{}", self.key))
            .w_full()
            .center_y()
            .gap(24.)
            .px(16.)
            .py(12.)
            .child(words)
            .child(control)
    }
}

/// A card of rows split by hairlines.
pub fn card(c: Colors, rows: impl IntoIterator<Item = El>) -> El {
    let mut card = col()
        .w_full()
        .radius(c.round(12.).min(16.))
        .border(1., c.line.alpha(0.6))
        .fill(c.surface.alpha(0.4));
    for (i, item) in rows.into_iter().enumerate() {
        if i > 0 {
            card = card.child(el().h(1.).w_full().fill(c.line.alpha(0.5)));
        }
        card = card.child(item);
    }
    card
}

pub fn heading(c: Colors, title: &str) -> El {
    text(title.to_owned()).font(HEADING).color(c.text)
}

pub fn section(c: Colors, title: &str, rows: impl IntoIterator<Item = El>) -> El {
    col()
        .w_full()
        .gap(10.)
        .pb(20.)
        .child(row().px(16.).child(heading(c, title)))
        .child(card(c, rows))
}

pub fn outline(key: impl Into<String>, label: &str, c: Colors, action: Action) -> El {
    button(key, label, c, action)
        .h(30.)
        .px(12.)
        .border(1., c.line)
        .child(text(label.to_owned()).font(LABEL).color(c.text))
}

/// A framed one-line field that submits with Enter.
pub fn entry(
    (key, label): (&'static str, &'static str),
    edit: &TextEdit,
    c: Colors,
    on_edit: impl Fn(&mut Studio) -> &mut TextEdit + 'static,
    submit: Action,
) -> El {
    row()
        .grow(1.)
        .shrink()
        .min_w(0.)
        .h(32.)
        .px(10.)
        .center_y()
        .radius(c.round(8.))
        .border(1., if edit.focused { c.signal } else { c.line })
        .fill(c.background.alpha(0.4))
        .child(
            text_input(edit, LABEL)
                .key(key)
                .label(label)
                .placeholder(label, c.muted)
                .single_line()
                .color(c.text)
                .grow(1.)
                .shrink()
                .min_w(0.)
                .on_edit(on_edit)
                .on_submit(move |s: &mut Studio, tx| s.act(submit.clone(), tx)),
        )
}

/// A line that opens another page or panel.
pub fn jump(key: &str, title: &str, detail: &str, c: Colors, action: Action) -> El {
    Line::new(key, title, detail).show(
        c,
        button(key, title, c, action)
            .w(30.)
            .h(30.)
            .px(0.)
            .center()
            .help(title)
            .child(Icon::Chevron.draw(15., c.muted)),
    )
}

pub fn toggle(key: &str, title: &str, on: bool, c: Colors, action: Action) -> El {
    button(
        key,
        format!("{title}, {}", if on { "on" } else { "off" }),
        c,
        action,
    )
    .h(28.)
    .px(4.)
    .role("switch")
    .hover(c.text.alpha(0.))
    .child(switch(c, on))
}

/// One choice of a select.
pub struct Choice {
    pub id: String,
    pub label: String,
    pub on: bool,
    pub action: Action,
}

impl Choice {
    pub fn new(id: impl Into<String>, label: impl Into<String>, on: bool, action: Action) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            on,
            action,
        }
    }
}

/// The choices of a select over named values. Ids are the prefix and the name.
pub fn choices<T: Copy + PartialEq>(
    prefix: &str,
    all: &[(T, &'static str)],
    now: T,
    pick: impl Fn(T) -> Action,
) -> Vec<Choice> {
    all.iter()
        .map(|(value, name)| {
            let id = format!("{prefix}-{}", name.to_lowercase());
            Choice::new(id, *name, *value == now, pick(*value))
        })
        .collect()
}

type Set = fn(&mut Prefs, u16);

/// The value under the pointer on a rail `w` points wide with 8 points of
/// room for the knob at each end.
fn under(d: &Drag, range: Range) -> u16 {
    let part = ((d.x - 8.) / (d.w - 16.).max(1.)).clamp(0., 1.);
    let span = range.high.saturating_sub(range.low);
    let mut near = range.low;
    for at in (0..=span).step_by(usize::from(range.step.max(1))).take(512) {
        if f32::from(at) <= part.mul_add(f32::from(span), f32::from(range.step) / 2.) {
            near = range.low.saturating_add(at);
        }
    }
    range.fit(near)
}

/// The rail, the part of it that is on, and the knob between them.
fn knob(part: f32, c: Colors) -> [El; 3] {
    let line = |w, fill| el().absolute(0., 10.).w(w).h(4.).radius(2.).fill(fill);
    [
        line(SLIDER, c.text.alpha(0.14)),
        line(part.mul_add(SLIDER - 16., 8.), c.accent),
        el().absolute(part * (SLIDER - 16.), 4.)
            .w(16.)
            .h(16.)
            .radius(8.)
            .fill(c.text)
            .border(1., c.background),
    ]
}

fn badge(value: String, c: Colors) -> El {
    row()
        .h(22.)
        .px(7.)
        // Wide enough for every value, so the rail stays where it is.
        .min_w(58.)
        .center()
        .radius(c.soft(6.))
        .fill(c.text.alpha(0.07))
        .child(text(value).font(CAPTION.mono()).color(c.muted))
}

impl Studio {
    /// The trigger of the select `key`. Its menu is drawn by `settings_menu`.
    pub fn dropdown(&self, key: &'static str, title: &str, value: &str) -> El {
        let c = self.data.colors;
        let open = self.options.open == Some(key);
        button(
            key,
            format!("{title}, {value}"),
            c,
            Action::Option(Input::Open((!open).then_some(key))),
        )
        .w(SELECT)
        .h(30.)
        .px(10.)
        .border(1., if open { c.signal } else { c.line })
        .fill(c.background.alpha(0.4))
        .child(
            text(value.to_owned())
                .font(LABEL)
                .color(c.text)
                .grow(1.)
                .shrink()
                .min_w(0.)
                .truncate(),
        )
        .child(Icon::Down.draw(14., c.muted))
    }

    /// The menu of whichever select is open, over its trigger.
    pub fn settings_menu(&self) -> Option<El> {
        let key = self.options.open?;
        if self.panel != Some(crate::Panel::Settings) {
            return None;
        }
        let c = self.data.colors;
        let choices = self.setting_choices(key);
        let height = f32::from(u16::try_from(choices.len()).unwrap_or(u16::MAX))
            .mul_add(32., 8.)
            .min(296.);
        let mut list = scroll(format!("{key}-menu")).gap(2.);
        for choice in choices.into_iter().take(2048) {
            let mut item = button(choice.id, choice.label.clone(), c, choice.action)
                .h(30.)
                .role("option")
                .child(
                    text(choice.label)
                        .font(LABEL)
                        .color(c.text)
                        .grow(1.)
                        .shrink()
                        .min_w(0.)
                        .truncate(),
                );
            if choice.on {
                item = item.child(Icon::Check.draw(14., c.muted));
            }
            list = list.child(item);
        }
        Some(
            self.attach(
                c.popover(col().key("setting-menu").w(220.).h(height).padding(4.))
                    .modal_tx(true, |s: &mut Self, _| s.options.open = None)
                    .child(list),
                key,
                (Side::Bottom, Align::End, 4.),
            ),
        )
    }

    /// T3 Code's range row: the value in a badge, then a rail with a knob.
    pub fn slider(
        &self,
        (key, title): (&str, &str),
        value: (u16, &str),
        range: Range,
        set: Set,
    ) -> El {
        let c = self.data.colors;
        let (now, unit) = value;
        let span = f32::from(range.high.saturating_sub(range.low)).max(1.);
        let part = f32::from(now.saturating_sub(range.low)) / span;
        let rail = el()
            .key(key.to_owned())
            .role("slider")
            .label(title.to_owned())
            .focusable(true)
            .hit()
            .cursor(Cursor::Pointer)
            .w(SLIDER)
            .h(24.)
            .range_value(f64::from(now), f64::from(range.low), f64::from(range.high))
            .range_step(f64::from(range.step))
            .a11y_value(format!("{now}{unit}"))
            .on_key_preview(move |s: &mut Self, e, tx| {
                let up = match e.key {
                    Key::Left | Key::Down => false,
                    Key::Right | Key::Up => true,
                    _ => return false,
                };
                s.step_setting(up, (now, range), set, tx);
                true
            })
            .on_step(move |s: &mut Self, by, tx| s.step_setting(by > 0, (now, range), set, tx))
            .on_drag(move |s: &mut Self, d: &mut Drag, tx: &mut Tx| {
                let mut next = s.options.shown().clone();
                set(&mut next, under(d, range));
                let next = Box::new(next);
                s.option_input(
                    match (d.phase, d.cancelled()) {
                        (Phase::Up, true) => Input::Rest,
                        (Phase::Up, false) => Input::Set(next),
                        _ => Input::Try(next),
                    },
                    tx,
                );
            })
            .children(knob(part, c));
        row()
            .center_y()
            .gap(12.)
            .child(badge(format!("{now}{unit}"), c))
            .child(rail)
    }

    fn step_setting(&mut self, up: bool, (now, range): (u16, Range), set: Set, tx: &mut Tx) {
        let next = if up {
            now.saturating_add(range.step)
        } else {
            now.saturating_sub(range.step)
        };
        let mut prefs = self.options.now.clone();
        set(&mut prefs, range.fit(next));
        self.option_input(Input::Set(Box::new(prefs)), tx);
    }
}
