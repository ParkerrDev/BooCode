//! The page: its bar, its list and the panel of the open item.
use super::{
    Facet, Input, Menu, Page, act,
    marks::{FILTER, GITHUB, SORT, draw},
    parts::{STRONG, blank, filled, ghost, outline, quiet},
};
use crate::{
    Action, Studio,
    controls::{BODY, CAPTION, Icon, LABEL, TITLE, button, scroll, small},
    frame::Frame,
    theme::Colors,
};
use omarchycode::github::forge::{Kind, Trouble};
use rune::{El, col, el, row, text, text_input};

/// Below this the open item takes the whole page.
const SPLIT: f32 = 900.;

pub fn noun(kind: Kind) -> &'static str {
    match kind {
        Kind::Pull => "pull requests",
        Kind::Issue => "issues",
    }
}

impl Studio {
    pub fn forge_view(&self, width: f32, frame: Frame) -> El {
        let c = self.data.colors;
        let kind = self.forge_kind();
        let page = self.desk();
        let split = width >= SPLIT;
        let mut view = row().key("forge").grow(1.).w_full().min_h(0.);
        if split || page.open.is_none() {
            let mut bare = frame;
            if page.open.is_some() {
                bare.trailing = 0.;
            }
            view = view.child(self.board_view(page, kind, bare));
        }
        if let Some(open) = &page.open {
            let mut panel = col()
                .key("forge-item")
                .min_w(0.)
                .min_h(0.)
                .child(self.item_view(open, kind, frame));
            if split {
                view = view.child(el().w(1.).fill(c.line.alpha(0.6)));
                panel = panel.w((width / 2.).floor());
            } else {
                panel = panel.grow(1.).shrink();
            }
            view = view.child(panel);
        }
        view.children(self.forge_menu(page, kind))
    }

    fn board_view(&self, page: &Page, kind: Kind, frame: Frame) -> El {
        let c = self.data.colors;
        let title = match kind {
            Kind::Pull => "Pull requests",
            Kind::Issue => "Issues",
        };
        let mut heading = frame
            .band(row())
            .pl(16. + frame.leading)
            .pr(12. + frame.trailing)
            .h(46.)
            .center_y()
            .gap(8.)
            .child(text(title).font(TITLE).color(c.text));
        if let Some(board) = page.board.as_ref().filter(|b| b.total > 0) {
            heading = heading.child(quiet(board.total.to_string(), c));
        }
        heading = heading.child(el().grow(1.)).child(small(
            "close-panel",
            "Close",
            Icon::X,
            c,
            Action::Dismiss,
        ));
        col()
            .key("forge-list")
            .grow(1.)
            .shrink()
            .min_w(0.)
            .min_h(0.)
            .child(heading)
            .child(self.toolbar_view(page, kind))
            .child(self.rows_view(page, kind))
    }

    fn toolbar_view(&self, page: &Page, kind: Kind) -> El {
        let c = self.data.colors;
        let chosen = page.scope.chosen();
        let mut filters = tool(
            "forge-filters",
            "Filters",
            &FILTER,
            c,
            Input::Menu(Menu::Filters(None)),
        );
        if chosen > 0 {
            filters = filters.w(44.).gap(5.).child(
                row()
                    .h(16.)
                    .w(16.)
                    .center()
                    .radius(8.)
                    .fill(c.text.alpha(0.12))
                    .child(text(chosen.to_string()).font(STRONG).color(c.text)),
            );
        }
        let refresh = if kind == Kind::Pull {
            "Refresh pull requests"
        } else {
            "Refresh issues"
        };
        row()
            .px(12.)
            .pb(10.)
            .center_y()
            .gap(4.)
            .child(self.search_field(page, kind))
            .child(tool(
                "forge-sort",
                "Sort",
                &SORT,
                c,
                Input::Menu(Menu::Sort),
            ))
            .child(filters)
            .child(small(
                "forge-views",
                "Saved views",
                Icon::Bookmark,
                c,
                act(Input::Menu(Menu::Views)),
            ))
            .child(
                small(
                    "forge-reload",
                    refresh,
                    Icon::Refresh,
                    c,
                    act(Input::Reload),
                )
                .disabled(page.loading),
            )
    }

    fn search_field(&self, page: &Page, kind: Kind) -> El {
        let c = self.data.colors;
        let hint = match kind {
            Kind::Pull => "Search pull requests, or label:bug",
            Kind::Issue => "Search issues",
        };
        let field = text_input(&page.search, LABEL)
            .key("forge-search")
            .label(hint)
            .placeholder(hint, c.muted)
            .single_line()
            .color(c.text)
            .min_w(0.)
            .grow(1.)
            .shrink()
            .on_edit(|s: &mut Self| &mut s.desk_mut().search)
            .on_input_change(Self::search_typed)
            .on_submit(|s: &mut Self, tx| s.act(act(Input::Reload), tx));
        let mut bar = row()
            .grow(1.)
            .shrink()
            .min_w(0.)
            .h(32.)
            .center_y()
            .gap(7.)
            .px(9.)
            .radius(c.round(8.))
            .fill(c.text.alpha(0.03))
            .border(
                1.,
                if page.search.focused {
                    c.signal.alpha(0.6)
                } else {
                    c.edge
                },
            )
            .child(Icon::Search.draw(15., c.muted))
            .child(field);
        if !page.search.text.is_empty() {
            bar = bar.child(
                button("forge-clear", "Clear search", c, act(Input::ClearSearch))
                    .w(20.)
                    .h(20.)
                    .px(0.)
                    .center()
                    .child(Icon::X.draw(12., c.muted)),
            );
        }
        bar
    }

