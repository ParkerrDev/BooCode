use super::{
    Action, AppAction, BODY, El, Event, LABEL, Page, Panel, Query, Section, Studio, TITLE, Tx,
    button, row, scroll, text,
};
use crate::{controls::primary, worker::Done};
use omarchycode::github::{Method, Publication, Verdict};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Form {
    Issue,
    Pull,
    Comment,
    Approve,
    Changes,
    Merge,
    Squash,
    Rebase,
}

impl Form {
    fn title(self) -> &'static str {
        match self {
            Self::Issue => "Create issue",
            Self::Pull => "Create pull request",
            Self::Comment => "Post comment",
            Self::Approve => "Approve",
            Self::Changes => "Request changes",
            Self::Merge => "Merge",
            Self::Squash => "Squash and merge",
            Self::Rebase => "Rebase and merge",
        }
    }

    const fn merging(self) -> bool {
        matches!(self, Self::Merge | Self::Squash | Self::Rebase)
    }
}

impl Studio {
    pub fn github_composing(&self) -> bool {
        self.panel == Some(Panel::Github)
            && (self.github.form.is_some() || self.github.editor.is_some())
    }

    pub fn cancel_github(&mut self) {
        self.github.editor = None;
        self.github.form = None;
        self.name.clear();
        self.field.clear();
        self.editing.clear();
    }

    pub(super) fn compose_github(&mut self, form: Form, tx: &mut Tx) {
        if !self.github_composing() {
            self.cancel_github();
        }
        self.github.form = Some(form);
        tx.focus(
            match form {
                Form::Issue | Form::Pull => "name",
                _ if form.merging() => "field",
                _ => "edit",
            },
            false,
        );
    }

    pub(super) fn github_actions(&self, q: Query) -> El {
        let c = self.data.colors;
        let forms: &[_] = match q.section {
            Section::Pulls => &[Form::Pull],
            Section::Issues => &[Form::Issue],
            Section::Pr => &[Form::Comment, Form::Approve, Form::Changes, Form::Merge],
            Section::Issue | Section::Comments => &[Form::Comment],
            _ => &[],
        };
        let mut actions = row().center_y().gap(5.).flex_wrap();
        for &form in forms {
            actions = actions.child(
                button(
                    format!("gh-{form:?}"),
                    form.title(),
                    c,
                    AppAction::Github(Action::Compose(form)),
                )
                .child(text(form.title()).font(LABEL).color(c.text)),
            );
        }
        actions
    }

    pub(super) fn github_form(&self, form: Form) -> El {
        let c = self.data.colors;
        let Some(Ok(page)) = &self.github.result else {
            return text("No GitHub item selected");
        };
        let mut fields = scroll("github-compose").gap(14.);
        let item = if page.query.list() {
            page.repo.clone()
        } else {
            format!("{} #{}", page.repo, page.query.number)
        };
        fields = fields.child(text(item).font(TITLE).color(c.text));
        if !page.query.list()
            && let Some(entry) = page.entries.first()
        {
            fields = fields.child(
                text(entry.title.clone())
                    .font(BODY)
                    .color(c.text)
                    .wrap_anywhere(),
            );
            if let Some(pull) = page.pull() {
                fields = fields.child(text(pull.head).font(LABEL).color(c.muted).wrap_anywhere());
            }
        }
        if form == Form::Issue {
            fields = fields.child(self.field("Title", true));
        }
        if form == Form::Pull {
            fields = fields
                .child(self.field("Published head branch", true))
                .child(self.field("Base branch", false))
                .child(
                    text("Write the title on the first line, followed by the description.")
                        .font(LABEL)
                        .color(c.muted)
                        .wrap(),
                );
        }
        let fields = self.github_message(fields, form);
        if self.pending.write {
            return fields.child(text("Waiting for GitHub…").font(LABEL).color(c.muted));
        }
        fields.child(
            row()
                .center_y()
                .gap(8.)
                .child(
                    button("gh-cancel", "Cancel", c, AppAction::Dismiss)
                        .child(text("Cancel").font(LABEL).color(c.muted)),
                )
                .child(primary(
                    "gh-publish",
                    form.title(),
                    c,
                    AppAction::Github(Action::Publish),
                )),
        )
    }

