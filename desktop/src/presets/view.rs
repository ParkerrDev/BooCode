use super::{Input, MAX_PRESETS, Preset};
use crate::{
    Action, Studio,
    controls::{CAPTION, Icon, LABEL, button, small, spinning},
    fallback::chain::{segment, strategy_tabs},
    picker::effort_label,
    settings::switch,
    theme::Colors,
};
use rune::{Align, Color, Cursor, Drag, El, Phase, Side, TextStyle, Tx, col, el, row, text};

const WIDTH: f32 = 478.;
/// Room for one stop's own words, such as "Medium".
const SLOT: f32 = 80.;
const NAME: TextStyle = TextStyle::new(17., 600.);
const STOP: TextStyle = TextStyle::new(12.5, 550.);
const LEVEL: TextStyle = TextStyle::new(12.5, 400.);
const LEVEL_ON: TextStyle = TextStyle::new(12.5, 600.);

/// The accent as text on a dark surface: lighter, so small type stays readable.
pub(super) fn soft(c: Colors) -> Color {
    crate::inline::acting(c)
}

pub(super) fn label(c: Colors, value: String) -> El {
    text(value)
        .font(LABEL)
        .color(c.text)
        .truncate()
        .min_w(0.)
        .shrink()
}

pub(super) fn rule(c: Colors) -> El {
    row()
        .px(17.)
        .child(el().h(1.).grow(1.).fill(c.text.alpha(0.10)))
}

pub(super) fn card(key: &'static str, width: f32, c: Colors) -> El {
    c.popover(col().key(key).w(width))
}

// Centers are half a cell from the edge, inside the same inset as the labels.
const INSET: f32 = 13.;

fn drag_stop(d: &Drag, count: usize) -> (usize, f32) {
    let slot = ((d.w - 2. * INSET) / f32_from(count.max(1)))
        .floor()
        .max(1.);
    let limit = f32_from(count.saturating_sub(1));
    let position = ((d.x - INSET) / slot - 0.5).clamp(0., limit);
    let nearest = (0..count.min(MAX_PRESETS))
        .rev()
        .find(|&i| f32_from(i) <= position.round())
        .unwrap_or_default();
    (nearest, position)
}

pub(crate) fn f32_from(n: usize) -> f32 {
    u16::try_from(n).map_or(f32::MAX, f32::from)
}

impl Studio {
    pub fn preset_panel(&self, width: f32) -> El {
        let panel = if self.presets.editing {
            self.preset_editor(width)
        } else {
            self.preset_slider(width)
        };
        self.attach(
            panel.modal_tx(true, |s: &mut Self, tx| s.dismiss(tx)),
            format!("pane-{}/providers", self.active.number),
            (Side::Top, Align::Center, 6.),
        )
    }

    fn preset_slider(&self, width: f32) -> El {
        let c = self.data.colors;
        let list = self.presets();
        let at = self.preset_index(&list);
        let needs = SLOT * f32_from(list.len().min(MAX_PRESETS)) + 26.;
        let w = (width - 22.).min(WIDTH.max(needs));
        card("model-presets", w, c)
            .child(self.preset_header(&list, at))
            .child(self.preset_track(&list, at, w - 26.))
            .child(el().h(11.))
            .child(self.preset_order())
            .child(el().h(12.))
            .child(rule(c))
            .child(self.preset_footer())
    }

    pub(super) fn stop_name(&self, provider: &str, id: &str) -> String {
        let name = self.model_name(provider, id);
        if self.uses_variants(provider)
            && let Some((connection, _)) = id.split_once('/')
        {
            return format!("{name} · {connection}");
        }
        name
    }

    pub(super) fn option_name(&self, provider: &str, value: &str) -> String {
        if self.uses_variants(provider) && !self.joins_effort(provider) {
            value.to_owned()
        } else {
            effort_label(value)
        }
    }

    fn preset_header(&self, list: &[Preset], at: Option<usize>) -> El {
        let c = self.data.colors;
        let (provider, model, level) = if let Some(p) = at.and_then(|i| list.get(i)) {
            (
                p.provider.clone(),
                self.stop_name(&p.provider, self.parts(p).0),
                self.parts(p).1.map(|v| self.option_name(&p.provider, v)),
            )
        } else {
            let (id, level) = self.effective_selection(&self.active);
            let (name, level) = id.map_or_else(
                || (format!("{} default", self.active.provider), level),
                |id| {
                    let (base, variant) = self.selection_parts(&self.active.provider, id, level);
                    (self.stop_name(&self.active.provider, base), variant)
                },
            );
            (
                self.active.provider.clone(),
                name,
                level.map(|v| self.option_name(&self.active.provider, v)),
            )
        };
        let facts = at
            .and_then(|i| list.get(i))
            .map_or_default(|p| self.stop_facts(p).join(" · "));
        let mut head = row()
            .center_y()
            .gap(9.)
            .child(self.provider_mark(&provider, 20.))
            .child(
                text(model)
                    .font(NAME)
                    .color(c.text)
                    .truncate()
                    .min_w(0.)
                    .shrink(),
            );
        if let Some(level) = level {
            head = head.child(text(level).font(TextStyle::new(17., 500.)).color(soft(c)));
        }
        let caption = text(facts)
            .key("preset-facts")
            .font(CAPTION)
            .color(c.muted)
            .truncate()
            .help(self.selector.scores.info().unwrap_or_default());
        let line = row().h(66.).px(20.).gap(10.).center_y().child(
            col()
                .grow(1.)
                .w(0.)
                .min_w(0.)
                .gap(2.)
                .child(head)
                .child(caption),
        );
        if self.provider_fast_offered(&provider) {
            line.child(self.preset_fast(&provider))
        } else {
            line
        }
    }

