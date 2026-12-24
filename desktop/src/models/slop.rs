//! Slopalytics in the composer's popup: its six charts, in its own black and
//! sand look, with the site's switches and its choice of models.
mod chart;
mod menu;
mod palette;
mod rows;

use crate::{Studio, controls::button, theme::Colors};
use omarchycode::{Task, Variant};
use palette::Line;
use rune::{Color, El, TextEdit, TextStyle, col, row, text};
use std::collections::BTreeSet;

pub(super) use palette::colors;

const TITLE: TextStyle = TextStyle::new(14., 500.).lh(18.).family(super::site::SANS);
const WORD: TextStyle = TextStyle::new(12., 500.).lh(16.).family(super::site::SANS);
const FAINT: TextStyle = TextStyle::new(11., 400.).lh(14.).family(super::site::SANS);

/// The site's charts, in its order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Chart {
    #[default]
    Cost,
    Time,
    Tokens,
    TokensTotal,
    CostTask,
    CostTotal,
}

impl Chart {
    const ALL: [Self; 6] = [
        Self::Cost,
        Self::Time,
        Self::Tokens,
        Self::TokensTotal,
        Self::CostTask,
        Self::CostTotal,
    ];

    /// The tab's words, short where the popup is narrower than the site.
    fn tab(self) -> &'static str {
        match self {
            Self::Cost => "Cost",
            Self::Time => "Time",
            Self::Tokens => "Tokens per task",
            Self::TokensTotal => "Total tokens",
            Self::CostTask => "Cost per task",
            Self::CostTotal => "Total cost",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Cost => "Cost vs intelligence",
            Self::Time => "Time per task vs intelligence",
            other => other.tab(),
        }
    }

    fn scatter(self) -> bool {
        matches!(self, Self::Cost | Self::Time)
    }

    fn value(self, task: &Task) -> Option<f64> {
        match self {
            Self::Cost | Self::CostTask => task.cost,
            Self::Time => task.time,
            Self::Tokens => task.tokens,
            Self::TokensTotal => task.tokens_total,
            Self::CostTotal => task.cost_total,
        }
    }

    /// A value in the words the site uses for this chart.
    fn say(self, value: f64) -> String {
        let trim = |n: f64, unit: &str| {
            let words = format!("{n:.1}");
            format!("{}{unit}", words.strip_suffix(".0").unwrap_or(&words))
        };
        match self {
            Self::Cost | Self::CostTask if value < 1. => format!("${value:.3}"),
            Self::Cost | Self::CostTask => format!("${value:.2}"),
            Self::CostTotal => format!("${value:.0}"),
            Self::Time if value < 60. => trim(value, "s"),
            Self::Time if value < 3600. => trim(value / 60., "m"),
            Self::Time => trim(value / 3600., "h"),
            _ if value >= 1e9 => trim(value / 1e9, "B"),
            _ if value >= 1e6 => trim(value / 1e6, "M"),
            _ if value >= 1e3 => trim(value / 1e3, "k"),
            _ => trim(value, ""),
        }
    }
}

/// How the bottom of a chart is laid out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Scale {
    #[default]
    Log,
    Linear,
}

/// What a click in the popup asks for.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Chart(Chart),
    Code,
    Pareto,
    Scale(Scale),
    Menu,
    /// Show or hide a model, by its line.
    Toggle(String),
    /// Show or leave out a reasoning level.
    Level(String),
    Reset,
    /// Point at a measurement.
    Point(String),
}

pub(crate) struct State {
    chart: Chart,
    /// Scores and costs of the coding part alone.
    code: bool,
    pareto: bool,
    scale: Scale,
    menu: bool,
    chosen: Option<BTreeSet<String>>,
    without: BTreeSet<String>,
    point: Option<String>,
    find: TextEdit,
}

impl Default for State {
    fn default() -> Self {
        Self {
            chart: Chart::default(),
            code: false,
            pareto: false,
            scale: Scale::default(),
            menu: false,
            chosen: None,
            without: BTreeSet::from(["none".to_owned()]),
            point: None,
            find: TextEdit::default(),
        }
    }
}

impl State {
    fn task<'a>(&self, v: &'a Variant) -> &'a Task {
        if self.code { &v.code } else { &v.all }
    }

    fn on(&self, line: &Line) -> bool {
        self.chosen
            .as_ref()
            .map_or(line.first, |ids| ids.contains(&line.key))
    }
}

pub(super) fn act(step: Step) -> crate::Action {
    crate::Action::Pick(crate::picker::Input::Slop(step))
}

/// A small box with a word, as the site's own switches.
fn check(key: &'static str, label: &'static str, on: bool, c: Colors, step: Step) -> El {
    let mark = row().w(11.).h(11.).radius(2.).center().border(1., c.muted);
    let mark = if on {
        mark.fill(c.accent)
            .child(crate::controls::Icon::Check.draw(9., c.background))
    } else {
        mark
    };
    button(key, label, c, act(step))
        .h(24.)
        .px(4.)
        .gap(6.)
        .child(mark)
        .child(text(label).font(WORD).color(c.text))
}