    fn github_message(&self, mut fields: El, form: Form) -> El {
        let c = self.data.colors;
        if form.merging() {
            for option in [Form::Merge, Form::Squash, Form::Rebase] {
                let choose = button(
                    format!("method-{option:?}"),
                    option.title(),
                    c,
                    AppAction::Github(Action::Compose(option)),
                );
                fields = fields.child(choose.child(
                    text(option.title()).font(LABEL).color(if option == form {
                        c.signal
                    } else {
                        c.muted
                    }),
                ));
            }
            fields = fields
                .child(self.field("Type the repository name including owner to confirm", false));
        } else {
            fields = fields.child(self.editor(Panel::Github));
        }
        fields
    }
    fn submission(&self, form: Form, page: &Page) -> Result<Publication, &'static str> {
        let number = page.query.number;
        let body = self.editing.text.clone();
        let name = self.name.text.trim().to_owned();
        let field = self.field.text.trim().to_owned();
        let head = || {
            page.pull()
                .map(|p| p.head)
                .ok_or("Reload this pull request.")
        };
        Ok(match form {
            Form::Issue => Publication::Issue { title: name, body },
            Form::Pull => {
                let (title, details) = body.split_once('\n').unwrap_or((&body, ""));
                Publication::Pull {
                    title: title.to_owned(),
                    body: details.to_owned(),
                    base: field,
                    head: name,
                    draft: false,
                }
            }
            Form::Comment => Publication::Comment { number, body },
            Form::Changes | Form::Approve => Publication::Review {
                number,
                head: head()?,
                event: if form == Form::Approve {
                    Verdict::Approve
                } else {
                    Verdict::RequestChanges
                },
                body,
                comments: vec![],
            },
            Form::Merge | Form::Squash | Form::Rebase => {
                if field != page.repo {
                    return Err(
                        "Type the exact owner/repository shown above to confirm the merge.",
                    );
                }
                let method = match form {
                    Form::Squash => Method::Squash,
                    Form::Rebase => Method::Rebase,
                    _ => Method::Merge,
                };
                Publication::Merge {
                    number,
                    head: head()?,
                    method,
                }
            }
        })
    }

    pub(super) fn post_github(&mut self) {
        let (Some(form), Some(Ok(page))) = (self.github.form, &self.github.result) else {
            return;
        };
        let payload = match self.submission(form, page) {
            Ok(value) => value,
            Err(msg) => {
                self.note = Some(msg.into());
                return;
            }
        };
        let repo = page.repo.clone();
        let target = self.active.target;
        let folder = self.folder().map(str::to_owned);
        let Some(worker) = &self.worker else { return };
        self.note = None;
        let submitted = worker.task(move |store| {
            let result = store
                .github_publish_for(target, folder.as_deref(), &repo, &payload)
                .map(|v| {
                    let suffix = v
                        .get("number")
                        .and_then(serde_json::Value::as_u64)
                        .map_or_else(String::new, |n| format!(" #{n}"));
                    let linked = match v.get("linked").and_then(serde_json::Value::as_bool) {
                        Some(true) => " Linked to thread.",
                        Some(false) => " Could not save the link.",
                        None => "",
                    };
                    Done::Published(format!(
                        "GitHub confirmed {} in {repo}{suffix}.{linked}",
                        form.title().to_lowercase()
                    ))
                })
                .map_err(|e| e.to_string());
            Event::Changed(result)
        });
        match submitted {
            Ok(()) => self.pending.write = true,
            Err(e) => self.note = Some(e.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::click;
    use anyhow::{Context, Result};

    #[test]
    fn merge_pins_the_displayed_head_and_requires_the_exact_repository() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut rt = crate::tests::workspace(&dir, 1)?;
        rt.paste("Unsent task");
        rt.frame(0.);
        rt.update(|s, tx| s.show(crate::Panel::Github, tx));
        rt.update(|s, _| s.github_result(super::super::tests::response(s)));
        rt.frame(0.);
        click(&mut rt, "gh-item-32")?;
        rt.update(|s, _| s.github_result(super::super::tests::response(s)));
        rt.frame(0.);
        click(&mut rt, "gh-Merge")?;
        click(&mut rt, "method-Squash")?;
        rt.paste("fixture/other");
        rt.frame(0.);
        click(&mut rt, "gh-publish")?;
        assert!(
            rt.state
                .note
                .as_deref()
                .is_some_and(|s| s.contains("exact owner"))
        );
        assert!(!rt.state.pending.write);
        rt.state.field.clear();
        click(&mut rt, "field")?;
        rt.paste("fixture/repo");
        rt.frame(0.);
        let page = rt
            .state
            .github
            .result
            .as_ref()
            .and_then(|r| r.as_ref().ok())
            .context("missing PR")?;
        let form = rt.state.github.form.context("missing merge form")?;
        assert!(
            matches!(rt.state.submission(form,page),Ok(Publication::Merge{number:32,head,method:Method::Squash}) if head=="a".repeat(40))
        );
        click(&mut rt, "gh-cancel")?;
        assert_eq!(rt.state.panel, Some(Panel::Github));
        assert_eq!(rt.state.active.draft.text, "Unsent task");
        Ok(())
    }
}
