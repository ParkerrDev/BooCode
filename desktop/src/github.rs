mod compose;
mod links;
mod views;
use crate::{
    Action as AppAction, Panel, Studio,
    controls::{BODY, CAPTION, CODE, Icon, LABEL, TITLE, button, named, scroll, small},
    worker::{Change, Event},
};
use compose::Form;
use omarchycode::{
    Target,
    github::{Entry, Filter, Listing, Page, Query, Section, State},
};
use rune::{El, Tx, col, el, row, text};
pub use views::{ViewAction, ViewReply};

#[derive(Clone, Copy)]
pub enum Action {
    Load(Query),
    View(ViewAction),
    Attach,
    Checkout,
    Compose(Form),
    Publish,
    Link,
    Items,
    SaveItem,
    OpenItem(usize),
    RemoveItem(usize),
    ToggleWatch(usize),
}

#[derive(Default)]
pub struct Browser {
    form: Option<Form>,
    items: Option<Vec<omarchycode::github::LinkedItem>>,
    selected: Option<String>,
    ticket: u64,
    list: Query,
    filter: Filter,
    editor: Option<views::Editor>,
    query: Query,
    repo: Option<String>,
    result: Option<Result<Page, String>>,
}

pub struct Response {
    ticket: u64,
    target: Target,
    folder: Option<String>,
    result: Result<Page, String>,
}

impl Studio {
    pub fn open_github(&mut self) {
        self.github = Browser {
            ticket: self.github.ticket,
            ..Browser::default()
        };
        self.load_github(Query::default());
    }

    fn load_github(&mut self, query: Query) {
        let target = self.active.target;
        let folder = self.folder().map(str::to_owned);
        let repo = self.github.repo.clone();
        let selected = self.github.selected.clone();
        let ticket = self.github.ticket.saturating_add(1);
        self.github.ticket = ticket;
        self.github.query = query;
        if query.list() {
            self.github.list = query;
        }
        let filter = if query.list() {
            self.github.filter.clone()
        } else {
            Filter::default()
        };
        self.github.result = None;
        if let Some(worker) = &self.worker {
            let work = worker.task(move |store| {
                let result = if let (Some(thread), Some(url)) = (target.thread, selected) {
                    store.github_linked(thread, &url, Some(query))
                } else {
                    store.github_filtered(
                        target.project,
                        folder.as_deref(),
                        &Listing { query, filter },
                        repo.as_deref(),
                    )
                }
                .map_err(|e| e.to_string());
                Event::Github(Box::new(Response {
                    ticket,
                    target,
                    folder,
                    result,
                }))
            });
            if let Err(e) = work {
                self.github.result = Some(Err(e.to_string()));
            }
        }
    }

    pub fn github_result(&mut self, response: Response) {
        if self.panel != Some(Panel::Github) || response.ticket != self.github.ticket {
            return;
        }
        if self.active.target != response.target || self.folder() != response.folder.as_deref() {
            self.github.result = Some(Err("Folder changed. Reopen GitHub.".into()));
            return;
        }
        if let Ok(page) = &response.result {
            self.github.repo = Some(page.repo.clone());
        }
        self.github.result = Some(response.result);
    }