/// A word with a line under it when it is the one in use.
fn tab(key: String, label: &'static str, on: bool, c: Colors, step: Step) -> El {
    let line = rune::el().h(1.5).w_full();
    button(key, label, c, act(step))
        .px(5.)
        .h(26.)
        .hover(Color::TRANSPARENT)
        .child(
            col()
                .gap(3.)
                .child(
                    text(label)
                        .font(WORD)
                        .color(if on { c.text } else { c.muted }),
                )
                .child(line.fill(if on { c.accent } else { Color::TRANSPARENT })),
        )
}

impl Studio {
    pub(crate) fn slop_step(&mut self, step: Step, tx: &mut rune::Tx) {
        let state = &mut self.selector.slop;
        match step {
            Step::Chart(chart) => {
                state.chart = chart;
                state.point = None;
            }
            Step::Code => state.code = !state.code,
            Step::Pareto => state.pareto = !state.pareto,
            Step::Scale(scale) => state.scale = scale,
            Step::Menu => {
                state.menu = !state.menu;
                state.find.clear();
                if state.menu {
                    tx.focus("slop-find", false);
                }
            }
            Step::Level(level) => {
                if !state.without.remove(&level) {
                    state.without.insert(level);
                }
            }
            Step::Reset => {
                let kept = (state.chart, state.menu);
                *state = State::default();
                (state.chart, state.menu) = kept;
            }
            Step::Point(id) => {
                state.point = (state.point.as_ref() != Some(&id)).then_some(id);
            }
            Step::Toggle(key) => self.slop_toggle(key),
        }
    }

    fn slop_toggle(&mut self, key: String) {
        let Some(list) = self.selector.scores.list() else {
            return;
        };
        let state = &self.selector.slop;
        let mut ids: BTreeSet<String> = palette::lines(list)
            .into_iter()
            .filter(|l| state.on(l))
            .map(|l| l.key)
            .collect();
        if !ids.remove(&key) {
            ids.insert(key);
        }
        self.selector.slop.chosen = Some(ids);
    }

    /// The site's tabs, for the popup's top row.
    pub(super) fn slop_tabs(&self) -> El {
        let c = colors(self.data.colors);
        let current = self.selector.slop.chart;
        let mut tabs = row().gap(4.).min_w(0.).shrink();
        for chart in Chart::ALL {
            let key = format!("slop-chart-{chart:?}");
            let one = tab(key, chart.tab(), chart == current, c, Step::Chart(chart));
            tabs = tabs.child(one.help(chart.title()));
        }
        tabs
    }

    /// The popup's body for Slopalytics.
    pub(super) fn slop_popup(&self) -> El {
        let Some(list) = self.selector.scores.list() else {
            return self.no_scores();
        };
        let c = colors(self.data.colors);
        let state = &self.selector.slop;
        let lines = palette::lines(list);
        let shown: Vec<&Line> = lines.iter().filter(|l| state.on(l)).collect();
        let body = if state.chart.scatter() {
            self.slop_scatter(&shown)
        } else {
            self.slop_rows(&shown)
        };
        let foot = row()
            .center_y()
            .child(text("Data from ").font(FAINT).color(c.muted))
            .child(text("Artificial Analysis").font(FAINT).color(c.text))
            .child(rune::el().grow(1.))
            .child(text(list.date().to_owned()).font(FAINT).color(c.muted));
        col()
            .key("slop-popup")
            .grow(1.)
            .min_h(0.)
            .gap(2.)
            .child(self.slop_head(shown.len()))
            .child(body)
            .child(foot)
    }

    fn slop_head(&self, count: usize) -> El {
        let c = colors(self.data.colors);
        let state = &self.selector.slop;
        let mut line = row().center_y().gap(8.).child(
            text(state.chart.title())
                .font(TITLE)
                .color(c.text)
                .grow(1.)
                .truncate(),
        );
        line = line.child(check("slop-code", "Code only", state.code, c, Step::Code));
        if state.chart.scatter() {
            line = line
                .child(check(
                    "slop-pareto",
                    "Pareto line",
                    state.pareto,
                    c,
                    Step::Pareto,
                ))
                .child(tab(
                    "slop-linear".into(),
                    "Linear",
                    state.scale == Scale::Linear,
                    c,
                    Step::Scale(Scale::Linear),
                ))
                .child(tab(
                    "slop-log".into(),
                    "Log",
                    state.scale == Scale::Log,
                    c,
                    Step::Scale(Scale::Log),
                ));
        }
        line.child(
            button("slop-models", "Models", c, act(Step::Menu))
                .h(26.)
                .px(8.)
                .gap(6.)
                .radius(4.)
                .border(1., c.line)
                .child(text("Models").font(WORD).color(c.text))
                .child(text(count.to_string()).font(FAINT).color(c.muted)),
        )
    }
}

#[cfg(test)]
mod tests;
