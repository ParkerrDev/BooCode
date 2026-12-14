use super::{
    Action, AppAction, BODY, CAPTION, El, Event, Filter, Icon, LABEL, Listing, Panel, Section,
    State, Studio, TITLE, Target, Tx, button, col, named, row, scroll, small, text,
};
use crate::controls::primary;
use omarchycode::github::{SavedView, Sort, ViewChange, ViewList};
use rune::{TextEdit, el};

#[derive(Clone, Copy)]
pub enum ViewAction {
    Open,
    Clear,
    Keep,
    Sort(Sort),
    State(State),
    Toggle(&'static str),
    Save,
    Update,
    Apply,
    Use(i64),
    Edit(i64),
    Remove(i64),
    Reload,
}

fn action(input: ViewAction) -> AppAction {
    AppAction::Github(Action::View(input))
}

#[derive(Default)]
pub(super) struct Editor {
    listing: Listing,
    views: Vec<SavedView>,
    editing: Option<(i64, i64)>,
    deleting: Option<i64>,
    pending: bool,
    error: Option<String>,
}

pub struct ViewReply {
    ticket: u64,
    target: Target,
    folder: Option<String>,
    result: Result<ViewList, String>,
    saved: Option<String>,
}

impl Studio {
    pub(super) fn view_action(&mut self, input: ViewAction, tx: &mut Tx) {
        use ViewAction as A;
        if !self.github.query.list() || self.github.result.is_none() {
            return;
        }
        if matches!(input, A::Open | A::Clear) {
            return self.start_views(matches!(input, A::Clear), tx);
        }
        let Some(e) = &mut self.github.editor else {
            return;
        };
        if e.pending {
            return;
        }
        e.error = None;
        let deleting = e.deleting.take();
        match input {
            A::Open | A::Clear | A::Keep => (),
            A::Apply => self.apply_view(),
            A::Save | A::Update => self.save_view(matches!(input, A::Update)),
            A::State(state) => e.listing.query.state = state,
            A::Sort(sort) => e.listing.filter.sort = sort,
            A::Toggle(term) => {
                match Filter::toggle(&self.field.text, term) {
                    Ok(value) => self.field = TextEdit::new(value),
                    Err(error) => e.error = Some(error.to_string()),
                }
                tx.focus("field", false);
            }
            A::Reload => self.view_task(ViewChange::List),
            A::Use(id) | A::Edit(id) | A::Remove(id) => {
                let Some(v) = e.views.iter().find(|v| v.id == id) else {
                    return;
                };
                if matches!(input, A::Remove(_)) {
                    if deleting == Some(id) {
                        let op = ViewChange::Remove(id, v.revision);
                        self.view_task(op);
                    } else {
                        e.deleting = Some(id);
                    }
                    return;
                }
                e.editing = Some((id, v.revision));
                e.listing = v.listing.clone();
                self.field = TextEdit::new(v.listing.filter.text.clone());
                self.name = TextEdit::new(v.name.clone());
                if matches!(input, A::Use(_)) {
                    self.apply_view();
                } else {
                    tx.focus("field", false);
                }
            }
        }
    }

    fn start_views(&mut self, clear: bool, tx: &mut Tx) {
        if self.github_composing() {
            return;
        }
        let mut query = self.github.list;
        query.page = 1;
        if clear {
            self.github.filter = Filter::default();
            self.load_github(query);
            return;
        }
        self.cancel_github();
        let filter = self.github.filter.clone();
        self.field = TextEdit::new(filter.text.clone());
        self.github.editor = Some(Editor {
            listing: Listing { query, filter },
            ..Editor::default()
        });
        self.view_task(ViewChange::List);
        tx.focus("field", false);
    }

