//! The menus of the bar and of the open item.
use super::{
    Facet, Input, Menu, Page, Press, act,
    marks::{ASK, FILES, HAMMER, OUTSIDE, PASS, SHUT, SLASH, draw, phase},
    page::searched,
    parts::{MONO, choice, danger, divide, ghost, heading, quiet},
};
use crate::{
    Studio,
    controls::{CAPTION, Icon, LABEL, button, scroll, small},
    theme::Colors,
};
use omarchycode::github::{
    Method,
    forge::{
        Ask, Item, Kind, Label, Order, Part, Person, Phase, Report, SavedPage, Scope, Standing,
        Verdicts,
    },
};
use rune::{Align, El, Key, KeyEvent, Side, col, row, text, text_input};
use std::collections::BTreeMap;

fn height(rows: usize, most: f32) -> f32 {
    f32::from(u16::try_from(rows).unwrap_or(u16::MAX))
        .mul_add(30., 10.)
        .min(most)
}

impl Studio {
    fn drop(&self, anchor: &str, width: f32, c: Colors) -> El {
        let menu = c
            .popover(col().key("forge-menu").w(width).padding(5.))
            .modal_tx(true, |s: &mut Self, _| s.desk_mut().menu = None)
            // Escape closes the choices beside the menu before the menu itself.
            .on_key_preview(|s: &mut Self, event: &KeyEvent, _| {
                let inner = matches!(s.desk().menu, Some(Menu::Filters(Some(_))));
                event.key == Key::Escape && inner && s.back_out_of_forge()
            });
        self.attach(menu, anchor, (Side::Bottom, Align::End, 4.))
    }
}

fn scoped(scope: &Scope, change: impl FnOnce(&mut Scope)) -> Input {
    let mut next = scope.clone();
    change(&mut next);
    Input::Scope(Box::new(next))
}

fn orders(kind: Kind) -> &'static [(Order, &'static str)] {
    match kind {
        Kind::Pull => &[
            (Order::Ready, "Merge readiness"),
            (Order::Blocked, "Blocked on me"),
            (Order::Updated, "Recently updated"),
            (Order::Newest, "Newest shown"),
            (Order::Oldest, "Oldest shown"),
            (Order::Largest, "Largest shown"),
            (Order::Smallest, "Smallest shown"),
        ],
        Kind::Issue => &[
            (Order::Updated, "Recently updated"),
            (Order::Newest, "Newest"),
        ],
    }
}

fn standings(kind: Kind) -> &'static [(Standing, &'static str)] {
    match kind {
        Kind::Pull => &[
            (Standing::Open, "Open"),
            (Standing::Closed, "Closed"),
            (Standing::Merged, "Merged"),
            (Standing::All, "All"),
        ],
        Kind::Issue => &[
            (Standing::Open, "Open"),
            (Standing::Closed, "Closed"),
            (Standing::All, "All"),
        ],
    }
}

fn parts(kind: Kind) -> &'static [(Part, &'static str)] {
    match kind {
        Kind::Pull => &[
            (Part::All, "All"),
            (Part::Reviewing, "Reviewing"),
            (Part::Authored, "Authored"),
        ],
        Kind::Issue => &[
            (Part::All, "Everyone"),
            (Part::Assigned, "Assigned to me"),
            (Part::Authored, "Opened by me"),
            (Part::Mentioned, "Mentioning me"),
        ],
    }
}

const DRAFTS: [(Option<bool>, &str); 3] = [
    (None, "All"),
    (Some(true), "Drafts only"),
    (Some(false), "Hide drafts"),
];
const REVIEWS: [(Option<Verdicts>, &str); 5] = [
    (None, "All"),
    (Some(Verdicts::Approved), "Approved"),
    (Some(Verdicts::Changes), "Changes requested"),
    (Some(Verdicts::Required), "Review required"),
    (Some(Verdicts::None), "No reviews"),
];
const CHECKS: [(Option<bool>, &str); 3] = [
    (None, "All"),
    (Some(true), "Passing"),
    (Some(false), "Failing"),
];

