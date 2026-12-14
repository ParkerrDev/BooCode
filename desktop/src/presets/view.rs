use super::{Input, MAX_PRESETS, Menu, Preset};
use crate::{
    Action, Studio,
    controls::{Icon, LABEL, button, scroll},
    picker::effort_label,
    settings::switch,
    theme::Colors,
};
use rune::{Align, Color, Cursor, Drag, El, Phase, Side, TextStyle, Tx, col, el, row, text};

const WIDTH: f32 = 478.;
const EDITOR: f32 = 372.;
const ROW: f32 = 31.;
const NAME: TextStyle = TextStyle::new(17., 600.);
const STOP: TextStyle = TextStyle::new(15., 500.);
const LEVEL: TextStyle = TextStyle::new(14., 400.);
const LEVEL_ON: TextStyle = TextStyle::new(14., 600.);

/// The accent as text on a dark surface: lighter, so small type stays readable.
fn soft(c: Colors) -> Color {
    c.accent.mix(c.text, 0.42)
}

fn label(c: Colors, value: String) -> El {
    text(value)
        .font(LABEL)
        .color(c.text)
        .truncate()
        .min_w(0.)
        .shrink()
}

fn rule(c: Colors) -> El {
    row()
        .px(17.)
        .child(el().h(1.).grow(1.).fill(c.text.alpha(0.10)))
}

