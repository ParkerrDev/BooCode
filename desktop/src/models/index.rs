//! The Intelligence Index chart in the composer's popup: the bar leaderboard
//! of Artificial Analysis's front page with its colors, names, tabs and
//! controls, only smaller. It scrolls sideways.
mod bars;
mod country;
mod menus;

use crate::{Panel, Studio, controls::Icon, theme::Colors};
use omarchycode::{Comparison, Variant};
use rune::{Color, El, FileDialogOptions, TextEdit, TextStyle, Tx, col, el, row, text};
use std::{collections::BTreeSet, path::PathBuf};

pub(super) const SMALL: TextStyle = TextStyle::new(12., 450.).lh(16.).family(super::site::SANS);
pub(super) const TINY: TextStyle = TextStyle::new(11., 400.).lh(14.).family(super::site::SANS);
/// The purple of the site's switches and dots.
pub(super) fn purple() -> Color {
    Color::srgb(0x007c_3aed)
}
/// The page the chart is on.
const PLACE: &str = "https://artificialanalysis.ai/#artificial-analysis-intelligence-index";

/// The tabs over the chart. The site's fourth, by input, needs numbers that
/// are not published anywhere a program may read them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum View {
    #[default]
    Creator,
    Weights,
    Country,
}

impl View {
    const ALL: [Self; 3] = [Self::Creator, Self::Weights, Self::Country];

    fn label(self) -> &'static str {
        match self {
            Self::Creator => "Intelligence Index",
            Self::Weights => "Open Weights / Proprietary",
            Self::Country => "By Country",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Creator => "Artificial Analysis Intelligence Index",
            Self::Weights => "Artificial Analysis Intelligence Index by Open Weights / Proprietary",
            Self::Country => "Leading Models by Country",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Menu {
    Display,
    Models,
}

/// Which models the list in the picker is cut down to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Weights {
    #[default]
    Any,
    Open,
    Closed,
}

/// What a click in the popup asks for.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    View(View),
    Menu(Menu),
    /// The size of the names under the bars, in points.
    Size(f32),
    Ticks,
    CopyLink,
    Picture,
    Data,
    /// Show or hide a model.
    Toggle(String),
    /// Every model the picker lists.
    All,
    Clear,
    Reset,
    Save,
    Load,
    Filter,
    Weights(Weights),
    /// Open a bar's card, or close it.
    Bar(String),
    Use(String),
    Site(String),
}

pub(crate) struct State {
    view: View,
    menu: Option<Menu>,
    size: f32,
    ticks: bool,
    /// The models on show, or the ones the site starts with.
    chosen: Option<BTreeSet<String>>,
    open: Option<String>,
    find: TextEdit,
    filtering: bool,
    weights: Weights,
    copied: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            view: View::default(),
            menu: None,
            size: 11.,
            ticks: false,
            chosen: None,
            open: None,
            find: TextEdit::default(),
            filtering: false,
            weights: Weights::default(),
            copied: false,
        }
    }
}

impl State {
    /// The models on show, smartest first.
    fn shown<'a>(&self, list: &'a Comparison) -> Vec<&'a Variant> {
        let first;
        let ids = if let Some(ids) = &self.chosen {
            ids
        } else {
            first = list.featured().into_iter().collect();
            &first
        };
        let mut rows: Vec<&Variant> = list
            .variants
            .iter()
            .take(2000)
            .filter(|v| v.all.intelligence.is_some() && ids.contains(&v.id))
            .collect();
        let score = |v: &Variant| v.all.intelligence.unwrap_or_default();
        rows.sort_by(|a, b| score(b).total_cmp(&score(a)));
        rows
    }

    pub(crate) fn close(&mut self) {
        self.menu = None;
        self.open = None;
    }
}

pub(super) fn act(step: Step) -> crate::Action {
    crate::Action::Pick(crate::picker::Input::Index(step))
}

/// One of the square buttons at the chart's corner.
pub(super) fn tool(key: &str, label: &'static str, icon: Icon, c: Colors, step: Step) -> El {
    crate::controls::button(key, label, c, act(step))
        .w(26.)
        .h(26.)
        .px(0.)
        .center()
        .radius(6.)
        .border(1., c.line)
        .help(label)
        .child(icon.draw(14., c.text))
}

impl Studio {
    pub(crate) fn index_step(&mut self, step: Step, tx: &mut Tx) {
        let state = &mut self.selector.index;
        match step {
            Step::View(view) => {
                state.view = view;
                state.close();
            }
            Step::Menu(menu) => self.index_menu(menu, tx),
            Step::Size(size) => state.size = size.clamp(8., 14.),
            Step::Ticks => state.ticks = !state.ticks,
            Step::CopyLink => {
                state.copied = true;
                tx.copy(PLACE.to_owned());
                self.note = Some("Copied to clipboard".into());
            }
            Step::Picture => Self::chart_picture(tx),
            Step::Data => self.chart_data(tx),
            Step::Filter => state.filtering = !state.filtering,
            Step::Weights(weights) => state.weights = weights,
            Step::Bar(id) => {
                state.menu = None;
                state.open = (state.open.as_ref() != Some(&id)).then_some(id);
            }
            Step::Use(id) => self.use_measured(&id),
            Step::Site(url) => self.web_go(omarchycode::ModelSource::Analysis, &url, tx),
            choice => self.choose_models(choice),
        }
    }