    pub fn github_action(&mut self, action: Action, tx: &mut Tx) {
        if self.panel == Some(Panel::Github)
            && let Action::View(input) = action
        {
            return self.view_action(input, tx);
        }
        if self.panel != Some(Panel::Github)
            || self.item_action(action)
            || self.github.result.is_none()
        {
            return;
        }
        if let Action::Compose(form) = action {
            self.compose_github(form, tx);
            return;
        }
        if matches!(action, Action::Publish) {
            self.post_github();
            return;
        }
        if let Action::Load(query) = action {
            if query.list() && query.section != self.github.list.section {
                self.github.filter = Filter::default();
            }
            self.load_github(query);
            return;
        }
        let Some(Ok(page)) = &self.github.result else {
            return;
        };
        let pr = self.github.list.section == Section::Pulls;
        let n = page.query.number;
        if n == 0 {
            return;
        }
        if matches!(action, Action::Checkout) {
            if let Some(pull) = page.pull() {
                self.write(Change::Checkout(
                    self.active.target.project,
                    self.folder().map(str::to_owned),
                    Box::new(pull),
                ));
            }
        } else if matches!(action, Action::Link) {
            if pr && let Some(id) = self.active.target.thread {
                self.write(Change::LinkPull(id, page.repo.clone(), n));
            }
        } else {
            let path = if pr { "pull" } else { "issues" };
            self.act(
                AppAction::Fill(format!(" https://github.com/{}/{path}/{n} ", page.repo)),
                tx,
            );
        }
    }

    pub fn github_view(&self) -> El {
        let c = self.data.colors;
        let q = self.github.query;
        if let Some(editor) = &self.github.editor {
            return self.views_editor(editor);
        }
        if let Some(form) = self.github.form {
            return self.github_form(form);
        }
        if let Some(items) = &self.github.items {
            return self.linked_items(items);
        }
        let mut content = col()
            .gap(12.)
            .grow(1.)
            .min_h(0.)
            .child(self.github_header(q));
        if q.list() && self.github.result.is_some() {
            content = content.child(self.github_tabs(q)).child(self.search_bar());
        }
        match &self.github.result {
            None => content.child(text("Reading GitHub…").font(BODY).color(c.muted)),
            Some(Err(reason)) => {
                content.child(text(reason.clone()).font(BODY).color(c.error).wrap())
            }
            Some(Ok(page)) => {
                if !q.list() {
                    content = content.child(self.github_tabs(q));
                }
                let mut items = scroll(format!("gh-page-{q:?}")).gap(14.);
                if let Some(label) = page.match_label() {
                    items = items.child(
                        text(label)
                            .font(CAPTION)
                            .color(if page.incomplete { c.error } else { c.muted })
                            .wrap(),
                    );
                }
                if page.entries.is_empty() {
                    items = items.child(text("No items on this page.").font(BODY).color(c.muted));
                }
                for entry in page.entries.iter().take(20) {
                    items = items.child(self.github_entry(q, entry));
                }
                content.child(items).child(self.github_footer(page))
            }
        }
    }

    fn github_header(&self, q: Query) -> El {
        let c = self.data.colors;
        let repo = self.github.repo.as_deref().unwrap_or("Selected project");
        let mut header = row().center_y().gap(8.);
        if !q.list() {
            header = header
                .child(small(
                    "gh-back",
                    "Back to list",
                    Icon::Back,
                    c,
                    if self.github.selected.is_some() {
                        AppAction::Github(Action::Items)
                    } else {
                        load(self.github.list)
                    },
                ))
                .child(text(format!("#{}", q.number)).font(TITLE).color(c.signal));
        }
        header = header
            .child(
                text(repo.to_owned())
                    .font(TITLE)
                    .color(c.text)
                    .shrink()
                    .truncate(),
            )
            .child(el().grow(1.));
        if self.active.target.thread.is_some() {
            header = header.child(
                button(
                    "gh-links",
                    "Linked items",
                    c,
                    AppAction::Github(Action::Items),
                )
                .child(text("Linked items").font(LABEL).color(c.text)),
            );
        }
        header = header.child(small(
            "gh-reload",
            "Refresh GitHub",
            Icon::Refresh,
            c,
            load(q),
        ));
        header
    }