    /// What the automatic stops favor, or the user's own ones, and the
    /// button that works them out again.
    fn preset_order(&self) -> El {
        let c = self.data.colors;
        let own = self.own_presets();
        let current = (!own).then(|| self.strategy());
        let mode = |s| Action::Preset(Input::Mode(s));
        let mut bar = strategy_tabs("preset-mode", current, c, move |s| mode(Some(s)));
        if !self.prefs.presets.is_empty() {
            let key = "preset-mode-mine".to_owned();
            bar = bar.child(segment(key, "Custom", own, c, mode(None)).help("Your own stops"));
        }
        let words = "Recommend an order again from fresh scores, prices and limits";
        let refresh = small(
            "presets-refresh",
            words,
            Icon::Refresh,
            c,
            Action::Preset(Input::Refresh),
        );
        row()
            .px(17.)
            .gap(5.)
            .center_y()
            .child(bar)
            .child(if self.ordering() {
                row().w(28.).h(28.).center().child(spinning(15., c.muted))
            } else {
                refresh
            })
    }

    fn preset_fast(&self, provider: &str) -> El {
        let c = self.data.colors;
        let on = provider == self.active.provider && self.fast_on(&self.active);
        button(
            "presets-fast",
            if on { "Fast, on" } else { "Fast, off" },
            c,
            Action::Preset(Input::Fast),
        )
        .disabled(self.presets.drag.is_some())
        .help("Faster replies on this thread. Uses more of the plan.")
        .h(32.)
        .gap(7.)
        .child(Icon::Bolt.draw(16., if on { c.accent } else { c.muted }))
        .child(text("Fast").font(STOP).color(c.text))
        .child(el().w(2.))
        .child(switch(c, on))
    }

    fn preset_score(&self, p: &Preset) -> Option<String> {
        let scores = &self.selector.scores;
        if scores.warning().is_some() {
            return None;
        }
        scores.label(&p.model, p.effort.as_deref()?)
    }

    fn preset_description(&self, selected: Option<&Preset>) -> String {
        let Some(p) = selected else {
            return "No preset".into();
        };
        let level = self
            .parts(p)
            .1
            .map_or_default(|v| self.option_name(&p.provider, v));
        let name = self.stop_name(&p.provider, self.parts(p).0);
        let mut label = format!("{name} {level} · {}", p.provider);
        if let Some(score) = self.preset_score(p) {
            label.push_str(" · Artificial Analysis Intelligence Index ");
            label.push_str(&score);
        }
        if !self.preset_open(p) {
            label.push_str(" · unavailable");
        }
        label
    }

    fn preset_track(&self, list: &[Preset], at: Option<usize>, width: f32) -> El {
        let count = list.len();
        if count == 0 {
            return row().px(20.).child(label(
                self.data.colors,
                "No available presets. Open Advanced.".into(),
            ));
        }
        let slot = (width / f32_from(count)).floor();
        let value = at.map_or(0, |i| i.saturating_add(1));
        col()
            .key("preset-track")
            .label("Model preset")
            .role("slider")
            .focusable(true)
            .px(INSET)
            .hit()
            .cursor(Cursor::Pointer)
            .range_value(
                f64::from(f32_from(value)),
                f64::from(f32_from(value.min(1))),
                f64::from(f32_from(count)),
            )
            .range_step(1.)
            .a11y_value(self.preset_description(at.and_then(|i| list.get(i))))
            .on_key_preview(|s: &mut Self, e, tx| {
                if e.mods != rune::Mods::NONE {
                    return false;
                }
                let step = match e.key {
                    rune::Key::Left | rune::Key::Up => -1,
                    rune::Key::Right | rune::Key::Down => 1,
                    _ => return false,
                };
                s.act(Action::Preset(Input::Step(step)), tx);
                true
            })
            .on_step(|s: &mut Self, by, tx| {
                s.act(
                    Action::Preset(Input::Step(isize::try_from(by).unwrap_or_default())),
                    tx,
                );
            })
            .on_drag(move |s: &mut Self, d: &mut Drag, tx: &mut Tx| {
                let (i, position) = drag_stop(d, count);
                let input = match (d.phase, d.cancelled()) {
                    (Phase::Up, false) => Input::Select(i),
                    (Phase::Up, true) => Input::Rest,
                    _ => Input::Slide(i, position),
                };
                s.act(Action::Preset(input), tx);
            })
            .child(self.preset_rail(count, at, slot))
            .child(self.preset_names(list, at, slot))
            .child(self.preset_level_row(list, at, slot))
    }

