//! The new project form. A repository is named as people say it, `owner/name`,
//! and the ones of the signed-in GitHub account are offered as it is typed.
use crate::{
    Action, Change, Studio,
    controls::{BODY, CAPTION, Icon, LABEL, button, named, primary, scroll},
    forge::{Reply, github_mark},
};
use omarchycode::github::forge::{Repo, Trouble};
use rune::{El, TextEdit, Tx, col, el, row, text, text_input};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Default, PartialEq)]
pub enum Source {
    #[default]
    Local,
    Create,
    Clone,
}

const SOURCES: [(&str, &str, Source); 3] = [
    ("project-clone", "GitHub", Source::Clone),
    ("project-local", "Folder", Source::Local),
    ("project-new", "New", Source::Create),
];
/// Repositories offered at once. The list keeps their height while it is
/// shorter, so the form does not move as one types.
const SHOWN: usize = 5;
const ROW: f32 = 34.;
/// The most a repository's name takes from its description.
const REPO: f32 = 300.;
const LIST: f32 = ROW * 5.;

/// The repositories the signed-in account can clone.
#[derive(Default)]
pub struct Repos {
    list: Option<Result<Vec<Repo>, Trouble>>,
    asked: bool,
}

/// `~/Dev` as the folder it stands for.
fn full(path: &str) -> String {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    match (path.strip_prefix('~'), home) {
        (Some(rest), Some(home)) if rest.is_empty() || rest.starts_with('/') => home
            .join(rest.trim_start_matches('/'))
            .to_string_lossy()
            .into_owned(),
        _ => path.to_owned(),
    }
}

/// The folder a repository is cloned into, from its address.
fn leaf(address: &str) -> Option<String> {
    let name = address.rsplit('/').next()?;
    let name = name.strip_suffix(".git").unwrap_or(name);
    (!name.is_empty()).then(|| name.to_owned())
}

impl Studio {
    /// Where most projects already live, else `~/Dev`, else the home folder.
    fn usual_parent(&self) -> String {
        let mut places = BTreeMap::<&Path, usize>::new();
        let own = self.store.as_ref().map(omarchycode::Store::directory);
        for project in &self.data.overview.projects {
            let root = project.roots.first().map(Path::new);
            let parent = root.and_then(Path::parent);
            if let Some(parent) = parent.filter(|p| !own.is_some_and(|own| p.starts_with(own))) {
                let count = places.entry(parent).or_default();
                *count = count.saturating_add(1);
            }
        }
        let common = places.into_iter().max_by_key(|(_, count)| *count);
        if let Some((parent, _)) = common.filter(|(p, _)| p.is_dir()) {
            return parent.to_string_lossy().into_owned();
        }
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let home = home.unwrap_or_default();
        let dev = home.join("Dev");
        if dev.is_dir() { dev } else { home }
            .to_string_lossy()
            .into_owned()
    }

    /// The form opens on GitHub, with the repositories read behind it.
    pub fn prepare_project(&mut self) {
        self.source = Source::Clone;
        let parent = self.usual_parent();
        self.field.replace_text(parent);
        if self.repos.asked && !matches!(self.repos.list, Some(Err(_))) {
            return;
        }
        self.repos.asked = self.forge_task(|_| Reply::Repos(omarchycode::github::forge::repos()));
    }

    pub fn accept_repos(&mut self, list: Result<Vec<Repo>, Trouble>) {
        self.repos.list = Some(list);
    }

    pub fn project_mode(&mut self, mode: Source, tx: &mut Tx) {
        if self.source == mode {
            return;
        }
        if mode == Source::Local {
            self.field.clear();
        } else if self.source == Source::Local {
            let parent = self.usual_parent();
            self.field.replace_text(parent);
        }
        self.source = mode;
        tx.focus(self.project_focus(), false);
    }