    pub fn apply_view(&mut self) {
        let Some(e) = &mut self.github.editor else {
            return;
        };
        if e.pending {
            return;
        }
        e.listing.filter.text = self.field.text.trim().into();
        if let Err(error) = e.listing.validate() {
            e.error = Some(error.to_string());
            return;
        }
        self.github.filter = e.listing.filter.clone();
        let query = e.listing.query;
        self.cancel_github();
        self.load_github(query);
    }

    fn save_view(&mut self, update: bool) {
        let Some(e) = &mut self.github.editor else {
            return;
        };
        let name = self.name.text.trim().to_owned();
        e.listing.filter.text = self.field.text.trim().into();
        let list = e.listing.clone();
        let op = if update {
            let Some((id, rev)) = e.editing else { return };
            ViewChange::Update(id, rev, name, list)
        } else {
            ViewChange::Save(name, list)
        };
        self.view_task(op);
    }

    fn view_task(&mut self, op: ViewChange) {
        let target = self.active.target;
        let folder = self.folder().map(str::to_owned);
        let repo = self.github.repo.clone();
        let Some(e) = &mut self.github.editor else {
            return;
        };
        let Some(worker) = &self.worker else {
            e.error = Some("Saved views need a local workspace.".into());
            return;
        };
        self.github.ticket = self.github.ticket.saturating_add(1);
        let ticket = self.github.ticket;
        e.pending = true;
        let saved = match &op {
            ViewChange::Save(name, _) | ViewChange::Update(_, _, name, _) => Some(name.clone()),
            _ => None,
        };
        let task = worker.task(move |store| {
            let result = store
                .github_views(target.project, folder.as_deref(), repo.as_deref(), &op)
                .map_err(|e| e.to_string());
            Event::GithubViews(Box::new(ViewReply {
                ticket,
                target,
                folder,
                result,
                saved,
            }))
        });
        if let Err(error) = task {
            e.pending = false;
            e.error = Some(error.to_string());
        }
    }

    pub fn view_reply(&mut self, response: ViewReply) {
        if self.github.ticket != response.ticket || self.panel != Some(Panel::Github) {
            return;
        }
        if self.active.target != response.target || self.folder() != response.folder.as_deref() {
            self.cancel_github();
            self.github.result = Some(Err("Folder changed. Reopen GitHub.".into()));
            return;
        }
        let Some(e) = &mut self.github.editor else {
            return;
        };
        e.pending = false;
        match response.result {
            Err(error) => e.error = Some(error),
            Ok(list) => {
                self.github.repo = Some(list.repo);
                e.views = list.views;
                e.editing = e
                    .views
                    .iter()
                    .find(|v| Some(&v.name) == response.saved.as_ref())
                    .map(|v| (v.id, v.revision));
                if let Some(name) = response.saved {
                    self.name = TextEdit::new(name);
                } else {
                    self.name.clear();
                }
            }
        }
    }
}

const SORTS: [(Sort, &str); 6] = [
    (Sort::Default, "Default"),
    (Sort::Updated, "Updated"),
    (Sort::Newest, "Newest"),
    (Sort::Oldest, "Oldest"),
    (Sort::Comments, "Most comments"),
    (Sort::Quietest, "Fewest comments"),
];

fn description(list: &Listing) -> String {
    let kind = if list.query.section == Section::Pulls {
        "Pull requests"
    } else {
        "Issues"
    };
    let mut label = format!("{kind} · {:?}", list.query.state);
    if list.filter.sort != Sort::Default
        && let Some((_, sort)) = SORTS.iter().find(|(s, _)| *s == list.filter.sort)
    {
        label.push_str(" · ");
        label.push_str(sort);
    }
    if !list.filter.text.is_empty() {
        label.push_str(" · ");
        label.push_str(&list.filter.text);
    }
    label
}

impl Studio {
    pub(super) fn search_bar(&self) -> El {
        let c = self.data.colors;
        let mut bar = row().center_y().gap(8.).child(named(
            "gh-views",
            "Search & views",
            Icon::Search,
            c,
            action(ViewAction::Open),
        ));
        if self.github.filter != Filter::default() {
            let list = Listing {
                filter: self.github.filter.clone(),
                query: self.github.list,
            };
            bar = bar
                .child(
                    text(description(&list))
                        .font(CAPTION)
                        .color(c.muted)
                        .grow(1.)
                        .shrink()
                        .truncate(),
                )
                .child(small(
                    "gh-clear",
                    "Clear search",
                    Icon::X,
                    c,
                    action(ViewAction::Clear),
                ));
        }
        bar
    }