fn card(key: &'static str, width: f32, c: Colors) -> El {
    col()
        .key(key)
        .w(width)
        .fill(c.surface)
        .radius(16.)
        .border(1., c.line)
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

fn f32_from(n: usize) -> f32 {
    u16::try_from(n).map_or(f32::MAX, f32::from)
}

impl Studio {
    pub fn preset_panel(&self, width: f32) -> El {
        let panel = if self.presets.editing {
            self.preset_editor(width)
        } else {
            self.preset_slider(width)
        };
        panel
            .anchored_fit(
                format!("pane-{}/providers", self.active.number),
                Side::Top,
                Align::End,
                10.,
            )
            .modal_tx(true, |s: &mut Self, tx| s.dismiss(tx))
    }

    fn preset_slider(&self, width: f32) -> El {
        let c = self.data.colors;
        let list = self.presets();
        let at = self.preset_index(&list);
        let w = (width - 22.).min(WIDTH);
        let mut panel = card("model-presets", w, c)
            .child(self.preset_header(&list, at))
            .child(self.preset_track(&list, at, w - 26.))
            .child(el().h(13.))
            .child(rule(c))
            .child(self.preset_footer());
        if let Some(note) = &self.note {
            panel = panel.child(self.notice(note));
        }
        panel
    }

    fn stop_name(&self, provider: &str, id: &str) -> String {
        let name = self.model_name(provider, id);
        if self.uses_variants(provider)
            && let Some((connection, _)) = id.split_once('/')
        {
            return format!("{name} · {connection}");
        }
        name
    }

    fn option_name(&self, provider: &str, value: &str) -> String {
        if self.uses_variants(provider) {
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
        let mut head = row()
            .h(60.)
            .center_y()
            .gap(9.)
            .px(20.)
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
        if let Some(score) = at
            .and_then(|i| list.get(i))
            .and_then(|p| self.preset_score(p))
        {
            head = head.child(
                text(format!("AA {score}"))
                    .font(LABEL)
                    .color(c.muted)
                    .help(self.selector.scores.info().unwrap_or_default()),
            );
        }
        if !self.provider_fast_offered(&provider) {
            return head;
        }
        head.child(el().grow(1.)).child(self.preset_fast(&provider))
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
            .map(|v| self.option_name(&p.provider, v))
            .unwrap_or_default();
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
        let mut names = row();
        for (i, p) in list.iter().take(MAX_PRESETS).enumerate() {
            names = names.child(self.preset_name(p, at == Some(i)).w(slot));
        }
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
            .child(names)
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

    fn preset_name(&self, p: &Preset, on: bool) -> El {
        let c = self.data.colors;
        let level = self.parts(p).1.map_or_else(
            || "Default".to_owned(),
            |v| self.option_name(&p.provider, v),
        );
        let (name, tone, font) = if on {
            (soft(c), soft(c), LEVEL_ON)
        } else {
            (c.text, c.muted, LEVEL)
        };
        col()
            .center()
            .gap(1.)
            .opacity(if self.preset_open(p) { 1. } else { 0.38 })
            .child(text(self.preset_word(p)).font(STOP).color(name).truncate())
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

    fn preset_editor(&self, width: f32) -> El {
        let c = self.data.colors;
        let list = self.presets_in_order();
        let w = (width - 22.).min(EDITOR);
        let mut rows = col().px(7.).py(6.);
        for (i, p) in &list {
            rows = rows.child(self.preset_row(*i, p, list.len()));
        }
        let mut panel = card("preset-editor", w, c)
            .child(
                row()
                    .h(44.)
                    .center_y()
                    .px(13.)
                    .child(
                        text("Edit presets")
                            .font(TextStyle::new(15., 600.))
                            .color(c.text),
                    )
                    .child(el().grow(1.))
                    .child(
                        button(
                            "presets-done",
                            "Done",
                            c,
                            Action::Preset(Input::Edit(false)),
                        )
                        .h(28.)
                        .child(text("Done").font(TextStyle::new(14., 500.)).color(soft(c))),
                    ),
            )
            .child(rule(c))
            .child(rows)
            .child(rule(c))
            .child(self.preset_tools(list.len()));
        if let Some(note) = &self.note {
            panel = panel.child(self.notice(note));
        }
        panel
    }

    fn preset_cell(&self, i: usize, menu: Menu) -> El {
        let c = self.data.colors;
        let (key, name) = match menu {
            Menu::Model => (format!("preset-{i}-model"), "Model"),
            Menu::Effort => (format!("preset-{i}-effort"), "Effort"),
        };
        let open = self.presets.menu == Some((i, menu));
        button(key, name, c, Action::Preset(Input::Menu(i, menu)))
            .h(ROW)
            .px(7.)
            .gap(7.)
            .fill(c.text.alpha(if open { 0.07 } else { 0. }))
    }

    fn preset_row(&self, i: usize, p: &Preset, count: usize) -> El {
        let c = self.data.colors;
        let carried = self.presets.carry.is_some_and(|(from, _)| from == i);
        let level = self.parts(p).1.map_or_else(
            || "Default".to_owned(),
            |v| self.option_name(&p.provider, v),
        );
        let remove = Action::Preset(Input::Remove(i));
        row()
            .key(format!("preset-{i}"))
            .h(ROW)
            .center_y()
            .radius(7.)
            .fill(c.text.alpha(if carried { 0.06 } else { 0. }))
            .child(self.preset_grip(i, count))
            .child(
                self.preset_cell(i, Menu::Model)
                    .grow(1.)
                    .min_w(0.)
                    .shrink()
                    .child(self.provider_mark(&p.provider, 15.))
                    .child(label(c, self.stop_name(&p.provider, self.parts(p).0)))
                    .child(el().grow(1.))
                    .child(Icon::Down.draw(14., c.muted)),
            )
            .child(
                self.preset_cell(i, Menu::Effort)
                    .w(104.)
                    .child(label(c, level))
                    .child(el().grow(1.))
                    .child(Icon::Down.draw(14., c.muted)),
            )
            .child(
                button(format!("preset-{i}-remove"), "Remove preset", c, remove)
                    .w(28.)
                    .h(28.)
                    .px(0.)
                    .center()
                    .help("Remove preset")
                    .disabled(count < 2)
                    .child(Icon::Trash.draw(15., c.muted)),
            )
    }

    fn preset_grip(&self, i: usize, count: usize) -> El {
        let c = self.data.colors;
        row()
            .key(format!("preset-{i}-grip"))
            .label("Move preset")
            .w(22.)
            .h(ROW)
            .center()
            .hit()
            .cursor(Cursor::Pointer)
            .child(Icon::Grip.draw(15., c.muted))
            .on_drag(move |s: &mut Self, d: &mut Drag, tx: &mut Tx| {
                let steps = (d.dy / ROW).round();
                let last = count.saturating_sub(1);
                let down = (0..=last)
                    .rev()
                    .find(|n| steps >= f32::from(u8::try_from(*n).unwrap_or(u8::MAX)))
                    .unwrap_or(0);
                let up = (0..=last)
                    .rev()
                    .find(|n| -steps >= f32::from(u8::try_from(*n).unwrap_or(u8::MAX)))
                    .unwrap_or(0);
                let to = i.saturating_add(down).saturating_sub(up).min(last);
                let input = match (d.phase, d.cancelled()) {
                    (Phase::Up, false) => Input::Move(i, to),
                    (Phase::Up, true) => Input::Move(i, i),
                    _ => Input::Carry(i, to),
                };
                s.act(Action::Preset(input), tx);
            })
    }

    fn preset_tools(&self, count: usize) -> El {
        let c = self.data.colors;
        let tool =
            |key: &'static str, label: &'static str, icon: Icon, tone: Color, input: Input| {
                button(key, label, c, Action::Preset(input))
                    .h(30.)
                    .gap(7.)
                    .child(icon.draw(15., tone))
                    .child(text(label).font(LABEL).color(tone))
            };
        row()
            .h(46.)
            .center_y()
            .px(8.)
            .gap(2.)
            .child(
                tool("presets-add", "Add preset", Icon::Add, soft(c), Input::Add)
                    .disabled(count >= MAX_PRESETS),
            )
            .child(el().grow(1.))
            .child(
                tool("presets-undo", "Undo", Icon::UndoEdit, c.muted, Input::Undo)
                    .disabled(!self.presets.can_undo())
                    .opacity(if self.presets.can_undo() { 1. } else { 0.45 }),
            )
            .child(
                tool(
                    "presets-reset",
                    "Reset",
                    Icon::Refresh,
                    c.muted,
                    Input::Reset,
                )
                .help("Back to the suggested presets"),
            )
    }

    fn model_options(&self, i: usize, p: &Preset, mut items: El) -> El {
        let c = self.data.colors;
        for m in self.preset_models() {
            let on = m.provider == p.provider && m.covers(&p.model);
            let name = self.stop_name(&m.provider, &m.id);
            let key = format!("preset-model-{}-{}", m.provider, m.id);
            let input = Input::Model(i, m.provider.clone(), m.id.clone());
            items = items.child(
                self.preset_option(key, name.clone(), on, input)
                    .child(self.provider_mark(&m.provider, 15.))
                    .child(label(c, name)),
            );
        }
        items
    }

    fn level_options(&self, i: usize, p: &Preset, mut items: El) -> El {
        let c = self.data.colors;
        let levels = self.preset_levels(p);
        for level in std::iter::once(None).chain(levels.into_iter().take(64).map(Some)) {
            let name = level.as_deref().map_or_else(
                || {
                    if self.uses_variants(&p.provider) {
                        "Provider default".to_owned()
                    } else {
                        "Default".to_owned()
                    }
                },
                |v| self.option_name(&p.provider, v),
            );
            let key = level.as_ref().map_or_else(
                || "preset-level-default".to_owned(),
                |name| format!("preset-level-value-{name}"),
            );
            let on = level.as_deref() == self.parts(p).1;
            let score = level
                .as_deref()
                .filter(|_| !self.uses_variants(&p.provider))
                .and_then(|v| self.selector.scores.label(&p.model, v));
            let mut option = self
                .preset_option(key, name.clone(), on, Input::Effort(i, level))
                .child(label(c, name).grow(1.));
            if let Some(value) = score {
                option = option.child(text(value).font(crate::controls::CAPTION).color(soft(c)));
            }
            items = items.child(option);
        }
        items
    }

    /// The list under an open model or effort cell.
    pub fn preset_menu(&self) -> Option<El> {
        let (i, menu) = self.presets.menu?;
        let c = self.data.colors;
        let list = self.presets();
        let p = list.get(i)?;
        let items = scroll("preset-options").gap(1.).padding(5.);
        let (anchor, width, count, items) = match menu {
            Menu::Model => (
                format!("preset-{i}-model"),
                250.,
                self.preset_models().len(),
                self.model_options(i, p, items),
            ),
            Menu::Effort => (
                format!("preset-{i}-effort"),
                158.,
                self.preset_levels(p).len().min(12).saturating_add(1),
                self.level_options(i, p, items),
            ),
        };
        let height = (f32_from(count) * 31. + 10.).min(264.);
        Some(
            col()
                .key("preset-menu")
                .w(width)
                .h(height)
                .fill(c.surface.mix(c.text, 0.012))
                .radius(10.)
                .border(1., c.text.alpha(0.16))
                .anchored_fit(anchor, Side::Bottom, Align::Start, 4.)
                .modal_tx(true, |s: &mut Self, _| s.presets.menu = None)
                .child(items),
        )
    }

    fn preset_option(&self, key: String, label: String, on: bool, input: Input) -> El {
        let c = self.data.colors;
        button(key, label, c, Action::Preset(input))
            .h(30.)
            .gap(8.)
            .fill(if on {
                c.text.alpha(0.08)
            } else {
                Color::TRANSPARENT
            })
    }
}
