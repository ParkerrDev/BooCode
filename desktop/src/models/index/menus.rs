//! What opens over the chart: its display settings, the choice of models and
//! one bar's card.
use super::{Menu, SMALL, State, Step, TINY, Weights, act, purple, tool};
use crate::{
    Studio,
    controls::{Icon, button, scroll},
    models::site::creator,
    theme::Colors,
};
use num_traits::ToPrimitive;
use omarchycode::{Comparison, Variant, source_number};
use rune::{Align, Color, El, Side, TextStyle, Tx, col, el, row, text, text_input};

/// Rows the picker draws. Typing narrows the rest.
const ROWS: usize = 80;
/// The tallest the list gets before it scrolls.
const LIST: f32 = 250.;
const NAME: TextStyle = TextStyle::new(13., 550.).family(crate::models::site::SANS);

impl State {
    /// The models the picker lists: those that hold every word typed.
    pub(super) fn listed<'a>(&self, list: &'a Comparison) -> Vec<&'a Variant> {
        let query = self.find.text.to_lowercase();
        let words: Vec<&str> = query.split_whitespace().take(8).collect();
        let mut rows: Vec<&Variant> = list
            .variants
            .iter()
            .take(2000)
            .filter(|v| v.all.intelligence.is_some())
            .filter(|v| match self.weights {
                Weights::Any => true,
                Weights::Open => v.open,
                Weights::Closed => !v.open,
            })
            .filter(|v| {
                let name = format!("{} {}", v.name, v.maker).to_lowercase();
                words.iter().all(|w| name.contains(w))
            })
            .collect();
        let score = |v: &Variant| v.all.intelligence.unwrap_or_default();
        rows.sort_by(|a, b| score(b).total_cmp(&score(a)));
        rows
    }
}

/// A word that acts, as the picker's own buttons do.
fn word(key: &'static str, label: &'static str, c: Colors, step: Step) -> El {
    button(key, label, c, act(step))
        .h(24.)
        .px(7.)
        .radius(5.)
        .child(text(label).font(SMALL).color(c.text))
}

fn toggle(on: bool, c: Colors) -> El {
    let knob = el().w(12.).h(12.).radius(6.).fill(Color::WHITE);
    let track = row().w(28.).h(16.).radius(8.).px(2.).center_y();
    if on {
        track.fill(purple()).justify_end().child(knob)
    } else {
        track.fill(c.muted.alpha(0.45)).child(knob)
    }
}

impl Studio {
    /// What is open over the chart, if anything.
    pub(crate) fn index_over(&self) -> Option<El> {
        if !self.index_shown() {
            return None;
        }
        let state = &self.selector.index;
        match (state.menu, &state.open) {
            (Some(Menu::Display), _) => Some(self.index_display()),
            (Some(Menu::Models), _) => self.index_picker(),
            (None, Some(id)) => self.index_card(id),
            (None, None) => None,
        }
    }

    fn index_pop(&self, body: El, anchor: String, side: (Side, Align, f32)) -> El {
        let body = body.modal_tx(true, |s: &mut Self, _: &mut Tx| s.selector.index.close());
        self.attach(body, anchor, side)
    }

    fn index_display(&self) -> El {
        let c = self.site();
        let state = &self.selector.index;
        let share = ((state.size - 8.) / 6.).clamp(0., 1.);
        let slider = row()
            .key("index-size")
            .role("slider")
            .label("Label size")
            .focusable(true)
            .hit()
            .h(18.)
            .w(196.)
            .center_y()
            .cursor(rune::Cursor::Pointer)
            .on_drag(|s: &mut Self, d: &mut rune::Drag, tx: &mut Tx| {
                let part = (d.x / d.w.max(1.)).clamp(0., 1.);
                s.act(act(Step::Size((8. + part * 6.).round())), tx);
            })
            .child(el().w(share * 184.).h(3.).radius(2.).fill(purple()))
            .child(el().w(12.).h(12.).radius(6.).fill(purple()))
            .child(el().grow(1.).h(3.).radius(2.).fill(c.line));
        let size = row()
            .center_y()
            .child(text("Label size").font(SMALL).color(c.text).grow(1.))
            .child(
                text(format!("{:.0}px", state.size))
                    .font(TINY)
                    .color(c.muted),
            );
        let ticks = button("index-ticks", "Bar ticks", c, act(Step::Ticks))
            .w_full()
            .h(26.)
            .px(0.)
            .child(text("Bar ticks").font(SMALL).color(c.text).grow(1.))
            .child(toggle(state.ticks, c));
        let body = c
            .popover(col().key("index-menu").w(220.).padding(12.).gap(6.))
            .child(size)
            .child(slider)
            .child(ticks);
        self.index_pop(body, "index-display".into(), (Side::Bottom, Align::End, 4.))
    }

