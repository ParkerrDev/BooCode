//! The composer's popup with one site's chart, and the page with the sites.
use super::{
    index::SMALL,
    site::{MARK, SERIF},
};
use crate::{
    Action, Panel, Studio,
    controls::{Icon, button, small},
    frame::Frame,
    picker::Input,
    theme::Colors,
};
use omarchycode::ModelSource;
use rune::{Color, El, TextStyle, col, el, row, text};

/// Slopalytics's name in its two colors.
fn slopalytics(size: f32, c: Colors) -> El {
    let part = |word: &'static str, color: Color| {
        text(word)
            .font(TextStyle::new(size, 500.).tracking(-0.3))
            .color(color)
    };
    row()
        .child(part("slop", c.accent))
        .child(part("alytics", c.text))
}

impl Studio {
    /// The site whose chart is drawn here, if one is on screen.
    fn charted(&self) -> Option<ModelSource> {
        if self.panel != Some(Panel::Models) {
            return None;
        }
        let current = self.selector.sources.current;
        if !self.library_ui.page_mode {
            return Some(match current {
                ModelSource::Slopalytics => current,
                _ => ModelSource::Analysis,
            });
        }
        let native = !self.selector.plans.visible && current != ModelSource::HuggingFace;
        (native && !self.web_shown()).then_some(current)
    }

    pub(super) fn index_shown(&self) -> bool {
        self.charted() == Some(ModelSource::Analysis)
    }

    pub(super) fn slop_shown(&self) -> bool {
        self.charted() == Some(ModelSource::Slopalytics)
    }

    /// What is open over the model numbers.
    pub(crate) fn scores_over(&self) -> Option<El> {
        self.index_over()
            .or_else(|| self.slop_over())
            .or_else(|| self.source_popup())
    }

    /// The colors of what the panel shows, for the popup around it.
    pub(crate) fn scores_colors(&self) -> Colors {
        if self.slop_shown() {
            super::slop::colors(self.data.colors)
        } else {
            self.site()
        }
    }

    /// Everything the Model scores panel shows, its own header included.
    pub(crate) fn scores_panel(&self, frame: Frame) -> El {
        if !self.library_ui.page_mode {
            return self.scores_popup();
        }
        let body = if self.selector.plans.visible {
            Self::page_column(self.plans())
        } else {
            match self.selector.sources.current {
                ModelSource::HuggingFace => {
                    Self::page_column(self.browse_source(ModelSource::HuggingFace))
                }
                _ if self.web_shown() => self.web_view(),
                _ => Self::page_column(self.scores_chart()),
            }
        };
        col()
            .key("analysis-page")
            .grow(1.)
            .min_h(0.)
            .fill(self.scores_colors().background)
            .child(self.site_header(frame))
            .child(body)
    }

    fn page_column(body: El) -> El {
        col().grow(1.).min_h(0.).center_y().child(
            col()
                .grow(1.)
                .min_h(0.)
                .w_full()
                .max_w(900.)
                .py(18.)
                .child(body),
        )
    }

    fn scores_chart(&self) -> El {
        if self.slop_shown() {
            col()
                .grow(1.)
                .min_h(0.)
                .gap(6.)
                .child(self.slop_tabs())
                .child(self.slop_popup())
        } else {
            col()
                .grow(1.)
                .min_h(0.)
                .gap(8.)
                .child(self.index_tabs())
                .child(self.index_popup())
        }
    }

    fn site_header(&self, frame: Frame) -> El {
        let c = self.site();
        let mut header = frame
            .band(row())
            .key("analysis-header")
            .h(46.)
            .pl(12. + frame.leading)
            .pr(12. + frame.trailing)
            .gap(4.)
            .center_y()
            .border_sides([0., 0., 1., 0.], c.line)
            .fill(c.background)
            .child(self.site_tabs());
        header = if self.selector.plans.visible {
            header.child(el().grow(1.))
        } else {
            header.children(self.web_tools())
        };
        header.child(small("close-panel", "Close", Icon::X, c, Action::Dismiss))
    }