    fn choice(&self, key: &str, label: &str, selected: bool, input: ViewAction) -> El {
        let c = self.data.colors;
        let choice = button(format!("gh-view-{key}"), label, c, action(input));
        let choice = if selected {
            choice.fill(c.tint)
        } else {
            choice
        };
        choice.child(text(label.to_owned()).font(LABEL).color(if selected {
            c.signal
        } else {
            c.muted
        }))
    }

    fn quick_filters(&self, pulls: bool) -> El {
        let mut quick = row().gap(4.).flex_wrap();
        let shortcuts: &[_] = if pulls {
            &[
                ("My PRs", "author:@me"),
                ("Review requested", "review-requested:@me"),
                ("Drafts", "draft:true"),
                ("Failed checks", "status:failure"),
                ("Approved", "review:approved"),
            ]
        } else {
            &[
                ("My issues", "author:@me"),
                ("Assigned to me", "assignee:@me"),
                ("Mentioned", "mentions:@me"),
                ("Unassigned", "no:assignee"),
            ]
        };
        for &(label, term) in shortcuts {
            quick = quick.child(self.choice(
                term,
                label,
                Filter::selected(&self.field.text, term),
                ViewAction::Toggle(term),
            ));
        }
        quick
    }

    fn view_filters(&self, list: &Listing) -> El {
        let c = self.data.colors;
        let pulls = list.query.section == Section::Pulls;
        let mut state = row().gap(5.).center_y().flex_wrap();
        for (s, label) in [
            (State::Open, "Open"),
            (State::Closed, "Closed"),
            (State::All, "All"),
        ] {
            state =
                state.child(self.choice(label, label, list.query.state == s, ViewAction::State(s)));
        }
        let quick = self.quick_filters(pulls);
        let mut sort = row().gap(4.).flex_wrap();
        for (s, label) in SORTS {
            sort =
                sort.child(self.choice(label, label, s == list.filter.sort, ViewAction::Sort(s)));
        }
        let heading = if pulls {
            "Search pull requests"
        } else {
            "Search issues"
        };
        col()
            .gap(9.)
            .child(
                row()
                    .center_y()
                    .flex_wrap()
                    .child(text(heading).font(TITLE).color(c.text))
                    .child(el().grow(1.))
                    .child(state),
            )
            .child(
                row()
                    .center_y()
                    .gap(8.)
                    .child(self.field("Text, author:login or label:bug", false))
                    .child(primary("gh-apply", "Search", c, action(ViewAction::Apply))),
            )
            .child(quick)
            .child(text("Sort by").font(LABEL).color(c.text))
            .child(sort)
    }

    pub(super) fn views_editor(&self, e: &Editor) -> El {
        let c = self.data.colors;
        let mut fields = scroll("gh-filter-settings").gap(14.);
        let repo = self.github.repo.as_deref().unwrap_or("Selected repository");
        fields = fields.child(
            row()
                .gap(8.)
                .center_y()
                .child(small(
                    "gh-close-views",
                    "Back to results",
                    Icon::Back,
                    c,
                    AppAction::Dismiss,
                ))
                .child(
                    text(repo.to_owned())
                        .font(TITLE)
                        .color(c.text)
                        .shrink()
                        .truncate(),
                ),
        );
        if let Some(error) = &e.error {
            fields = fields.child(text(error.clone()).font(BODY).color(c.error).wrap());
        }
        fields = fields.child(self.view_filters(&e.listing));
        let heading = row()
            .center_y()
            .gap(8.)
            .child(text("Saved views").font(TITLE).color(c.text))
            .child(text("On this device").font(CAPTION).color(c.muted))
            .child(el().grow(1.))
            .child(small(
                "gh-view-reload",
                "Reload saved views",
                Icon::Refresh,
                c,
                action(ViewAction::Reload),
            ));
        fields = fields.child(heading);
        if e.pending {
            return fields.child(text("Reading saved views…").font(LABEL).color(c.muted));
        }
        fields = fields.child(self.save_row(e.editing.is_some()));
        for view in e.views.iter().take(50) {
            fields = fields.child(self.view_row(e, view));
        }
        fields
    }

