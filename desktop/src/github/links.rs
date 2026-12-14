use super::{
    Action, AppAction, Browser, CAPTION, El, Event, Icon, LABEL, Panel, Section, Studio, button,
    col, named, row, scroll, text,
};
use crate::worker::Done;
use omarchycode::github::LinkedItem;

enum Edit {
    Link(String, bool),
    Watch(String, bool),
}

fn watching(item: &LinkedItem) -> bool {
    item.watch.as_ref().is_some_and(|w| w.stopped.is_none())
}

impl Studio {
    pub fn show_github_links(&mut self, items: Vec<LinkedItem>) {
        self.panel = Some(Panel::Github);
        self.github = Browser {
            ticket: self.github.ticket.saturating_add(1),
            items: Some(items),
            ..Browser::default()
        };
    }

    pub(super) fn item_action(&mut self, action: Action) -> bool {
        match action {
            Action::Items => self.change_link(None),
            Action::OpenItem(i) => self.read_link(i),
            Action::ToggleWatch(i) => {
                if let Some(item) = self.github.items.as_ref().and_then(|v| v.get(i)) {
                    self.change_link(Some(Edit::Watch(item.url.clone(), !watching(item))));
                }
            }
            Action::RemoveItem(i) => {
                if let Some(item) = self.github.items.as_ref().and_then(|v| v.get(i)) {
                    self.change_link(Some(Edit::Link(item.url.clone(), false)));
                }
            }
            Action::SaveItem => {
                if let Some(Ok(page)) = &self.github.result
                    && page.query.number > 0
                {
                    let path = if self.github.list.section == Section::Pulls {
                        "pull"
                    } else {
                        "issues"
                    };
                    self.change_link(Some(Edit::Link(
                        format!(
                            "https://github.com/{}/{path}/{}",
                            page.repo, page.query.number
                        ),
                        true,
                    )));
                }
            }
            _ => return false,
        }
        true
    }

    fn change_link(&mut self, edit: Option<Edit>) {
        let (Some(worker), Some(thread)) = (&self.worker, self.active.target.thread) else {
            return;
        };
        let work = worker.task(move |store| {
            let result = edit
                .map_or(Ok(()), |edit| match edit {
                    Edit::Link(url, enabled) => store.github_link(thread, &url, enabled),
                    Edit::Watch(url, enabled) => store.github_watch(thread, &url, enabled),
                })
                .and_then(|()| store.github_links(thread))
                .map(|rows| Done::GithubLinks(thread, rows))
                .map_err(|e| e.to_string());
            Event::Changed(result)
        });
        match work {
            Ok(()) => self.pending.write = true,
            Err(e) => self.note = Some(e.to_string()),
        }
    }

    fn read_link(&mut self, index: usize) {
        let Some(item) = self.github.items.as_ref().and_then(|v| v.get(index)) else {
            return;
        };
        let Ok(query) = item.query() else {
            self.note = Some("Invalid saved URL".into());
            return;
        };
        self.github.selected = Some(item.url.clone());
        self.github.items = None;
        self.github.list.section = if query.section == Section::Pr {
            Section::Pulls
        } else {
            Section::Issues
        };
        self.load_github(query);
    }

    fn item_details(&self, item: &LinkedItem, i: usize) -> El {
        let c = self.data.colors;
        let latest = item.watch.as_ref().and_then(|w| w.latest.as_deref());
        let mut detail = col()
            .gap(4.)
            .shrink()
            .child(
                text(item.title.clone())
                    .font(LABEL)
                    .color(c.text)
                    .truncate(),
            )
            .child(
                text(item.last_checked())
                    .font(CAPTION)
                    .color(c.signal)
                    .truncate(),
            )
            .child(
                text(item.url.clone())
                    .font(CAPTION)
                    .color(c.muted)
                    .truncate(),
            );
        if let Some(note) = latest {
            detail = detail.child(text(note.to_owned()).font(CAPTION).color(c.text).truncate());
        }
        button(
            format!("gh-open-{i}"),
            format!("{} · {}", item.url, item.last_checked()),
            c,
            AppAction::Github(Action::OpenItem(i)),
        )
        .h(if latest.is_some() { 96. } else { 72. })
        .min_w(0.)
        .grow(1.)
        .shrink()
        .child(detail)
    }