    fn index_menu(&mut self, menu: Menu, tx: &mut Tx) {
        let state = &mut self.selector.index;
        let next = (state.menu != Some(menu)).then_some(menu);
        state.close();
        state.menu = next;
        state.find.clear();
        if next == Some(Menu::Models) {
            tx.focus("index-find", false);
        }
    }

    fn choose_models(&mut self, step: Step) {
        let Some(list) = self.selector.scores.list() else {
            return;
        };
        let state = &self.selector.index;
        let mut ids: BTreeSet<String> = state
            .chosen
            .clone()
            .unwrap_or_else(|| list.featured().into_iter().collect());
        match step {
            Step::Toggle(id) => {
                if !ids.remove(&id) {
                    ids.insert(id);
                }
            }
            Step::All => ids.extend(state.listed(list).iter().map(|v| v.id.clone())),
            Step::Clear => ids.clear(),
            Step::Load => ids = self.prefs.chart.iter().cloned().collect(),
            Step::Save => {
                self.prefs.chart = ids.into_iter().take(2000).collect();
                self.note = Some("Saved this choice of models".into());
                return self.change_interface();
            }
            _ => {
                self.selector.index.chosen = None;
                return;
            }
        }
        self.selector.index.chosen = Some(ids);
    }

    pub(crate) fn visit(&mut self, url: &str, tx: &mut Tx) {
        if tx.open_url_redacted(url).is_err() {
            self.note = Some("Could not open the page in your browser.".into());
        }
    }

    /// Runs this pane on the model a bar stands for.
    fn use_measured(&mut self, id: &str) {
        if self.panel != Some(Panel::Models) || self.busy() {
            return;
        }
        let list = self.selector.scores.list();
        let row = list.and_then(|l| l.variants.iter().find(|v| v.id == id));
        let Some(row) = row else { return };
        let Some((provider, model, level)) = self.runs(row) else {
            self.note = Some(format!("None of your accounts runs {}.", row.model()));
            return;
        };
        self.write(crate::Change::Pick(
            self.active.target,
            provider,
            Some(model),
            level,
        ));
    }

    fn chart_picture(tx: &mut Tx) {
        tx.capture_subtree("index-chart", |s: &mut Self, result, tx| match result {
            Ok(pixels) => {
                let (width, height, rgba) = pixels.to_rgba().unwrap_or_default();
                let picture = rune::FramePixels {
                    width,
                    height,
                    scale: 1.,
                    rgba: rgba.into(),
                };
                match picture.to_png() {
                    Some(bytes) => Self::keep_copy("intelligence-index.png", bytes, tx),
                    None => s.note = Some("The chart could not be drawn as an image.".into()),
                }
            }
            Err(error) => s.note = Some(error),
        });
    }

    fn chart_data(&self, tx: &mut Tx) {
        let Some(list) = self.selector.scores.list() else {
            return;
        };
        let mut out = String::from("model,creator,released,intelligence_index,usd_per_task\n");
        let plain = |v: &str| format!("\"{}\"", v.replace('"', "\"\""));
        let number = |v: Option<f64>| v.map_or_else(String::new, |n| n.to_string());
        for v in self.selector.index.shown(list) {
            let cells = [
                plain(&v.name),
                plain(&v.maker),
                plain(&v.released),
                number(v.all.intelligence),
                number(v.all.cost),
            ];
            out.push_str(&cells.join(","));
            out.push('\n');
        }
        Self::keep_copy("intelligence-index.csv", out.into_bytes(), tx);
    }

    /// Asks where to put a file and writes it there.
    pub(super) fn keep_copy(name: &str, bytes: Vec<u8>, tx: &mut Tx) {
        let options = FileDialogOptions {
            title: "Save a copy".into(),
            file_name: Some(name.to_owned()),
            ..FileDialogOptions::default()
        };
        tx.save_file(options, move |s: &mut Self, result, _| {
            let done = result
                .map_err(|e| e.to_string())
                .and_then(|path: Option<PathBuf>| {
                    let Some(path) = path else { return Ok(None) };
                    std::fs::write(&path, &bytes).map_err(|e| e.to_string())?;
                    Ok(Some(format!("Saved {}", path.display())))
                });
            match done {
                Ok(note) => s.note = note,
                Err(error) => s.note = Some(error),
            }
        });
    }

    /// The popup's body for Artificial Analysis.
    pub(super) fn index_popup(&self) -> El {
        let Some(list) = self.selector.scores.list() else {
            return self.no_scores();
        };
        let rows = self.selector.index.shown(list);
        col()
            .key("index-popup")
            .grow(1.)
            .min_h(0.)
            .gap(4.)
            .child(self.index_head(list, rows.len()))
            .child(self.index_chart(&rows))
    }