    fn github_tabs(&self, q: Query) -> El {
        let mut tabs = row().gap(4.).flex_wrap();
        let sections: &[_] = if q.list() {
            &[
                (Section::Pulls, "Pull requests"),
                (Section::Issues, "Issues"),
            ]
        } else if self.github.list.section == Section::Pulls {
            &[
                (Section::Pr, "Overview"),
                (Section::Files, "Files"),
                (Section::Checks, "Checks"),
                (Section::Reviews, "Reviews"),
                (Section::Inline, "Inline"),
                (Section::Comments, "Comments"),
                (Section::Commits, "Commits"),
            ]
        } else {
            &[
                (Section::Issue, "Overview"),
                (Section::Comments, "Comments"),
            ]
        };
        for &(section, label) in sections {
            tabs = tabs.child(self.github_tab(
                label,
                section == q.section,
                Query {
                    section,
                    page: 1,
                    ..q
                },
            ));
        }
        if q.list() {
            tabs = tabs.child(el().grow(1.));
            for (state, label) in [
                (State::Open, "Open"),
                (State::Closed, "Closed"),
                (State::All, "All"),
            ] {
                tabs = tabs.child(self.github_tab(
                    label,
                    state == q.state,
                    Query {
                        state,
                        page: 1,
                        ..q
                    },
                ));
            }
        }
        tabs
    }

    fn github_tab(&self, label: &'static str, selected: bool, q: Query) -> El {
        let c = self.data.colors;
        let tab = button(format!("gh-{label}"), label, c, load(q));
        let tab = if selected { tab.fill(c.tint) } else { tab };
        tab.child(
            text(label)
                .font(LABEL)
                .color(if selected { c.signal } else { c.muted }),
        )
    }

    fn github_entry(&self, q: Query, entry: &Entry) -> El {
        let c = self.data.colors;
        if q.list()
            && let Some(number) = entry.number
        {
            let section = if q.section == Section::Pulls {
                Section::Pr
            } else {
                Section::Issue
            };
            let label = format!("#{number}  {}", entry.title);
            let title = text(label.clone()).font(TITLE).color(c.text).truncate();
            return button(
                format!("gh-item-{number}"),
                label,
                c,
                load(Query {
                    section,
                    number,
                    page: 1,
                    ..q
                }),
            )
            .h(54.)
            .w_full()
            .child(
                col().shrink().gap(4.).child(title).child(
                    text(entry.detail.clone())
                        .font(CAPTION)
                        .color(c.muted)
                        .truncate(),
                ),
            );
        }
        self.github_detail(q, entry)
    }

    fn github_detail(&self, q: Query, entry: &Entry) -> El {
        let c = self.data.colors;
        let mut item = col()
            .gap(5.)
            .child(
                text(entry.title.clone())
                    .font(TITLE)
                    .color(c.text)
                    .wrap_anywhere()
                    .selectable(true),
            )
            .child(
                text(entry.detail.clone())
                    .font(LABEL)
                    .color(c.muted)
                    .wrap_anywhere()
                    .selectable(true),
            );
        if let Some(head) = &entry.head {
            item = item.child(
                text(head.clone())
                    .font(CODE)
                    .color(c.muted)
                    .selectable(true)
                    .wrap_anywhere(),
            );
        }
        if let Some(body) = &entry.body {
            let style = if q.section == Section::Files {
                CODE
            } else {
                BODY
            };
            item = item.child(
                text(body.clone())
                    .font(style)
                    .color(c.text)
                    .wrap_anywhere()
                    .selectable(true),
            );
        }
        item
    }

    fn github_footer(&self, page: &Page) -> El {
        let c = self.data.colors;
        let q = page.query;
        let mut footer = if self.github.selected.is_some() {
            row().gap(6.).center_y().flex_wrap()
        } else {
            self.github_actions(q)
        };
        if !q.list() {
            footer = footer.child(named(
                "gh-attach",
                "Insert link",
                Icon::Add,
                c,
                AppAction::Github(Action::Attach),
            ));
            if self.active.target.thread.is_some() && self.github.selected.is_none() {
                footer = footer.child(
                    button(
                        "gh-save-link",
                        "Link to thread",
                        c,
                        AppAction::Github(Action::SaveItem),
                    )
                    .child(text("Link to thread").font(LABEL).color(c.text)),
                );
            }
            if page.pull().is_some() && self.github.selected.is_none() {
                footer = footer.child(named(
                    "gh-worktree",
                    "Create worktree",
                    Icon::Branch,
                    c,
                    AppAction::Github(Action::Checkout),
                ));
            }
            if self.github.list.section == Section::Pulls && self.active.target.thread.is_some() {
                footer = footer.child(
                    button(
                        "gh-link",
                        "Route CI to thread",
                        c,
                        AppAction::Github(Action::Link),
                    )
                    .help("Requires an enabled Actions subscription for this repository")
                    .child(text("Route CI to thread").font(LABEL).color(c.text)),
                );
            }
        }
        self.github_pages(footer, page)
    }