    fn rows_view(&self, page: &Page, kind: Kind) -> El {
        let c = self.data.colors;
        let Some(board) = &page.board else {
            return match &page.error {
                Some(error) => self.trouble_view(error, kind),
                None => blank(&format!("Loading {}…", noun(kind)), "", None, c),
            };
        };
        if board.sources.is_empty() {
            return self.without_projects(kind);
        }
        if board.rows.is_empty() && page.error.is_none() {
            return self.nothing(page, kind);
        }
        let mut list = scroll("forge-rows").px(8.).pb(12.);
        if let Some(error) = &page.error {
            list = list.child(stale(error, kind, c));
        }
        list = self.fill_rows(list, page, board, kind);
        if board.skipped > 0 {
            list = list.child(
                quiet(
                    format!("{} more repositories do not fit in one search. Choose a project in Filters.", board.skipped),
                    c,
                )
                .wrap()
                .padding(12.),
            );
        }
        if board.cursor.is_some() {
            let words = if page.extending {
                "Loading…".to_owned()
            } else {
                match kind {
                    Kind::Pull => "Load more pull requests".to_owned(),
                    Kind::Issue => "Load more".to_owned(),
                }
            };
            list =
                list.child(
                    row().w_full().center().py(10.).child(
                        outline("forge-more", words, c, Input::More).disabled(page.extending),
                    ),
                );
        }
        list
    }

    fn trouble_view(&self, error: &Trouble, kind: Kind) -> El {
        let c = self.data.colors;
        let mut tools = row().gap(8.).center_y();
        if error.needs_sign_in() {
            tools = tools.child(filled("forge-sign-in", "Open settings", c, Input::SignIn));
        }
        tools = tools.child(outline("forge-retry", "Retry", c, Input::Reload));
        blank(
            &format!("Could not load {}", noun(kind)),
            &error.to_string(),
            Some(tools),
            c,
        )
    }

    fn without_projects(&self, kind: Kind) -> El {
        let c = self.data.colors;
        let (title, detail) = match kind {
            Kind::Pull => (
                "No projects in this workspace",
                "Add a project, and the pull requests from its repository appear here.",
            ),
            Kind::Issue => (
                "No trackers to read",
                "Add a project whose remote is on github.com.",
            ),
        };
        let add = button(
            "forge-add",
            "Add project",
            c,
            Action::Show(crate::Panel::Project),
        )
        .h(28.)
        .border(1., c.edge)
        .child(text("Add project").font(CAPTION).color(c.text));
        blank(title, detail, Some(add), c)
    }

    fn nothing(&self, page: &Page, kind: Kind) -> El {
        let c = self.data.colors;
        if page.loading {
            return blank(&format!("Loading {}…", noun(kind)), "", None, c);
        }
        let words = page.search.text.trim();
        if !words.is_empty() {
            let tools = row()
                .gap(8.)
                .child(outline(
                    "forge-unsearch",
                    "Clear search",
                    c,
                    Input::ClearSearch,
                ))
                .child(ghost("forge-again", "Check again", c, Input::Reload));
            return blank(&format!("Nothing matches “{words}”"), "", Some(tools), c);
        }
        if page.scope.chosen() > 0 {
            return blank(
                if kind == Kind::Pull {
                    "Nothing under these filters"
                } else {
                    "No issues under these filters."
                },
                "Widen the state, involvement or project filter to see more.",
                Some(outline(
                    "forge-widen",
                    "Clear filters",
                    c,
                    Input::Scope(Box::new(omarchycode::github::forge::Scope {
                        order: page.scope.order,
                        ..omarchycode::github::forge::Scope::new(kind)
                    })),
                )),
                c,
            );
        }
        match kind {
            Kind::Pull => blank(
                "No pull requests",
                "Pull requests from every project in this workspace appear here.",
                None,
                c,
            ),
            Kind::Issue => blank(
                "No issues",
                "Open issues from every project in this workspace appear here.",
                None,
                c,
            ),
        }
    }

    /// The menu that is open on this page, over the button that opened it.
    fn forge_menu(&self, page: &Page, kind: Kind) -> Option<El> {
        Some(match page.menu? {
            Menu::Sort => self.sort_menu(page, kind),
            Menu::Filters(facet) => self.filter_menu(page, kind, facet),
            Menu::Views => self.views_menu(page),
            Menu::Checkout => self.checkout_menu(),
            Menu::More => self.more_menu(page)?,
            Menu::State => self.state_menu(page)?,
        })
    }
}

/// A 28 point tool of the bar with one of this page's own icons.
fn tool(
    key: &'static str,
    label: &'static str,
    mark: &'static rune::Icon,
    c: Colors,
    input: Input,
) -> El {
    button(key, label, c, act(input))
        .w(28.)
        .h(28.)
        .px(0.)
        .center()
        .help(label)
        .child(draw(mark, 16., c.muted))
}

fn stale(error: &Trouble, kind: Kind, c: Colors) -> El {
    row()
        .padding(10.)
        .gap(8.)
        .center_y()
        .radius(c.round(8.))
        .fill(c.error.alpha(0.08))
        .child(
            text(format!("{error} Showing the last {} loaded.", noun(kind)))
                .font(BODY)
                .color(c.error)
                .grow(1.)
                .shrink()
                .wrap(),
        )
        .child(outline("forge-retry", "Retry", c, Input::Reload))
}

pub fn github_mark(size: f32, c: Colors) -> El {
    draw(&GITHUB, size, c.text)
}

/// Facets that offer a list of names have a field to find one.
pub fn searched(facet: Facet) -> bool {
    matches!(facet, Facet::Author | Facet::Assignee | Facet::Labels)
}