    /// The field to type in first.
    pub fn project_focus(&self) -> &'static str {
        match self.source {
            Source::Clone => "project-url",
            Source::Create => "name",
            Source::Local => "field",
        }
    }

    pub fn submit_project(&mut self, value: &str) {
        let value = full(value);
        let name = self.name.text.trim().to_owned();
        match self.source {
            Source::Local => {
                let title = Path::new(&value).file_name().and_then(|s| s.to_str());
                let title = title.unwrap_or("Project").to_owned();
                self.write(Change::Project(title, vec![value]));
            }
            Source::Create => self.write(Change::Repository(value, name, None)),
            Source::Clone => {
                let typed = self.remote_url.text.trim().to_owned();
                match omarchycode::clone_address(&typed) {
                    Ok(_) if typed.is_empty() => (),
                    Ok(url) => self.write(Change::Repository(value, String::new(), Some(url))),
                    Err(error) => self.note = Some(error.to_string()),
                }
            }
        }
    }

    pub fn project_form(&self) -> El {
        let c = self.data.colors;
        let mut fields = scroll("form").gap(12.).child(self.source_tabs());
        match self.source {
            Source::Clone => {
                fields = fields.child(self.repo_field()).child(self.repo_list());
            }
            Source::Create => fields = fields.child(row().child(self.field("Name", true))),
            Source::Local => (),
        }
        let hint = match self.source {
            Source::Local => "Path to the folder",
            _ => "Parent folder",
        };
        fields = fields
            .child(
                row()
                    .center_y()
                    .gap(8.)
                    .child(self.field(hint, false))
                    .child(named("browse", "Browse", Icon::Folder, c, Action::Browse)),
            )
            .children(self.creates());
        let label = match (self.source, self.pending.write) {
            (Source::Clone, true) => "Cloning…",
            (Source::Clone, false) => "Clone",
            (Source::Create, _) => "Create",
            (Source::Local, _) => "Open",
        };
        crate::panels::with_footer(
            fields,
            row()
                .center_y()
                .justify_end()
                .gap(10.)
                .child(
                    button("cancel", "Cancel", c, Action::Dismiss)
                        .child(text("Cancel").font(LABEL).color(c.muted)),
                )
                .child(primary("save", label, c, Action::Submit).disabled(self.pending.write)),
        )
    }

    fn source_tabs(&self) -> El {
        let c = self.data.colors;
        let mut tabs = row()
            .key("project-sources")
            .gap(2.)
            .padding(3.)
            .radius(c.round(9.))
            .fill(c.text.alpha(0.05));
        for (key, label, source) in SOURCES {
            let on = self.source == source;
            let ink = if on { c.text } else { c.muted };
            let mark = match source {
                Source::Clone => github_mark(15., c).opacity(if on { 1. } else { 0.6 }),
                Source::Local => Icon::Folder.draw(15., ink),
                Source::Create => Icon::Add.draw(15., ink),
            };
            let tab = button(key, label, c, Action::Source(source))
                .grow(1.)
                .w(0.)
                .h(30.)
                .gap(7.)
                .center()
                .child(mark)
                .child(text(label).font(LABEL).color(ink));
            tabs = tabs.child(if on { tab.fill(c.text.alpha(0.1)) } else { tab });
        }
        tabs
    }

    /// Where the repository is named, behind GitHub's own mark.
    fn repo_field(&self) -> El {
        let c = self.data.colors;
        let url = text_input(&self.remote_url, BODY)
            .key("project-url")
            .single_line()
            .label("Repository")
            .placeholder("owner/repository, or any Git address", c.muted)
            .color(c.text)
            .grow(1.)
            .min_w(0.)
            .on_edit(|s: &mut Self| -> &mut TextEdit { &mut s.remote_url })
            .on_submit(|s: &mut Self, _| s.submit());
        row()
            .center_y()
            .gap(10.)
            .px(14.)
            .h(44.)
            .radius(c.round(8.))
            .fill(c.surface)
            .border(
                1.,
                if self.remote_url.focused {
                    c.signal
                } else {
                    c.line
                },
            )
            .child(github_mark(18., c))
            .child(url)
    }

    /// The account's repositories with every typed word in their name or
    /// description.
    fn matching(&self) -> Vec<&Repo> {
        let Some(Ok(list)) = &self.repos.list else {
            return Vec::new();
        };
        let typed = self.remote_url.text.trim().to_lowercase();
        list.iter()
            .filter(|repo| {
                let name = repo.name.to_lowercase();
                let about = repo.about.to_lowercase();
                typed
                    .split_whitespace()
                    .all(|word| name.contains(word) || about.contains(word))
            })
            .take(SHOWN)
            .collect()
    }

    fn repo_list(&self) -> El {
        let c = self.data.colors;
        let list = col().key("project-repos").h(LIST);
        let found = self.matching();
        if found.is_empty() {
            let words = match &self.repos.list {
                None if self.repos.asked => "Reading your repositories…".to_owned(),
                Some(Err(trouble)) if trouble.needs_sign_in() => {
                    "Sign in to GitHub in Settings, Source control, to see your repositories here. Public ones clone without it.".to_owned()
                }
                Some(Err(trouble)) => trouble.to_string(),
                _ => String::new(),
            };
            return list.child(
                text(words)
                    .font(CAPTION)
                    .color(c.muted)
                    .wrap()
                    .px(9.)
                    .py(8.),
            );
        }
        found
            .into_iter()
            .fold(list, |list, repo| list.child(self.repo_row(repo)))
    }

    fn repo_row(&self, repo: &Repo) -> El {
        let c = self.data.colors;
        let name = repo.name.clone();
        let mut line = row()
            .key(format!("repo-{}", repo.name.replace('/', ".")))
            .role("button")
            .label(repo.name.clone())
            .focusable(true)
            .h(ROW)
            .px(9.)
            .gap(9.)
            .center_y()
            .radius(c.round(8.))
            .hover(c.text.alpha(0.06))
            .on_press(move |s: &mut Self, tx: &mut Tx| {
                s.remote_url.replace_text(&name);
                tx.focus("project-url", false);
            })
            .child(
                text(repo.name.clone())
                    .font(LABEL)
                    .color(c.text)
                    .truncate()
                    .shrink_by(0.)
                    .max_w(REPO),
            )
            .child(
                text(repo.about.clone())
                    .font(CAPTION)
                    .color(c.muted)
                    .truncate()
                    .min_w(0.)
                    .shrink(),
            );
        if repo.private {
            line = line
                .child(el().grow(1.))
                .child(text("Private").font(CAPTION).color(c.muted));
        }
        line
    }

    /// The folder this would make, shown before it is made.
    fn creates(&self) -> Option<El> {
        let parent = self.field.text.trim();
        let folder = match self.source {
            Source::Local => None,
            Source::Create => Some(self.name.text.trim().to_owned()).filter(|n| !n.is_empty()),
            Source::Clone => Some(self.remote_url.text.trim())
                .filter(|typed| !typed.is_empty())
                .and_then(|typed| omarchycode::clone_address(typed).ok())
                .and_then(|url| leaf(&url)),
        };
        let folder = folder.filter(|_| !parent.is_empty())?;
        let path = Path::new(parent).join(folder);
        Some(
            text(format!("Creates {}", path.to_string_lossy()))
                .key("project-creates")
                .font(CAPTION)
                .color(self.data.colors.muted)
                .truncate(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{Source, leaf};
    use crate::{Panel, check};
    use anyhow::Result;
    use omarchycode::github::forge::Repo;

    #[test]
    fn the_form_offers_repositories_and_says_what_it_makes() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut rt = check::open(&dir, (1420., 900.))?;
        rt.update(|s, tx| {
            s.show(Panel::Project, tx);
            assert!(s.source == Source::Clone);
            let repo = |name: &str| Repo {
                name: name.into(),
                about: "Themes".into(),
                private: false,
            };
            s.accept_repos(Ok(vec![repo("owner/vetro"), repo("owner/keep")]));
            s.field.replace_text("/tmp");
            s.remote_url.replace_text("vet");
        });
        rt.frame(0.);
        assert!(rt.find("repo-owner.keep").is_none());
        check::click(&mut rt, "repo-owner.vetro")?;
        assert_eq!(rt.state.remote_url.text, "owner/vetro");
        assert!(rt.find("project-creates").is_some());
        assert!(rt.find("repo-owner.vetro").is_some());
        assert_eq!(leaf("https://github.com/a/b.git").as_deref(), Some("b"));
        Ok(())
    }
}