    pub(super) fn no_scores(&self) -> El {
        let c = self.site();
        let scores = &self.selector.scores;
        let words = match scores.warning() {
            _ if scores.loading() => "Reading the scores…".to_owned(),
            Some(error) => error.to_owned(),
            None => "No scores are saved on this computer yet.".to_owned(),
        };
        col()
            .grow(1.)
            .center()
            .child(text(words).font(SMALL).color(c.muted).wrap())
    }

    fn index_head(&self, list: &Comparison, count: usize) -> El {
        let c = self.site();
        let state = &self.selector.index;
        let day = list
            .warning
            .clone()
            .unwrap_or_else(|| format!("Leading models · measured by {}", list.date()));
        let title = row()
            .center_y()
            .gap(4.)
            .key("index-title")
            .hit()
            .cursor(rune::Cursor::Pointer)
            .on_press(|s: &mut Self, tx: &mut Tx| {
                s.act(crate::Action::Page(Panel::Models), tx);
            })
            .help("Open Artificial Analysis here")
            .child(
                text(state.view.title())
                    .font(TextStyle::new(16., 400.).family(super::site::SERIF))
                    .color(c.text)
                    .truncate(),
            )
            .child(Icon::Out.draw(11., c.muted));
        let choose = crate::controls::button(
            "index-models",
            "Choose models",
            c,
            act(Step::Menu(Menu::Models)),
        )
        .w(190.)
        .h(26.)
        .px(9.)
        .radius(6.)
        .fill(c.bubble)
        .border(1., c.line)
        .child(
            text(format!("{count} of {} models", list.variants.len()))
                .font(SMALL)
                .color(c.text)
                .grow(1.),
        )
        .child(Icon::Sort.draw(12., c.text));
        row()
            .gap(8.)
            .center_y()
            .child(
                col()
                    .grow(1.)
                    .min_w(0.)
                    .shrink()
                    .child(title)
                    .child(text(day).font(TINY).color(c.muted).truncate()),
            )
            .child(self.index_tools())
            .child(choose)
    }

    fn index_tools(&self) -> El {
        let c = self.site();
        let copied = self.selector.index.copied;
        row()
            .gap(4.)
            .child(tool(
                "index-display",
                "Open chart display settings",
                Icon::Sliders,
                c,
                Step::Menu(Menu::Display),
            ))
            .child(tool(
                "index-link",
                "Copy link to this section",
                if copied { Icon::Check } else { Icon::Link },
                c,
                Step::CopyLink,
            ))
            .child(tool(
                "index-picture",
                "Download chart as image",
                Icon::Picture,
                c,
                Step::Picture,
            ))
            .child(tool(
                "index-data",
                "Download data",
                Icon::Table,
                c,
                Step::Data,
            ))
    }

    /// The site's tabs, for the popup's top row.
    pub(super) fn index_tabs(&self) -> El {
        let c = self.site();
        let current = self.selector.index.view;
        let mut tabs = row().gap(2.).min_w(0.).shrink();
        for view in View::ALL {
            let on = view == current;
            tabs = tabs.child(
                crate::controls::button(
                    format!("index-view-{view:?}"),
                    view.label(),
                    c,
                    act(Step::View(view)),
                )
                .h(26.)
                .px(9.)
                .radius(4.)
                .fill(if on { c.tint } else { Color::TRANSPARENT })
                .child(
                    text(view.label())
                        .font(TextStyle::new(12., 500.).family(super::site::SANS))
                        .color(if on { c.text } else { c.muted }),
                ),
            );
        }
        tabs
    }

    /// The dots that say what the colors mean.
    fn index_legend(&self, rows: &[&Variant]) -> El {
        let c = self.site();
        let dark = c.dark();
        let state = &self.selector.index;
        let word = |value: &str| text(value.to_owned()).font(TINY).color(c.text);
        let mut line = row().center_y().gap(10.).h(16.);
        if rows.iter().any(|v| v.closed()) {
            line = line.child(
                row()
                    .center_y()
                    .gap(5.)
                    .child(bars::checks(
                        16.,
                        12.,
                        c.muted.mix(c.background, 0.55),
                        c.muted,
                    ))
                    .child(word("No publicly available API")),
            );
        }
        if state.view != View::Creator {
            let mut seen: Vec<(&str, Color)> = Vec::new();
            for v in rows {
                let pair = state.view.paint(v, dark);
                if !seen.contains(&pair) && seen.len() < 12 {
                    seen.push(pair);
                }
            }
            for (name, color) in seen {
                let dot = el().w(6.).h(6.).radius(3.).fill(color);
                line = line.child(row().center_y().gap(4.).child(dot).child(word(name)));
            }
        }
        line.child(el().grow(1.)).child(
            row()
                .center_y()
                .gap(4.)
                .child(rune::icon(&super::site::MARK, 9.).color(purple()))
                .child(
                    text("Artificial Analysis")
                        .font(TextStyle::new(11., 400.).family(super::site::SERIF))
                        .color(c.text),
                ),
        )
    }
}

#[cfg(test)]
mod tests;