    fn index_picker(&self) -> Option<El> {
        let list = self.selector.scores.list()?;
        let state = &self.selector.index;
        let c = self.site();
        let rows = state.listed(list);
        let shown = state.shown(list);
        let mut body = scroll("index-list").gap(1.);
        for v in rows.iter().take(ROWS) {
            let on = shown.iter().any(|s| s.id == v.id);
            body = body.child(Self::index_row(v, on, c));
        }
        let lines = rows.len().min(ROWS.saturating_add(1));
        let tall = lines.to_f32().unwrap_or(1.).max(1.) * 28.;
        if rows.is_empty() {
            body = body.child(
                text("No models match.")
                    .font(SMALL)
                    .color(c.muted)
                    .padding(8.),
            );
        } else if rows.len() > ROWS {
            let more = rows.len().saturating_sub(ROWS);
            body = body.child(
                text(format!("{more} more. Type to narrow the list."))
                    .font(TINY)
                    .color(c.muted)
                    .padding(8.),
            );
        }
        let mut panel = c
            .popover(col().key("index-menu").w(290.).padding(8.).gap(6.))
            .child(self.index_find());
        if state.filtering {
            panel = panel.child(self.index_weights());
        }
        let panel = panel
            .child(col().h(LIST.min(tall)).child(body))
            .child(self.index_choices());
        let side = (Side::Bottom, Align::End, 4.);
        Some(self.index_pop(panel, "index-models".into(), side))
    }

    fn index_find(&self) -> El {
        let c = self.site();
        let find = &self.selector.index.find;
        row()
            .gap(6.)
            .child(
                row()
                    .grow(1.)
                    .min_w(0.)
                    .h(28.)
                    .px(8.)
                    .gap(6.)
                    .center_y()
                    .radius(6.)
                    .border(1., if find.focused { c.muted } else { c.line })
                    .child(Icon::Search.draw(12., c.muted))
                    .child(
                        text_input(find, SMALL)
                            .key("index-find")
                            .single_line()
                            .label("Search models")
                            .placeholder("Search", c.muted)
                            .color(c.text)
                            .grow(1.)
                            .on_edit(|s: &mut Self| &mut s.selector.index.find),
                    ),
            )
            .child(tool("index-filter", "Filter", Icon::Funnel, c, Step::Filter).h(28.))
    }

    fn index_weights(&self) -> El {
        let c = self.site();
        let current = self.selector.index.weights;
        let mut line = row().gap(4.);
        for (weights, label) in [
            (Weights::Any, "All"),
            (Weights::Open, "Open weights"),
            (Weights::Closed, "Proprietary"),
        ] {
            let chip = button(
                format!("index-weights-{weights:?}"),
                label,
                c,
                act(Step::Weights(weights)),
            )
            .h(24.)
            .px(8.)
            .radius(12.)
            .border(1., c.line);
            let on = weights == current;
            let chip = if on { chip.fill(c.text) } else { chip };
            let ink = if on { c.background } else { c.text };
            line = line.child(chip.child(text(label).font(TINY).color(ink)));
        }
        line
    }

