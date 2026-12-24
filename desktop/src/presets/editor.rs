//! Where the slider's stops are changed: the stops in order, and under them a
//! search over every model of every account to add more.
use super::{
    Input, MAX_PRESETS, Menu, Preset,
    view::{card, f32_from, label, rule, soft},
};
use crate::{
    Action, Studio,
    controls::{CAPTION, Icon, LABEL, button, scroll},
    picker::Choice,
};
use rune::{
    Align, Color, Cursor, Drag, El, Key, Phase, Side, Spring, TextStyle, Tx, col, el, row, text,
    text_input,
};

const WIDTH: f32 = 440.;
const ROW: f32 = 36.;
const LINE: f32 = 34.;

/// The list a model is picked from: one adds a stop, one changes a stop.
#[derive(Clone, Copy, PartialEq, Eq)]
enum List {
    Add,
    Swap(usize),
}

impl Studio {
    pub(super) fn preset_editor(&self, width: f32) -> El {
        let c = self.data.colors;
        let count = self.presets().len();
        let done = Action::Preset(Input::Edit(false));
        card("preset-editor", (width - 22.).min(WIDTH), c)
            .child(
                row()
                    .h(46.)
                    .center_y()
                    .gap(9.)
                    .pl(16.)
                    .pr(8.)
                    .child(
                        text("Edit presets")
                            .font(TextStyle::new(15., 600.))
                            .color(c.text),
                    )
                    .child(
                        text(format!("{count} of {MAX_PRESETS}"))
                            .font(CAPTION)
                            .color(c.muted),
                    )
                    .child(el().grow(1.))
                    .child(
                        button("presets-done", "Done", c, done)
                            .h(28.)
                            .child(text("Done").font(TextStyle::new(14., 500.)).color(soft(c))),
                    ),
            )
            .child(rule(c))
            .child(self.preset_rows())
            .child(rule(c))
            .child(self.model_filter(List::Add))
            .child(
                col()
                    .h(if count > 5 { 142. } else { 210. })
                    .child(self.model_list(List::Add)),
            )
            .child(rule(c))
            .child(self.preset_tools())
    }

    /// The stops at their places. A row that is dragged stays under the
    /// pointer and the others make room for it.
    fn preset_rows(&self) -> El {
        let order = self.presets_in_order();
        let count = order.len();
        let mut rows = el()
            .w_full()
            .h(ROW * f32_from(count.min(MAX_PRESETS)) + 12.);
        let mut carried = None;
        let mut seen: Vec<&str> = vec![];
        for (place, (i, p)) in order.iter().take(MAX_PRESETS).enumerate() {
            // The same model may be there at several levels.
            let again = seen.iter().filter(|m| **m == p.model).count();
            seen.push(&p.model);
            let mut line = self
                .preset_row(*i, p, count)
                .key(format!("preset-{}-{}-{again}", p.provider, p.model));
            let lift = self.presets.carry.filter(|(from, ..)| from == i);
            let top = lift.map_or_else(
                || ROW * f32_from(place),
                |(from, _, by)| {
                    ROW.mul_add(f32_from(from), by)
                        .clamp(0., ROW * f32_from(count.saturating_sub(1)))
                },
            );
            line = line.pin(Some(7.), Some(6. + top), Some(7.), None);
            if lift.is_some() {
                carried = Some(line.frame_motion(Spring::NONE));
            } else {
                rows = rows.child(line);
            }
        }
        rows.children(carried)
    }

    fn preset_cell(&self, i: usize, menu: Menu) -> El {
        let c = self.data.colors;
        let (key, name) = match menu {
            Menu::Model => (format!("preset-{i}-model"), "Model"),
            Menu::Effort => (format!("preset-{i}-effort"), "Effort"),
        };
        let open = self.presets.menu == Some((i, menu));
        button(key, name, c, Action::Preset(Input::Menu(i, menu)))
            .h(ROW - 4.)
            .px(8.)
            .gap(8.)
            .fill(c.text.alpha(if open { 0.07 } else { 0. }))
    }

