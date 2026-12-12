use super::{
    Action, AppAction, Browser, CAPTION, El, Event, Icon, LABEL, Panel, Section, Studio, button,
    col, named, row, scroll, text,
};
use crate::worker::Done;
use omarchycode::github::LinkedItem;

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
            Action::RemoveItem(i) => {
                if let Some(item) = self.github.items.as_ref().and_then(|v| v.get(i)) {
                    self.change_link(Some((item.url.clone(), false)));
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
                    self.change_link(Some((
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

    fn change_link(&mut self, edit: Option<(String, bool)>) {
        let (Some(worker), Some(thread)) = (&self.worker, self.active.target.thread) else {
            return;
        };
        let work = worker.task(move |store| {
            let result = edit
                .map_or(Ok(()), |(url, enabled)| {
                    store.github_link(thread, &url, enabled)
                })
                .and_then(|()| store.github_links(thread))
                .map(Done::GithubLinks)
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

    fn linked_item_row(&self, item: &LinkedItem, i: usize) -> El {
        let c = self.data.colors;
        let open = button(
            format!("gh-open-{i}"),
            format!("{} · {}", item.url, item.last_checked()),
            c,
            AppAction::Github(Action::OpenItem(i)),
        )
        .h(72.)
        .min_w(0.)
        .grow(1.)
        .shrink()
        .child(
            col()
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
                ),
        );
        let remove = button(
            format!("gh-remove-{i}"),
            format!("Unlink {}", item.url),
            c,
            AppAction::Github(Action::RemoveItem(i)),
        )
        .child(text("Unlink").font(LABEL).color(c.muted));
        row().center_y().gap(6.).child(open).child(remove)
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
                text(format!("Linked to this thread · {}", items.len()))
                    .font(LABEL)
                    .color(c.signal),
            )
            .child(list)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::click;
    use anyhow::Result;
    #[test]
    fn saved_issue_opens_issue_tabs_and_inserts_only_its_link() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut rt = crate::tests::workspace(&dir, 1)?;
        let item = LinkedItem {
            title: "A saved issue".into(),
            status: Some("closed".into()),
            checked_at: Some("2026-12-12 10:00:00".into()),
            url: "https://github.com/fixture/repo/issues/32".into(),
        };
        rt.update(|s, _| s.show_github_links(vec![item]));
        rt.frame(0.);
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