    fn linked_item_row(&self, item: &LinkedItem, i: usize) -> El {
        let c = self.data.colors;
        let open = self.item_details(item, i);
        let mut controls = row().center_y().gap(6.).child(open);
        if item.query().is_ok_and(|q| q.section == Section::Pr)
            && (watching(item) || !matches!(item.status.as_deref(), Some("merged" | "closed")))
        {
            let (label, hint) = if watching(item) {
                ("Stop", "Stop watching and clear local notices")
            } else {
                ("Watch", "Send new review and check updates to this thread")
            };
            controls = controls.child(
                button(
                    format!("gh-watch-{i}"),
                    hint,
                    c,
                    AppAction::Github(Action::ToggleWatch(i)),
                )
                .help(hint)
                .child(text(label).font(LABEL).color(c.signal)),
            );
        }
        let remove = button(
            format!("gh-remove-{i}"),
            format!("Unlink {}", item.url),
            c,
            AppAction::Github(Action::RemoveItem(i)),
        )
        .child(text("Unlink").font(LABEL).color(c.muted));
        controls.child(remove)
    }
    pub(super) fn linked_items(&self, items: &[LinkedItem]) -> El {
        let c = self.data.colors;
        let mut list = scroll("gh-saved").gap(10.);
        if items.is_empty() {
            list = list.child(
                text("Open a pull request or issue and choose Link to thread.")
                    .font(LABEL)
                    .color(c.muted)
                    .wrap(),
            );
        }
        for (i, item) in items.iter().take(256).enumerate() {
            list = list.child(self.linked_item_row(item, i));
        }
        col()
            .grow(1.)
            .min_h(0.)
            .gap(14.)
            .child(named(
                "gh-browse",
                "Repository",
                Icon::Back,
                c,
                AppAction::Show(Panel::Github),
            ))
            .child(
                row()
                    .center_y()
                    .gap(8.)
                    .child(
                        text(format!("Linked to this thread · {}", items.len()))
                            .font(LABEL)
                            .color(c.signal),
                    )
                    .child(super::small(
                        "gh-reload-items",
                        "Reload linked items",
                        Icon::Refresh,
                        c,
                        AppAction::Github(Action::Items),
                    )),
            )
            .child(list)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::click;
    use anyhow::{Context, Result};

    #[test]
    fn stop_watching_without_gh_preserves_link_and_draft() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut rt = crate::tests::workspace(&dir, 1)?;
        let thread = rt.state.active.target.thread.context("thread")?;
        let url = "https://github.com/fixture/repo/pull/7";
        let db = rusqlite::Connection::open(dir.path().join("state.db"))?;
        db.execute(
            "INSERT INTO github_links(thread,url,title) VALUES(?,?,'Keep this link')",
            rusqlite::params![thread, url],
        )?;
        db.execute(
            "INSERT INTO github_watches(thread,url,snapshot,partial) VALUES(?,?,'{}',0)",
            rusqlite::params![thread, url],
        )?;
        let store = omarchycode::Store::at(dir.path())?;
        let items = store.github_links(thread)?;
        click(&mut rt, "pane-1/prompt")?;
        rt.paste("Unsent message");
        rt.frame(0.);
        assert_eq!(rt.state.active.draft.text, "Unsent message");
        rt.update(|s, _| {
            s.setup(std::sync::Arc::new(|| {}));
            s.show_github_links(items);
        });
        rt.frame(0.);
        click(&mut rt, "gh-watch-0")?;
        crate::tests::pump_until(&mut rt, |s| !s.pending.write)?;
        let row = rt
            .state
            .github
            .items
            .as_ref()
            .and_then(|v| v.first())
            .context("saved PR")?;
        assert_eq!(row.url, url);
        assert!(row.watch.is_none());
        assert!(rt.find("gh-watch-0").is_some());
        assert_eq!(rt.state.active.draft.text, "Unsent message");
        Ok(())
    }

    #[test]
    fn saved_issue_opens_issue_tabs_and_inserts_only_its_link() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut rt = crate::tests::workspace(&dir, 1)?;
        let item = LinkedItem {
            watch: None,
            title: "A saved issue".into(),
            status: Some("closed".into()),
            checked_at: Some("2026-12-12 10:00:00".into()),
            url: "https://github.com/fixture/repo/issues/32".into(),
        };
        rt.update(|s, _| s.show_github_links(vec![item]));
        rt.frame(0.);
        assert!(rt.find("gh-watch-0").is_none());
        click(&mut rt, "gh-open-0")?;
        assert_eq!(rt.state.github.query.section, Section::Issue);
        rt.update(|s, _| s.github_result(super::super::tests::response(s)));
        rt.frame(0.);
        assert!(rt.find("gh-Merge").is_none());
        assert!(rt.find("gh-worktree").is_none());
        click(&mut rt, "gh-attach")?;
        assert_eq!(
            rt.state.active.draft.text.trim(),
            "https://github.com/fixture/repo/issues/32"
        );
        Ok(())
    }
}