    fn index_row(v: &Variant, on: bool, c: Colors) -> El {
        let effort = v.effort();
        let mut item = button(
            format!("index-pick-{}", v.id),
            v.name.clone(),
            c,
            act(Step::Toggle(v.id.clone())),
        )
        .w_full()
        .h(27.)
        .px(7.)
        .gap(7.)
        .radius(5.)
        .child(creator(&v.maker).mark(&v.maker, 13., c))
        .child(
            text(v.model().to_owned())
                .font(SMALL)
                .color(c.text)
                .truncate(),
        );
        if !effort.is_empty() {
            item = item.child(text(effort.to_owned()).font(TINY).color(c.muted));
        }
        item = item.child(el().grow(1.));
        if on {
            item = item.child(el().w(7.).h(7.).radius(3.5).fill(purple()));
        }
        item
    }

    fn index_choices(&self) -> El {
        let c = self.site();
        let mut line = row()
            .center_y()
            .child(word("index-clear", "Clear", c, Step::Clear))
            .child(word("index-all", "Select all", c, Step::All))
            .child(word("index-reset", "Reset", c, Step::Reset).help("Back to the default models"))
            .child(el().grow(1.))
            .child(word("index-save", "Save", c, Step::Save).help("Keep this choice of models"));
        if !self.prefs.chart.is_empty() {
            line =
                line.child(word("index-load", "Load", c, Step::Load).help("Show the saved choice"));
        }
        line
    }

    /// One model's numbers and what can be done with it.
    fn index_card(&self, id: &str) -> Option<El> {
        let list = self.selector.scores.list()?;
        let v = list.variants.iter().take(2000).find(|v| v.id == id)?;
        let c = self.site();
        let mut facts = row().gap(14.);
        for (label, value) in facts_of(v) {
            facts = facts.child(
                col()
                    .child(text(value).font(NAME).color(c.text))
                    .child(text(label).font(TINY).color(c.muted)),
            );
        }
        let runs = self.runs(v);
        let mut acts = row().gap(6.).pt(2.);
        if let Some((provider, ..)) = &runs {
            let words = "Use in this thread";
            acts = acts.child(
                button("index-use", words, c, act(Step::Use(v.id.clone())))
                    .h(26.)
                    .px(10.)
                    .radius(6.)
                    .fill(c.text)
                    .disabled(self.busy())
                    .help(format!("With {provider}"))
                    .child(text(words).font(SMALL).color(c.background)),
            );
        }
        acts = acts.child(
            button("index-site", "Open its page", c, act(Step::Site(v.url())))
                .h(26.)
                .px(10.)
                .radius(6.)
                .border(1., c.line)
                .child(text("Open its page").font(SMALL).color(c.text))
                .child(Icon::Out.draw(11., c.muted)),
        );
        let title = row()
            .center_y()
            .gap(7.)
            .child(creator(&v.maker).mark(&v.maker, 15., c))
            .child(text(v.name.clone()).font(NAME).color(c.text));
        let body = c
            .popover(col().key("index-card").padding(12.).gap(8.))
            .child(title)
            .child(facts)
            .child(acts);
        let side = (Side::Bottom, Align::Center, -20.);
        Some(self.index_pop(body, format!("bar-{id}"), side))
    }
}

/// The numbers a card shows, leaving out what was not measured.
fn facts_of(v: &Variant) -> Vec<(&'static str, String)> {
    let time = |s: f64| {
        if s < 60. {
            format!("{s:.0} s")
        } else {
            format!("{:.1} min", s / 60.)
        }
    };
    let context = |n: f64| match (n / 1000.).to_u32() {
        Some(k) if k >= 1000 => format!("{:.0}M", n / 1_000_000.),
        Some(k) => format!("{k}k"),
        None => source_number(n),
    };
    [
        ("Index", v.all.intelligence.map(|n| format!("{n:.1}"))),
        ("Per task", v.all.cost.map(|n| format!("${n:.2}"))),
        ("Time", v.all.time.map(time)),
        ("Speed", v.speed.map(|n| format!("{n:.0} t/s"))),
        ("Context", v.context.map(context)),
    ]
    .into_iter()
    .filter_map(|(label, value)| Some((label, value?)))
    .collect()
}