fn facets(kind: Kind) -> &'static [(Facet, &'static str)] {
    match kind {
        Kind::Pull => &[
            (Facet::Standing, "State"),
            (Facet::Part, "Involvement"),
            (Facet::Author, "Author"),
            (Facet::Labels, "Labels"),
            (Facet::Drafts, "Draft"),
            (Facet::Review, "Review"),
            (Facet::Checks, "Checks"),
            (Facet::Project, "Project"),
        ],
        Kind::Issue => &[
            (Facet::Standing, "State"),
            (Facet::Part, "Involvement"),
            (Facet::Labels, "Labels"),
            (Facet::Assignee, "Assignee"),
            (Facet::Project, "Project"),
        ],
    }
}

fn named<T: PartialEq + Copy>(options: &[(T, &'static str)], value: T) -> String {
    options
        .iter()
        .find(|(held, _)| *held == value)
        .map_or_default(|(_, words)| (*words).to_owned())
}

fn login(name: &str) -> String {
    name.strip_prefix("app/").unwrap_or(name).to_owned()
}

impl Studio {
    pub(super) fn sort_menu(&self, page: &Page, kind: Kind) -> El {
        let c = self.data.colors;
        let mut menu = self.drop("forge-sort", 210., c);
        for (at, (order, words)) in orders(kind).iter().enumerate() {
            menu = menu.child(choice(
                format!("forge-order-{at}"),
                *words,
                page.scope.order == *order,
                c,
                scoped(&page.scope, |s| s.order = *order),
            ));
        }
        menu
    }

    fn facet_value(&self, page: &Page, kind: Kind, facet: Facet) -> String {
        let scope = &page.scope;
        match facet {
            Facet::Standing => named(standings(kind), scope.standing),
            Facet::Part => named(parts(kind), scope.part),
            Facet::Author => scope.author.as_deref().map_or("Anyone".into(), login),
            Facet::Assignee => scope.assignee.as_deref().map_or("Anyone".into(), login),
            Facet::Labels => match scope.labels.as_slice() {
                [] => "Any".into(),
                [one] => one.clone(),
                many => many.len().to_string(),
            },
            Facet::Drafts => named(&DRAFTS, scope.drafts),
            Facet::Review => named(&REVIEWS, scope.verdict),
            Facet::Checks => named(&CHECKS, scope.passing),
            Facet::Project => scope.project.map_or("All projects".into(), |id| {
                self.data
                    .overview
                    .projects
                    .iter()
                    .find(|p| p.id == id)
                    .map_or("Removed project".into(), |p| p.name.clone())
            }),
        }
    }

    pub(super) fn filter_menu(&self, page: &Page, kind: Kind, facet: Option<Facet>) -> El {
        let c = self.data.colors;
        let mut menu = self.drop("forge-filters", 250., c);
        for (key, words) in facets(kind) {
            let on = facet == Some(*key);
            let mut line = button(
                format!("forge-facet-{key:?}"),
                *words,
                c,
                act(Input::Menu(Menu::Filters((!on).then_some(*key)))),
            )
            .h(30.)
            .px(8.)
            .child(text(*words).font(LABEL).color(c.text))
            .child(
                row().grow(1.).shrink().min_w(0.).justify_end().child(
                    text(self.facet_value(page, kind, *key))
                        .font(CAPTION)
                        .color(c.muted)
                        .shrink()
                        .truncate(),
                ),
            )
            .child(Icon::Chevron.draw(12., c.muted));
            if on {
                line = line.fill(c.text.alpha(0.08));
            }
            menu = menu.child(line);
        }
        if page.scope.chosen() > 0 {
            let order = page.scope.order;
            menu = menu.child(divide(c)).child(choice(
                "forge-reset",
                "Clear filters",
                false,
                c,
                Input::Scope(Box::new(Scope {
                    order,
                    ..Scope::new(kind)
                })),
            ));
        }
        match facet {
            Some(facet) => menu.child(self.facet_menu(page, kind, facet)),
            None => menu,
        }
    }

    fn facet_menu(&self, page: &Page, kind: Kind, facet: Facet) -> El {
        let c = self.data.colors;
        let rows = self.facet_rows(page, kind, facet);
        let find = searched(facet);
        let tall = height(rows.len(), 300.) + if find { 38. } else { 0. };
        let mut menu = self.attach(
            c.popover(col().key("forge-facet").w(230.).h(tall).padding(5.)),
            format!("forge-facet-{facet:?}"),
            (Side::Left, Align::Start, 8.),
        );
        if find {
            let hint = if facet == Facet::Labels {
                "Find a label"
            } else {
                "Find a person"
            };
            menu = menu.child(
                row().h(32.).px(8.).center_y().child(
                    text_input(&page.find, LABEL)
                        .key("forge-find")
                        .label(hint)
                        .placeholder(hint, c.muted)
                        .single_line()
                        .color(c.text)
                        .w_full()
                        .on_edit(|s: &mut Self| &mut s.desk_mut().find),
                ),
            );
        }
        menu.child(scroll("forge-facet-rows").children(rows))
    }

    fn facet_rows(&self, page: &Page, kind: Kind, facet: Facet) -> Vec<El> {
        let c = self.data.colors;
        let scope = &page.scope;
        let line = |at: usize, words: &str, on: bool, input: Input| {
            choice(format!("forge-choice-{at}"), words, on, c, input)
        };
        match facet {
            Facet::Standing => (0..)
                .zip(standings(kind))
                .map(|(at, (v, w))| {
                    line(
                        at,
                        w,
                        scope.standing == *v,
                        scoped(scope, |s| s.standing = *v),
                    )
                })
                .collect(),
            Facet::Part => (0..)
                .zip(parts(kind))
                .map(|(at, (v, w))| line(at, w, scope.part == *v, scoped(scope, |s| s.part = *v)))
                .collect(),
            Facet::Drafts => (0..)
                .zip(DRAFTS)
                .map(|(at, (v, w))| line(at, w, scope.drafts == v, scoped(scope, |s| s.drafts = v)))
                .collect(),
            Facet::Review => (0..)
                .zip(REVIEWS)
                .map(|(at, (v, w))| {
                    line(at, w, scope.verdict == v, scoped(scope, |s| s.verdict = v))
                })
                .collect(),
            Facet::Checks => (0..)
                .zip(CHECKS)
                .map(|(at, (v, w))| {
                    line(at, w, scope.passing == v, scoped(scope, |s| s.passing = v))
                })
                .collect(),
            Facet::Project => self.project_rows(page),
            Facet::Author | Facet::Assignee => self.person_rows(page, facet),
            Facet::Labels => label_rows(page, c),
        }
    }

    fn project_rows(&self, page: &Page) -> Vec<El> {
        let c = self.data.colors;
        let scope = &page.scope;
        let mut rows = vec![choice(
            "forge-choice-all",
            "All projects",
            scope.project.is_none(),
            c,
            scoped(scope, |s| s.project = None),
        )];
        let mut seen = std::collections::BTreeSet::new();
        let sources = page.board.iter().flat_map(|b| &b.sources);
        for source in sources.filter(|s| seen.insert(s.project)).take(200) {
            rows.push(
                choice(
                    format!("forge-choice-{}", source.project),
                    source.name.clone(),
                    scope.project == Some(source.project),
                    c,
                    scoped(scope, |s| s.project = Some(source.project)),
                )
                .help(source.repo.clone()),
            );
        }
        rows
    }

    /// The people in the rows on screen, and whoever is typed.
    fn person_rows(&self, page: &Page, facet: Facet) -> Vec<El> {
        let c = self.data.colors;
        let scope = &page.scope;
        let author = facet == Facet::Author;
        let held = if author {
            &scope.author
        } else {
            &scope.assignee
        };
        let pick = |name: Option<String>| {
            scoped(scope, |s| {
                if author {
                    s.author = name;
                } else {
                    s.assignee = name;
                }
            })
        };
        let words = page.find.text.trim().to_lowercase();
        let people = people(page, author);
        let mut rows = vec![choice(
            "forge-choice-anyone",
            "Anyone",
            held.is_none(),
            c,
            pick(None),
        )];
        for (key, person) in people.iter().filter(|(k, _)| k.contains(&words)).take(100) {
            let name = if person.bot {
                format!("app/{}", person.login)
            } else {
                person.login.clone()
            };
            rows.push(choice(
                format!("forge-choice-{key}"),
                (self.face(Some(person), 16.), person.login.clone()),
                held.as_deref() == Some(name.as_str()),
                c,
                pick(Some(name)),
            ));
        }
        if !words.is_empty() && !people.contains_key(&words) {
            let typed = page.find.text.trim().to_owned();
            rows.push(choice(
                "forge-choice-typed",
                format!("Only {typed}"),
                false,
                c,
                pick(Some(typed)),
            ));
        }
        rows
    }

    pub(super) fn views_menu(&self, page: &Page) -> El {
        let c = self.data.colors;
        let mut menu = self
            .drop("forge-views", 280., c)
            .child(heading("Saved views", c));
        if page.views.is_empty() {
            menu = menu.child(
                quiet(
                    "Save the current search, sort and filters to come back to them.",
                    c,
                )
                .wrap()
                .px(8.)
                .pb(8.),
            );
        }
        menu = menu.children(page.views.iter().take(50).map(|v| view_row(page, v, c)));
        let name = text_input(&page.name, LABEL)
            .key("forge-view-name")
            .label("View name")
            .placeholder("Name this view", c.muted)
            .single_line()
            .color(c.text)
            .grow(1.)
            .shrink()
            .min_w(0.)
            .on_edit(|s: &mut Self| &mut s.desk_mut().name)
            .on_submit(|s: &mut Self, tx| s.act(act(Input::SaveView), tx));
        menu.child(divide(c)).child(
            row()
                .h(32.)
                .px(8.)
                .gap(6.)
                .center_y()
                .child(name)
                .child(ghost("forge-save-view", "Save", c, Input::SaveView)),
        )
    }

    pub(super) fn checkout_menu(&self) -> El {
        let c = self.data.colors;
        let line = |key: &str, title: &'static str, detail: &'static str, apart| {
            button(key, title, c, act(Input::Checkout(apart)))
                .h(54.)
                .px(8.)
                .child(
                    col()
                        .gap(2.)
                        .shrink()
                        .min_w(0.)
                        .child(text(title).font(LABEL).color(c.text))
                        .child(text(detail).font(CAPTION).color(c.muted).wrap()),
                )
        };
        self.drop("forge-checkout", 330., c)
            .child(line(
                "forge-worktree",
                "In a separate worktree",
                "Its own folder and thread. Nothing you have open moves.",
                true,
            ))
            .child(line(
                "forge-switch",
                "In this repository",
                "Switches the branch you are working in.",
                false,
            ))
    }

    pub(super) fn state_menu(&self, page: &Page) -> Option<El> {
        let c = self.data.colors;
        let report = page.open.as_ref()?.report.as_ref()?;
        let menu = self.drop("forge-state", 210., c);
        let line = |key: &str, words, (mark, tone): (_, super::marks::Tone), press| {
            let mark = draw(mark, 14., tone.color(c));
            choice(key, (mark, words), false, c, Input::Press(press))
        };
        if !report.open() {
            return Some(menu.child(line(
                "forge-state-open",
                "Open",
                phase(Kind::Issue, Phase::Open),
                Press::Reopen,
            )));
        }
        Some(
            menu.child(line(
                "forge-state-done",
                "Closed as completed",
                phase(Kind::Issue, Phase::Completed),
                Press::CloseAs(true),
            ))
            .child(line(
                "forge-state-dropped",
                "Closed as not planned",
                phase(Kind::Issue, Phase::Dropped),
                Press::CloseAs(false),
            )),
        )
    }

    pub(super) fn more_menu(&self, page: &Page) -> Option<El> {
        let c = self.data.colors;
        let open = page.open.as_ref()?;
        let report = open.report.as_ref()?;
        let item = &report.item;
        let mut menu = self.drop("forge-more-actions", 240., c);
        if self.active.target.thread.is_some() {
            let linked = self.linked(&item.url);
            menu = menu.child(choice(
                "forge-link",
                (
                    Icon::Link.draw(15., c.muted),
                    if linked {
                        "Unlink from this thread"
                    } else {
                        "Link to this thread"
                    },
                ),
                false,
                c,
                Input::Link(!linked),
            ));
        }
        menu = threads(menu, report, c);
        menu = self.merge_rows(menu, page, report);
        menu = menu
            .child(divide(c))
            .child(choice(
                "forge-outside",
                (draw(&OUTSIDE, 15., c.muted), "Open on GitHub"),
                false,
                c,
                Input::Browse(item.url.clone()),
            ))
            .child(choice(
                "forge-copy-link",
                (Icon::Copy.draw(15., c.muted), "Copy link"),
                false,
                c,
                Input::Copy(item.url.clone(), "Link copied"),
            ))
            .child(choice(
                "forge-copy-number",
                (Icon::Copy.draw(15., c.muted), "Copy PR number"),
                false,
                c,
                Input::Copy(format!("#{}", item.number), "Number copied"),
            ));
        Some(closing(menu, open.confirm.as_ref(), report, c))
    }

    /// The issue or pull request is linked to the thread that is open.
    pub fn linked(&self, url: &str) -> bool {
        self.forge.linked.as_ref().is_some_and(|(thread, links)| {
            Some(*thread) == self.active.target.thread
                && links.iter().any(|held| held.eq_ignore_ascii_case(url))
        })
    }

    fn merge_rows(&self, mut menu: El, page: &Page, report: &Report) -> El {
        let c = self.data.colors;
        let Some(open) = &page.open else { return menu };
        if !report.open() {
            return menu;
        }
        menu = menu.child(divide(c));
        if report.access.author || report.access.merge {
            let (words, press) = if report.draft() {
                ("Ready for review", Press::Ready)
            } else {
                ("Convert to draft", Press::ToDraft)
            };
            let mark = draw(phase(Kind::Pull, Phase::Draft).0, 15., c.muted);
            menu = menu.child(choice(
                "forge-draft",
                (mark, words),
                false,
                c,
                Input::Press(press),
            ));
        }
        if report.armed.is_some() && report.access.disarm {
            let mark = draw(&SLASH, 15., c.muted);
            let input = Input::Press(Press::Disarm);
            menu = menu.child(choice(
                "forge-disarm",
                (mark, "Disable auto-merge"),
                false,
                c,
                input,
            ));
        }
        if !report.access.merge || report.methods.len() < 2 {
            return menu;
        }
        menu = menu.child(heading("Merge method", c));
        for method in &report.methods {
            menu = menu.child(choice(
                format!("forge-method-{method:?}"),
                method_name(*method),
                open.chosen_method() == Some(*method),
                c,
                Input::Method(*method),
            ));
        }
        menu
    }
}

pub fn method_name(method: Method) -> &'static str {
    match method {
        Method::Merge => "Create a merge commit",
        Method::Squash => "Squash and merge",
        Method::Rebase => "Rebase and merge",
    }
}

fn threads(menu: El, report: &Report, c: Colors) -> El {
    let menu = menu
        .child(choice(
            "forge-question",
            (draw(&ASK, 15., c.muted), "Ask a question"),
            false,
            c,
            Input::Start(Ask::Question),
        ))
        .child(choice(
            "forge-explain",
            (draw(&FILES, 15., c.muted), "Explain this PR"),
            false,
            c,
            Input::Start(Ask::Explain),
        ));
    if !report.open() {
        return menu;
    }
    menu.child(choice(
        "forge-findings",
        (draw(&HAMMER, 15., c.muted), "Fix findings in a thread"),
        false,
        c,
        Input::Start(Ask::Findings),
    ))
}

/// Closing, reopening, reverting and deleting the branch.
fn closing(menu: El, confirm: Option<&Press>, report: &Report, c: Colors) -> El {
    let item: &Item = &report.item;
    let mut rows: Vec<El> = Vec::new();
    let mut add = |key: &str, words: &str, sure: &str, press: Press, mark: El| {
        rows.push(if confirm == Some(&press) {
            danger(key, sure, c, Input::Press(press)).h(30.).w_full()
        } else {
            choice(key, (mark, words), false, c, Input::Press(press))
        });
    };
    if report.open() && report.access.close {
        let mark = draw(&SHUT, 15., c.muted);
        add(
            "forge-close",
            "Close pull request",
            "Confirm close?",
            Press::Close,
            mark,
        );
    }
    if item.phase == Phase::Closed && report.access.reopen {
        let mark = draw(&PASS, 15., c.muted);
        add(
            "forge-reopen",
            "Reopen pull request",
            "",
            Press::Reopen,
            mark,
        );
    }
    if item.phase == Phase::Merged {
        let mark = Icon::UndoEdit.draw(15., c.muted);
        add(
            "forge-revert",
            "Revert changes",
            "Confirm revert?",
            Press::Revert,
            mark,
        );
    }
    if !report.open() && report.branch.is_some() && report.access.delete_branch && !report.fork {
        let mark = Icon::Trash.draw(15., c.muted);
        let sure = format!("Delete {}?", item.head);
        add(
            "forge-delete-branch",
            "Delete branch",
            &sure,
            Press::DeleteBranch,
            mark,
        );
    }
    if rows.is_empty() {
        menu
    } else {
        menu.child(divide(c)).children(rows)
    }
}

/// The authors or assignees of the rows on screen, by lowercase login.
fn people(page: &Page, author: bool) -> BTreeMap<String, &Person> {
    let mut found = BTreeMap::new();
    for item in page.board.iter().flat_map(|b| &b.rows) {
        let shown = if author {
            item.author.as_slice()
        } else {
            item.assignees.as_slice()
        };
        for person in shown {
            found.insert(person.login.to_lowercase(), person);
        }
    }
    found
}

fn view_row(page: &Page, view: &SavedPage, c: Colors) -> El {
    let open = choice(
        format!("forge-view-{}", view.id),
        view.name.clone(),
        view.scope == page.asked(),
        c,
        Input::UseView(view.id),
    );
    let remove = small(
        format!("forge-unview-{}", view.id),
        "Delete saved view",
        Icon::Trash,
        c,
        act(Input::DropView(view.id)),
    );
    row()
        .hover_group()
        .center_y()
        .child(open.grow(1.).shrink().min_w(0.))
        .child(remove.group_opacity(0.4, 1.))
}

/// The chosen labels and those of the rows on screen, by lowercase name.
fn labels(page: &Page) -> BTreeMap<String, Label> {
    let scope = &page.scope;
    let mut known: BTreeMap<String, Label> = scope
        .labels
        .iter()
        .map(|name| {
            (
                name.to_lowercase(),
                Label {
                    name: name.clone(),
                    color: None,
                },
            )
        })
        .collect();
    for label in page
        .board
        .iter()
        .flat_map(|b| &b.rows)
        .flat_map(|r| &r.labels)
    {
        known.insert(label.name.to_lowercase(), label.clone());
    }
    known
}

/// The labels to filter by. Several can be on.
fn label_rows(page: &Page, c: Colors) -> Vec<El> {
    let scope = &page.scope;
    let words = page.find.text.trim().to_lowercase();
    let known = labels(page);
    let mut rows = vec![choice(
        "forge-choice-any",
        "Any",
        scope.labels.is_empty(),
        c,
        scoped(scope, |s| s.labels.clear()),
    )];
    for (key, label) in known.iter().filter(|(k, _)| k.contains(&words)).take(100) {
        let on = scope
            .labels
            .iter()
            .any(|l| l.eq_ignore_ascii_case(&label.name));
        let dot = rune::el()
            .w(8.)
            .h(8.)
            .radius(4.)
            .fill(label.color.map_or(c.muted, rune::Color::srgb));
        rows.push(choice(
            format!("forge-choice-{key}"),
            (dot, label.name.clone()),
            on,
            c,
            scoped(scope, |s| {
                if on {
                    s.labels.retain(|l| !l.eq_ignore_ascii_case(&label.name));
                } else {
                    s.labels.push(label.name.clone());
                }
            }),
        ));
    }
    if !words.is_empty() && !known.contains_key(&words) {
        let typed = page.find.text.trim().to_owned();
        let label = format!("Only {typed}");
        let input = scoped(scope, |s| s.labels.push(typed));
        rows.push(choice("forge-choice-typed", label, false, c, input));
    }
    rows
}

/// A branch name, whole in its tooltip.
pub fn branch(name: &str, c: Colors) -> El {
    text(name.to_owned())
        .font(MONO)
        .color(c.muted)
        .min_w(0.)
        .shrink()
        .truncate()
        .help(name.to_owned())
}