    fn preset_row(&self, i: usize, p: &Preset, count: usize) -> El {
        let c = self.data.colors;
        let carried = self.presets.carry.is_some_and(|(from, ..)| from == i);
        let level = self.parts(p).1.map_or_else(
            || "Default".to_owned(),
            |v| self.option_name(&p.provider, v),
        );
        let fixed = self.parts(p).1.is_none() && self.preset_levels(p).is_empty();
        let remove = Action::Preset(Input::Remove(i));
        let fill = if carried {
            c.surface.mix(c.text, 0.08)
        } else {
            Color::TRANSPARENT
        };
        row()
            .h(ROW)
            .center_y()
            .radius(c.soft(8.))
            .fill(fill)
            .child(self.preset_grip(i, count))
            .child(
                self.preset_cell(i, Menu::Model)
                    .grow(1.)
                    .min_w(0.)
                    .shrink()
                    .child(self.provider_mark(&p.provider, 16.))
                    .child(label(c, self.stop_name(&p.provider, self.parts(p).0)))
                    .child(el().grow(1.))
                    .child(Icon::Down.draw(14., c.muted)),
            )
            .child(
                self.preset_cell(i, Menu::Effort)
                    .w(116.)
                    .disabled(fixed)
                    .child(label(c, level))
                    .child(el().grow(1.))
                    .children((!fixed).then(|| Icon::Down.draw(14., c.muted))),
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
            .w(24.)
            .h(ROW)
            .center()
            .hit()
            .cursor(Cursor::Pointer)
            .child(Icon::Grip.draw(15., c.muted))
            .on_drag(move |s: &mut Self, d: &mut Drag, tx: &mut Tx| {
                let place = f32_from(i) + d.dy / ROW;
                let to = (0..count.min(MAX_PRESETS))
                    .rev()
                    .find(|n| f32_from(*n) <= place.round())
                    .unwrap_or_default();
                let input = match (d.phase, d.cancelled()) {
                    (Phase::Up, false) => Input::Move(i, to),
                    (Phase::Up, true) => Input::Move(i, i),
                    _ => Input::Carry(i, to, d.dy),
                };
                s.act(Action::Preset(input), tx);
            })
    }

    fn preset_tools(&self) -> El {
        let c = self.data.colors;
        let own = self.own_presets();
        let tool = |key, name: &'static str, icon: Icon, input, on: bool| {
            button(key, name, c, Action::Preset(input))
                .h(30.)
                .gap(7.)
                .disabled(!on)
                .opacity(if on { 1. } else { 0.45 })
                .child(icon.draw(15., c.muted))
                .child(text(name).font(LABEL).color(c.muted))
        };
        row()
            .h(46.)
            .center_y()
            .px(8.)
            .gap(2.)
            .child(tool(
                "presets-undo",
                "Undo",
                Icon::UndoEdit,
                Input::Undo,
                self.presets.can_undo(),
            ))
            .child(el().grow(1.))
            .child(
                tool(
                    "presets-reset",
                    "Use suggestions",
                    Icon::Refresh,
                    Input::Reset,
                    own,
                )
                .help("Go back to presets picked from your accounts and their limits"),
            )
    }

    /// The models that match, current ones first. Older ones only come up
    /// when they are searched for.
    fn preset_results(&self, list: List) -> Vec<Choice> {
        let query = match list {
            List::Add => &self.presets.find,
            List::Swap(_) => &self.presets.swap,
        }
        .text
        .trim()
        .to_lowercase();
        let mut models = self.preset_models();
        models.retain(|m| {
            if query.is_empty() {
                !self.folded(m)
            } else {
                m.matches(&query)
            }
        });
        if !query.is_empty() {
            models.sort_by_key(|m| self.folded(m));
        }
        models
    }

    fn model_filter(&self, list: List) -> El {
        let c = self.data.colors;
        let (key, hint, value) = match list {
            List::Add => ("preset-filter", "Search models to add", &self.presets.find),
            List::Swap(_) => ("preset-swap", "Search models", &self.presets.swap),
        };
        let field = text_input(value, LABEL)
            .key(key)
            .single_line()
            .label(hint)
            .placeholder(hint, c.muted)
            .color(c.text)
            .min_w(0.)
            .grow(1.)
            .shrink()
            .on_edit(move |s: &mut Self| {
                if list == List::Add {
                    s.presets.at = 0;
                    &mut s.presets.find
                } else {
                    s.presets.swap_at = 0;
                    &mut s.presets.swap
                }
            })
            .on_input_key(move |s: &mut Self, e, tx| s.model_key(list, &e.key, tx));
        row()
            .h(44.)
            .px(16.)
            .gap(9.)
            .center_y()
            .child(Icon::Search.draw(16., c.muted))
            .child(field)
    }

    fn model_key(&mut self, list: List, key: &Key, tx: &mut Tx) -> bool {
        let models = self.preset_results(list);
        let end = models.len().saturating_sub(1);
        let at = match list {
            List::Add => self.presets.at,
            List::Swap(_) => self.presets.swap_at,
        }
        .min(end);
        let next = match key {
            Key::Enter => {
                if let Some(m) = models.get(at) {
                    let input = pick(list, m);
                    self.act(Action::Preset(input), tx);
                }
                return true;
            }
            Key::Down if at == end => 0,
            Key::Down => at.saturating_add(1),
            Key::Up => at.checked_sub(1).unwrap_or(end),
            _ => return false,
        };
        match list {
            List::Add => self.presets.at = next,
            List::Swap(_) => self.presets.swap_at = next,
        }
        if let Some(m) = models.get(next) {
            tx.scroll_into_view(line_key(list, m));
        }
        true
    }