    /// Each model's name, once over all of its stops in a row.
    fn preset_names(&self, list: &[Preset], at: Option<usize>, slot: f32) -> El {
        let c = self.data.colors;
        let words: Vec<String> = list
            .iter()
            .take(MAX_PRESETS)
            .map(|p| self.preset_word(p))
            .collect();
        let mut names = row();
        let mut from = 0_usize;
        for run in words.chunk_by(|a, b| a == b) {
            let to = from.saturating_add(run.len());
            let on = at.is_some_and(|i| (from..to).contains(&i));
            let open = list
                .get(from..to)
                .is_some_and(|stops| stops.iter().any(|p| self.preset_open(p)));
            let word = run.first().cloned().unwrap_or_default();
            let color = if on { soft(c) } else { c.text };
            names = names.child(
                row()
                    .center()
                    .w(slot * f32_from(run.len()))
                    .px(5.)
                    .opacity(if open { 1. } else { 0.38 })
                    .child(text(word).font(STOP).color(color).truncate()),
            );
            from = to;
        }
        names
    }

    fn preset_level_row(&self, list: &[Preset], at: Option<usize>, slot: f32) -> El {
        let stops = list.iter().take(MAX_PRESETS).enumerate();
        stops.fold(row().pt(1.), |line, (i, p)| {
            line.child(self.preset_level(p, at == Some(i)).w(slot))
        })
    }

    fn preset_rail(&self, count: usize, at: Option<usize>, slot: f32) -> El {
        let c = self.data.colors;
        let x = slot * 0.5;
        let length = slot * f32_from(count.saturating_sub(1));
        let mut rail = el().h(32.).w(slot * f32_from(count)).child(
            el().absolute(x, 14.)
                .h(4.)
                .w(length)
                .fill(c.line.mix(c.text, 0.04)),
        );
        let position = self
            .presets
            .drag
            .as_ref()
            .map(|d| d.position)
            .or_else(|| at.map(f32_from));
        if let Some(t) = position {
            rail = rail.child(el().absolute(x, 14.).h(4.).w(slot * t).fill(c.accent));
        }
        for i in 0..count.min(MAX_PRESETS) {
            let offset = f32_from(i);
            let passed = position.is_some_and(|t| t >= offset);
            let color = if passed {
                c.accent
            } else {
                c.muted.mix(c.surface, 0.3)
            };
            rail = rail.child(
                el().absolute(x + slot * offset - 6., 10.)
                    .w(12.)
                    .h(12.)
                    .radius(6.)
                    .fill(color)
                    .border(2., c.surface),
            );
        }
        if let Some(t) = position {
            rail = rail.child(
                el().key("preset-thumb")
                    .absolute(x + slot * t - 11., 5.)
                    .w(22.)
                    .h(22.)
                    .radius(11.)
                    .fill(Color::WHITE)
                    .border(3., c.accent),
            );
        }
        rail
    }

    fn preset_level(&self, p: &Preset, on: bool) -> El {
        let c = self.data.colors;
        let level = self.parts(p).1.map_or_else(
            || "Default".to_owned(),
            |v| self.option_name(&p.provider, v),
        );
        let (tone, font) = if on {
            (soft(c), LEVEL_ON)
        } else {
            (c.muted, LEVEL)
        };
        row()
            .center()
            .px(5.)
            .opacity(if self.preset_open(p) { 1. } else { 0.38 })
            .child(text(level).font(font).color(tone).truncate())
    }

    fn preset_footer(&self) -> El {
        let c = self.data.colors;
        row()
            .h(59.)
            .center_y()
            .px(12.)
            .child(
                button(
                    "presets-edit",
                    "Edit presets",
                    c,
                    Action::Preset(Input::Edit(true)),
                )
                .child(Icon::Sliders.draw(17., c.muted))
                .child(text("Edit presets").font(LABEL).color(c.text)),
            )
            .child(el().grow(1.))
            .child(self.auto_switch("presets-auto"))
            .child(el().grow(1.))
            .child(
                button(
                    "presets-advanced",
                    "Advanced",
                    c,
                    Action::Preset(Input::Advanced),
                )
                .help("Every model, with search and favorites")
                .child(text("Advanced").font(LABEL).color(c.text))
                .child(Icon::Chevron.draw(15., c.muted)),
            )
    }
}