    fn github_pages(&self, footer: El, page: &Page) -> El {
        let c = self.data.colors;
        let q = page.query;
        let mut footer = footer.child(el().grow(1.));
        if q.page > 1 {
            footer = footer.child(self.github_tab(
                "Previous",
                false,
                Query {
                    page: q.page.saturating_sub(1),
                    ..q
                },
            ));
        }
        if q.page > 1 || page.more {
            footer = footer.child(
                text(format!("Page {}", q.page))
                    .font(CAPTION)
                    .color(c.muted),
            );
        }
        if page.more && q.page < 10000 {
            footer = footer.child(self.github_tab(
                "Next",
                false,
                Query {
                    page: q.page.saturating_add(1),
                    ..q
                },
            ));
        }
        footer
    }
}

fn load(query: Query) -> AppAction {
    AppAction::Github(Action::Load(query))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::click;
    use anyhow::Result;

    pub(super) fn response(studio: &Studio) -> Response {
        let q = studio.github.query;
        let page = Page {
            repo: "fixture/repo".into(),
            query: q,
            more: false,
            matches: None,
            incomplete: false,
            entries: vec![Entry {
                number: Some(32),
                title: "A change".into(),
                detail: "open".into(),
                status: Some("open".into()),
                head: Some("a".repeat(40)),
                body: Some("Do not paste this into the prompt.".into()),
            }],
        };
        Response {
            ticket: studio.github.ticket,
            target: studio.active.target,
            folder: None,
            result: Ok(page),
        }
    }

    #[test]
    fn insert_only_the_link_after_drilling_into_a_pull_request() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut rt = crate::tests::workspace(&dir, 1)?;
        rt.paste("Look at");
        rt.frame(0.);
        rt.update(|s, tx| s.show(crate::Panel::Github, tx));
        let stale = response(&rt.state);
        rt.update(|s, _| s.github_result(response(s)));
        rt.frame(0.);
        click(&mut rt, "gh-Closed")?;
        rt.update(|s, _| s.github_result(stale));
        assert!(rt.state.github.result.is_none());
        rt.update(|s, _| s.github_result(response(s)));
        rt.frame(0.);
        click(&mut rt, "gh-item-32")?;
        assert_eq!(rt.state.github.query.section, Section::Pr);
        assert_eq!(rt.state.github.query.number, 32);
        rt.update(|s, _| s.github_result(response(s)));
        rt.frame(0.);
        click(&mut rt, "gh-Checks")?;
        assert_eq!(rt.state.github.query.section, Section::Checks);
        rt.update(|s, _| s.github_result(response(s)));
        rt.frame(0.);
        click(&mut rt, "gh-back")?;
        assert_eq!(rt.state.github.query.state, State::Closed);
        rt.update(|s, _| s.github_result(response(s)));
        rt.frame(0.);
        click(&mut rt, "gh-item-32")?;
        rt.update(|s, _| s.github_result(response(s)));
        rt.frame(0.);
        click(&mut rt, "gh-attach")?;
        assert!(rt.state.panel.is_none());
        assert_eq!(
            rt.state.active.draft.text,
            "Look at https://github.com/fixture/repo/pull/32 "
        );
        assert!(rt.state.jobs.is_empty());
        Ok(())
    }
}