    /// The page's tabs: the two sites, Hugging Face's list and your plans.
    fn site_tabs(&self) -> El {
        let c = self.site();
        let current = self.selector.sources.current;
        let plans = self.selector.plans.visible;
        let mut tabs = row().gap(2.);
        for source in ModelSource::ALL {
            let on = source == current && !plans;
            let ink = if on { c.text } else { c.muted };
            let name = match source {
                ModelSource::Analysis => row()
                    .center_y()
                    .gap(7.)
                    .child(rune::icon(&MARK, 13.).color(ink))
                    .child(
                        text("Artificial Analysis")
                            .font(TextStyle::new(14., 400.).family(SERIF))
                            .color(ink),
                    ),
                ModelSource::Slopalytics if on => {
                    slopalytics(14.5, super::slop::colors(self.data.colors))
                }
                ModelSource::Slopalytics => slopalytics(
                    14.5,
                    Colors {
                        accent: c.muted,
                        text: c.muted,
                        ..c
                    },
                ),
                ModelSource::HuggingFace => text(source.name()).font(SMALL).color(ink),
            };
            tabs = tabs.child(
                page_tab(
                    format!("source-{source:?}"),
                    source.name(),
                    on,
                    c,
                    Action::Pick(Input::Sources(super::sources::Step::Source(source))),
                )
                .child(name),
            );
        }
        tabs.child(
            page_tab(
                "source-plans".into(),
                "Your plans",
                plans,
                c,
                Action::Pick(Input::Plans),
            )
            .child(text("Your plans").font(SMALL).color(if plans {
                c.text
            } else {
                c.muted
            })),
        )
    }

    fn scores_popup(&self) -> El {
        let c = self.scores_colors();
        let slop = self.slop_shown();
        let strip = row()
            .center_y()
            .gap(2.)
            .child(self.popup_source(ModelSource::Analysis))
            .child(self.popup_source(ModelSource::Slopalytics))
            .child(el().w(1.).h(16.).fill(c.line))
            .child(el().w(4.))
            .child(if slop {
                self.slop_tabs()
            } else {
                self.index_tabs()
            })
            .child(el().grow(1.))
            .child(small(
                "open-leaderboard",
                "Open the full page",
                Icon::Out,
                c,
                Action::Page(Panel::Models),
            ));
        col()
            .grow(1.)
            .min_h(0.)
            .px(14.)
            .py(9.)
            .gap(7.)
            .child(strip)
            .child(if slop {
                self.slop_popup()
            } else {
                self.index_popup()
            })
    }

    /// One of the popup's two sites, as a small mark.
    fn popup_source(&self, source: ModelSource) -> El {
        let c = self.scores_colors();
        let slop = source == ModelSource::Slopalytics;
        let on = self.slop_shown() == slop;
        let mark = if slop {
            // The first letter of its name, in its own sand color.
            text("s")
                .font(TextStyle::new(17., 600.).lh(17.))
                .color(if on { c.accent } else { c.muted })
        } else {
            rune::icon(&MARK, 13.).color(if on { c.text } else { c.muted })
        };
        button(
            format!("popup-{source:?}"),
            source.name(),
            c,
            Action::Pick(Input::Sources(super::sources::Step::Source(source))),
        )
        .w(28.)
        .h(26.)
        .px(0.)
        .center()
        .radius(6.)
        .fill(if on { c.tint } else { Color::TRANSPARENT })
        .help(source.name())
        .child(mark)
    }
}

/// The frame of one of the page's tabs.
fn page_tab(key: String, label: &'static str, on: bool, c: Colors, action: Action) -> El {
    button(key, label, c, action)
        .h(30.)
        .px(10.)
        .radius(7.)
        .fill(if on { c.tint } else { Color::TRANSPARENT })
}