    fn model_list(&self, list: List) -> El {
        let c = self.data.colors;
        let models = self.preset_results(list);
        let (at, query) = match list {
            List::Add => (self.presets.at, &self.presets.find),
            List::Swap(_) => (self.presets.swap_at, &self.presets.swap),
        };
        let searching = !query.text.trim().is_empty();
        let at = at.min(models.len().saturating_sub(1));
        let key = match list {
            List::Add => "preset-models",
            List::Swap(_) => "preset-options",
        };
        let mut rows = scroll(key).gap(1.).px(8.).pb(8.);
        let mut group = "";
        for (i, m) in models.iter().enumerate() {
            if !searching && m.provider != group {
                group = &m.provider;
                rows = rows.child(
                    row()
                        .h(28.)
                        .px(9.)
                        .pt(6.)
                        .center_y()
                        .child(text(group.to_owned()).font(CAPTION).color(c.muted)),
                );
            }
            rows = rows.child(self.model_line(list, m, (i == at, searching)));
        }
        if models.is_empty() {
            let why = if searching {
                "No model matches."
            } else {
                "No models yet. Add an account in Usage."
            };
            rows = rows.child(
                row()
                    .h(84.)
                    .center()
                    .child(text(why).font(LABEL).color(c.muted)),
            );
        }
        rows
    }

    fn model_line(&self, list: List, m: &Choice, (on, named): (bool, bool)) -> El {
        let stops = self.presets();
        let c = self.data.colors;
        let name = self.stop_name(&m.provider, &m.id);
        let here = |p: &&Preset| p.provider == m.provider && m.covers(&p.model);
        let (chosen, mark) = match list {
            List::Add => (stops.iter().filter(here).count(), Icon::Add),
            List::Swap(i) => (
                usize::from(stops.get(i).as_ref().is_some_and(here)),
                Icon::Check,
            ),
        };
        let mut line = button(
            line_key(list, m),
            name.clone(),
            c,
            Action::Preset(pick(list, m)),
        )
        .role("option")
        .h(LINE)
        .gap(9.)
        .radius(c.soft(7.))
        .fill(c.text.alpha(if on { 0.07 } else { 0. }))
        .child(self.provider_mark(&m.provider, 16.))
        .child(label(c, name));
        if named {
            line = line.child(
                text(m.provider.clone())
                    .font(CAPTION)
                    .color(c.muted)
                    .truncate(),
            );
        }
        line = line.child(el().grow(1.));
        if list == List::Add && chosen > 0 {
            let words = if chosen == 1 {
                "On the slider".to_owned()
            } else {
                format!("{chosen} on the slider")
            };
            line = line.child(text(words).font(CAPTION).color(c.muted));
        }
        if list == List::Add || chosen > 0 {
            line = line.child(mark.draw(15., if chosen > 0 { soft(c) } else { c.muted }));
        }
        line
    }

    fn level_options(&self, i: usize, p: &Preset, mut items: El) -> El {
        let c = self.data.colors;
        let levels = self.preset_levels(p);
        // A name that holds its effort is no model without one.
        let none = (!self.joins_effort(&p.provider)).then_some(None);
        for level in none
            .into_iter()
            .chain(levels.into_iter().take(64).map(Some))
        {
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
            let mut option = button(
                key,
                name.clone(),
                c,
                Action::Preset(Input::Effort(i, level)),
            )
            .h(30.)
            .gap(8.)
            .fill(c.text.alpha(if on { 0.08 } else { 0. }))
            .child(label(c, name).grow(1.));
            if let Some(value) = score {
                option = option.child(text(value).font(CAPTION).color(c.muted));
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
        let panel = col().key("preset-menu");
        let (anchor, panel) = match menu {
            Menu::Model => (
                format!("preset-{i}-model"),
                panel
                    .w(320.)
                    .h(300.)
                    .child(self.model_filter(List::Swap(i)))
                    .child(rule(c))
                    .child(self.model_list(List::Swap(i))),
            ),
            Menu::Effort => {
                let base = usize::from(!self.joins_effort(&p.provider));
                let count = self.preset_levels(p).len().min(12).saturating_add(base);
                (
                    format!("preset-{i}-effort"),
                    panel
                        .w(168.)
                        .h((f32_from(count) * 31. + 10.).min(264.))
                        .child(self.level_options(
                            i,
                            p,
                            scroll("preset-options").gap(1.).padding(5.),
                        )),
                )
            }
        };
        Some(
            self.attach(
                c.popover(panel)
                    .modal_tx(true, |s: &mut Self, _| s.presets.menu = None),
                anchor,
                (Side::Bottom, Align::Start, 4.),
            ),
        )
    }
}

fn pick(list: List, m: &Choice) -> Input {
    match list {
        List::Add => Input::Add(m.provider.clone(), m.id.clone()),
        List::Swap(i) => Input::Model(i, m.provider.clone(), m.id.clone()),
    }
}

fn line_key(list: List, m: &Choice) -> String {
    let kind = if list == List::Add { "add" } else { "model" };
    format!("preset-{kind}-{}-{}", m.provider, m.id)
}