    fn save_row(&self, editing: bool) -> El {
        let c = self.data.colors;
        let mut save = row()
            .gap(8.)
            .center_y()
            .child(self.field("View name", true));
        if editing {
            save = save
                .child(self.choice("copy", "Save as new", false, ViewAction::Save))
                .child(primary(
                    "gh-update",
                    "Update view",
                    c,
                    action(ViewAction::Update),
                ));
        } else {
            save = save.child(primary(
                "gh-save-view",
                "Save view",
                c,
                action(ViewAction::Save),
            ));
        }
        save
    }

    fn view_row(&self, e: &Editor, v: &SavedView) -> El {
        let c = self.data.colors;
        let id = v.id;
        let selected = e.editing.is_some_and(|(key, _)| key == id);
        let open = button(
            format!("gh-use-{id}"),
            v.name.clone(),
            c,
            action(ViewAction::Use(id)),
        )
        .h(58.)
        .min_w(0.)
        .shrink()
        .grow(1.)
        .child(
            col()
                .gap(5.)
                .grow(1.)
                .min_w(0.)
                .child(
                    text(v.name.clone())
                        .font(LABEL)
                        .color(if selected { c.signal } else { c.text })
                        .truncate(),
                )
                .child(
                    text(description(&v.listing))
                        .font(CAPTION)
                        .color(c.muted)
                        .truncate(),
                ),
        );
        let mut line = row().center_y().gap(6.).child(open);
        if e.deleting == Some(id) {
            line = line
                .child(self.choice("delete", "Confirm removal", false, ViewAction::Remove(id)))
                .child(self.choice("keep", "Keep", false, ViewAction::Keep));
        } else {
            line = line
                .child(small(
                    format!("gh-edit-{id}"),
                    "Edit saved view",
                    Icon::Edit,
                    c,
                    action(ViewAction::Edit(id)),
                ))
                .child(small(
                    format!("gh-remove-{id}"),
                    "Remove saved view",
                    Icon::X,
                    c,
                    action(ViewAction::Remove(id)),
                ));
        }
        line
    }
}

impl Studio {
    pub fn sample_views(&mut self) -> anyhow::Result<()> {
        let listing = Listing::parse(&[
            "pulls",
            "--sort",
            "updated",
            "--search",
            "review-requested:@me draft:false",
        ])?;
        let issues = Listing::parse(&[
            "issues",
            "--sort",
            "comments",
            "--search",
            "assignee:@me label:bug",
        ])?;
        self.panel = Some(Panel::Github);
        self.github.repo = Some("harbor/workspace".to_owned());
        self.field = TextEdit::new(listing.filter.text.clone());
        self.github.editor = Some(Editor {
            views: vec![
                SavedView {
                    id: 1,
                    revision: 1,
                    name: "Bugs assigned to me".into(),
                    listing: issues,
                },
                SavedView {
                    id: 2,
                    revision: 1,
                    name: "Ready for my review".into(),
                    listing: listing.clone(),
                },
            ],
            listing,
            ..Editor::default()
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        check::click,
        tests::{live_runtime, pump_until},
    };
    use anyhow::{Context, Result};
    use omarchycode::Store;

    fn ready(s: &Studio) -> bool {
        s.github.editor.as_ref().is_some_and(|e| !e.pending)
    }

    fn workspace(dir: &tempfile::TempDir) -> Result<Store> {
        let folder = dir.path().join("work");
        std::fs::create_dir(&folder)?;
        for args in [
            &["init", "-b", "master", "-q"][..],
            &["remote", "add", "origin", "https://github.com/fixture/repo"],
        ] {
            anyhow::ensure!(
                std::process::Command::new("git")
                    .current_dir(&folder)
                    .args(args)
                    .status()?
                    .success()
            );
        }
        let store = Store::at(dir.path().join("data"))?;
        std::fs::write(
            store.directory().join("providers.json"),
            r#"[{"name":"Echo","command":"cat"}]"#,
        )?;
        let p = store.project("Work", &[folder.display().to_string()])?;
        let thread = store.thread(p, "Echo", None)?;
        store.save_layout(&[thread])?;
        Ok(store)
    }

    #[test]
    fn edit_saved_views_in_rune_and_confirm_removal_offline() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = workspace(&dir)?;
        let mut rt = live_runtime(&store);
        rt.update(|s, tx| {
            s.panel = Some(Panel::Github);
            s.github_result(super::super::tests::response(s));
            s.active.draft = TextEdit::new("Unsent task");
            tx.settle();
        });
        rt.frame(0.);
        let project = rt.state.active.target.project;
        let saved = || store.github_views(project, None, None, &ViewChange::List);
        click(&mut rt, "gh-views")?;
        pump_until(&mut rt, ready)?;
        click(&mut rt, "gh-view-review-requested:@me")?;
        click(&mut rt, "gh-view-Updated")?;
        click(&mut rt, "name")?;
        rt.paste("To review");
        rt.frame(0.);
        click(&mut rt, "gh-save-view")?;
        pump_until(&mut rt, ready)?;
        let list = saved()?;
        let row = list.views.first().context("Missing saved view")?;
        assert_eq!(row.listing.filter.text, "review-requested:@me");
        assert_eq!(row.listing.filter.sort, Sort::Updated);
        assert_eq!(row.name, "To review");
        click(&mut rt, "gh-close-views")?;
        click(&mut rt, "gh-views")?;
        pump_until(&mut rt, ready)?;
        click(&mut rt, "gh-edit-1")?;
        click(&mut rt, "gh-view-Closed")?;
        click(&mut rt, "gh-update")?;
        pump_until(&mut rt, ready)?;
        let list = saved()?;
        let row = list.views.first().context("Updated")?;
        assert_eq!(row.revision, 2);
        assert_eq!(row.listing.query.state, State::Closed);
        click(&mut rt, "gh-remove-1")?;
        click(&mut rt, "gh-view-keep")?;
        assert_eq!(saved()?.views.len(), 1);
        click(&mut rt, "gh-remove-1")?;
        click(&mut rt, "gh-view-delete")?;
        pump_until(&mut rt, ready)?;
        assert!(saved()?.views.is_empty());
        assert_eq!(rt.state.active.draft.text, "Unsent task");
        Ok(())
    }

    #[test]
    fn quick_filters_preserve_phrases_and_replace_conflicting_values() -> Result<()> {
        let query = r#"label:"draft:true task" author:@me"#;
        let drafts = Filter::toggle(query, "draft:true")?;
        assert_eq!(Filter::toggle(&drafts, "draft:true")?, query);
        assert_eq!(
            Filter::toggle(&drafts, "draft:false")?,
            format!("draft:false {query}")
        );
        assert_eq!(
            Filter::toggle("no:assignee", "assignee:@me")?,
            "assignee:@me"
        );
        assert_eq!(Filter::toggle("author:dev", "author:@me")?, "author:@me");
        assert!(Filter::toggle("label:\"under review", "review:approved").is_err());
        Ok(())
    }
}
