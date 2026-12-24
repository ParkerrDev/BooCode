//! Repository-scoped GitHub views shared by the desktop and terminal.
pub(crate) mod created;
pub mod forge;
mod links;
pub mod sharing;
pub(crate) mod watch;
pub use watch::ReviewWatch;
mod search;
mod views;
pub use links::LinkedItem;
pub use search::{Filter, Listing, Sort};
pub use views::{Read, SavedView, ViewChange, ViewList};
mod publish;
use crate::{
    Result, Store,
    alerts::{get, origin_repo, repository, sha},
    check,
    git::git,
    rpc::invalid,
};
pub(crate) use publish::file_issue;
pub use publish::{Inline, Method, Publication, Side, Verdict};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Section {
    #[default]
    Pulls,
    Issues,
    Pr,
    Issue,
    Files,
    Reviews,
    Comments,
    Inline,
    Checks,
    Commits,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, Debug)]
#[serde(rename_all = "lowercase")]
pub enum State {
    #[default]
    Open,
    Closed,
    All,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub struct Query {
    pub section: Section,
    pub number: u64,
    pub state: State,
    pub page: u32,
}

impl Default for Query {
    fn default() -> Self {
        Self {
            section: Section::Pulls,
            number: 0,
            state: State::Open,
            page: 1,
        }
    }
}

#[derive(Serialize, Deserialize, Debug)]
pub struct Entry {
    pub number: Option<u64>,
    pub title: String,
    pub detail: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    pub body: Option<String>,
    pub head: Option<String>,
}

#[derive(Serialize, Debug)]
pub struct Page {
    pub repo: String,
    pub query: Query,
    pub entries: Vec<Entry>,
    pub more: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub matches: Option<u64>,
    pub incomplete: bool,
}

impl Query {
    /// Parse the arguments following a selected project.
    /// # Errors
    /// Rejects unknown sections, unexpected arguments and missing item numbers.
    pub fn parse(args: &[&str]) -> Result<Self> {
        let (name, rest) = args.split_first().ok_or_else(usage)?;
        let section = match *name {
            "pulls" => Section::Pulls,
            "issues" => Section::Issues,
            "pr" => Section::Pr,
            "issue" => Section::Issue,
            "files" => Section::Files,
            "checks" => Section::Checks,
            "comments" => Section::Comments,
            "inline" => Section::Inline,
            "reviews" => Section::Reviews,
            "commits" => Section::Commits,
            _ => return Err(usage()),
        };
        let mut q = Self {
            section,
            ..Self::default()
        };
        let remaining = if q.list() {
            match rest {
                ["all", tail @ ..] => {
                    q.state = State::All;
                    tail
                }
                ["closed", tail @ ..] => {
                    q.state = State::Closed;
                    tail
                }
                ["open", tail @ ..] => tail,
                _ => rest,
            }
        } else {
            let (id, tail) = rest.split_first().ok_or_else(usage)?;
            q.number = id.parse().map_err(|_| usage())?;
            tail
        };
        match remaining {
            [page] => q.page = page.parse().map_err(|_| usage())?,
            [] => (),
            _ => return Err(usage()),
        }
        q.validate()?;
        Ok(q)
    }

    #[must_use]
    pub const fn list(self) -> bool {
        matches!(self.section, Section::Pulls | Section::Issues)
    }

    fn validate(self) -> Result<()> {
        check(
            self.list() == (self.number == 0)
                && (1..=10000).contains(&self.page)
                && (self.page == 1 || !matches!(self.section, Section::Pr | Section::Issue)),
            "Invalid GitHub number or page",
        )
    }
}

fn usage() -> crate::Error {
    invalid(
        "Use pulls|issues [open|closed|all] [PAGE] or pr|issue|files|checks|reviews|comments|inline|commits NUMBER [PAGE]",
    )
}

impl Store {
    /// Only use an explicitly selected local repository and a GitHub.com origin.
    /// # Errors
    /// Rejects ambiguous roots, changed directories and unsupported remotes.
    pub fn github_repo(&self, project: i64, folder: Option<&str>) -> Result<String> {
        let roots = Self::scope(&self.db()?, project, folder)?;
        let [root] = roots.as_slice() else {
            return Err(invalid("Choose one project folder for GitHub"));
        };
        self.verify_directory(project, root)?;
        let remote = git(Path::new(root), &["remote", "get-url", "origin"])
            .map_err(|_| invalid("This folder needs a GitHub origin"))?;
        repository(origin_repo(&remote).ok_or_else(|| invalid("Expected a github.com origin"))?)
    }

    /// Fetch one bounded page. Pin navigation to the repository the user saw.
    /// # Errors
    /// Requires GitHub CLI read access to the selected project.
    pub fn github(
        &self,
        project: i64,
        folder: Option<&str>,
        query: Query,
        expected: Option<&str>,
    ) -> Result<Page> {
        self.github_filtered(
            project,
            folder,
            &Listing {
                query,
                filter: Filter::default(),
            },
            expected,
        )
    }

    /// Fetch a list using the selected repository's filters, or an unfiltered detail.
    /// # Errors
    /// Rejects cross-repository navigation, invalid filters and failed GitHub reads.
    pub fn github_filtered(
        &self,
        project: i64,
        folder: Option<&str>,
        listing: &Listing,
        expected: Option<&str>,
    ) -> Result<Page> {
        listing.validate()?;
        let repo = self.github_repo(project, folder)?;
        check(
            expected.is_none_or(|value| value == repo),
            "GitHub origin changed. Reopen GitHub.",
        )?;
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?
            .block_on(async {
                if listing.filter == Filter::default() {
                    fetch(repo, listing.query).await
                } else {
                    listing.search(repo).await
                }
            })
    }
}

async fn read(url: &str, filter: &str) -> Result<serde_json::Value> {
    get(url,filter).await.map_err(|_|invalid("GitHub read failed. Check gh auth status, repository access, connection and rate limits."))
}

const SUMMARY: &str = r#"{number,title,detail:([.state,(if .draft then "draft" else empty end),.user.login,.updated_at, (.labels[]?.name)]|join(" · "))}"#;
const PULL: &str = r#"[(if .merged then "merged" elif .state=="closed" then "closed" elif .draft then "draft" else .state end) as $status | {number,title,status:$status,detail:([$status,.user.login,.head.label,.base.ref,"+\(.additions) -\(.deletions)","\(.changed_files) files",.mergeable_state, (.requested_reviewers[]?.login),(.labels[]?.name)]|join(" · ")),body,head:.head.sha}]"#;

async fn endpoint(base: &str, q: Query) -> Result<(String, String)> {
    let n = q.number;
    let pr = format!("{base}/pulls/{n}");
    let page = format!("per_page=20&page={}", q.page);
    let state = match q.state {
        State::Open => "open",
        State::Closed => "closed",
        State::All => "all",
    };
    let path = match q.section {
        Section::Pulls => {
            return Ok((
                format!("{base}/pulls?state={state}&{page}"),
                format!("map({SUMMARY})"),
            ));
        }
        Section::Issues => {
            return Ok((
                format!("{base}/issues?state={state}&{page}"),
                format!("map(if .pull_request then null else {SUMMARY} end)"),
            ));
        }
        Section::Pr => return Ok((pr, PULL.into())),
        Section::Issue => {
            return Ok((
                format!("{base}/issues/{n}"),
                format!("[select(.pull_request==null)|{SUMMARY} + {{body,status:.state}}]"),
            ));
        }
        Section::Checks => {
            let v = read(&pr, "{head:.head.sha}").await?;
            let head = crate::rpc::string(&v, "head")?;
            check(sha(head), "Invalid pull request head")?;
            return Ok((format!("{base}/commits/{head}/check-runs?{page}"),
                ".check_runs|map({title:.name,detail:(.conclusion//.status),head:.head_sha,body:.output.title})".into()));
        }
        Section::Comments => format!("{base}/issues/{n}/comments"),
        Section::Inline => format!("{pr}/comments"),
        Section::Files => format!("{pr}/files"),
        Section::Reviews => format!("{pr}/reviews"),
        Section::Commits => format!("{pr}/commits"),
    };
    let filter = match q.section {
        Section::Comments => "map({title:.user.login,detail:.created_at,body})",
        Section::Inline => {
            r#"map({title:.path,detail:"\(.user.login) · line \(.line//.original_line) · \(.side)",body,head:.commit_id})"#
        }
        Section::Files => {
            r#"map({title:.filename,detail:"\(.status) · +\(.additions) -\(.deletions)",body:.patch})"#
        }
        Section::Reviews => "map({title:.user.login,detail:.state,body,head:.commit_id})",
        _ => {
            "map({title:.commit.author.name,detail:.commit.author.date,body:.commit.message,head:.sha})"
        }
    };
    Ok((format!("{path}?{page}"), filter.into()))
}

fn clean(text: &mut String) {
    text.retain(|c| {
        (!c.is_control() || matches!(c, '\n' | '\t'))
            && !matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
    });
}

async fn fetch(repo: String, query: Query) -> Result<Page> {
    let (url, filter) = endpoint(&format!("repos/{repo}"), query).await?;
    let rows: Vec<Option<Entry>> = serde_json::from_value(read(&url, &filter).await?)?;
    page(repo, query, rows, None, false)
}

fn page(
    repo: String,
    query: Query,
    rows: Vec<Option<Entry>>,
    matches: Option<u64>,
    incomplete: bool,
) -> Result<Page> {
    check(rows.len() <= 20, "Oversized GitHub page")?;
    let more = matches.map_or(rows.len() == 20, |n| {
        u64::from(query.page).saturating_mul(20) < n.min(1000)
    });
    let mut entries = Vec::new();
    for mut item in rows.into_iter().flatten() {
        if query.list() {
            check(item.number.is_some_and(|n| n > 0), "Invalid GitHub item")?;
        }
        if let Some(head) = &item.head {
            check(sha(head), "Invalid GitHub commit")?;
        }
        clean(&mut item.title);
        clean(&mut item.detail);
        if let Some(body) = &mut item.body {
            clean(body);
        }
        entries.push(item);
    }
    if matches!(query.section, Section::Pr | Section::Issue) {
        check(
            entries.len() == 1 && entries.first().and_then(|e| e.number) == Some(query.number),
            "Wrong GitHub item type or number",
        )?;
    }
    Ok(Page {
        repo,
        query,
        entries,
        more,
        matches,
        incomplete,
    })
}

impl Store {
    /// Resolve local slash commands before starting any provider.
    #[must_use]
    pub fn local_command(&self, thread: i64, prompt: &str) -> Option<String> {
        let mut words = prompt.split_whitespace();
        if words.next() != Some("/github") {
            return self.brain_command(thread, prompt);
        }
        if prompt.len() > 2048 {
            return Some("GitHub · Shorten your search".into());
        }
        let args: Vec<_> = words.take(2048).collect();
        if args.as_slice() == ["links"] {
            return Some(match self.github_links(thread) {
                Ok(rows) => {
                    let mut parts = vec![format!("GitHub · {} linked items", rows.len())];
                    for item in rows {
                        parts.push(format!(
                            "{}\n{}\n{}",
                            item.title,
                            item.last_checked(),
                            item.url
                        ));
                        if let Some(latest) = item.watch.and_then(|w| w.latest) {
                            parts.push(latest);
                        }
                    }
                    parts.join("\n")
                }
                Err(e) => format!("GitHub · {e}"),
            });
        }
        if matches!(args.as_slice(), [] | ["help"]) {
            return Some(format!(
                "GitHub · /github pulls · /github pr 123 · /github links\n/github views · /github view ID · /github pulls --sort updated --search review-requested:@me\n{}",
                usage()
            ));
        }
        let result = self
            .thread_by_id(thread)
            .and_then(|t| self.github_read(t.project, t.folder.as_deref(), &args));
        Some(match result {
            Ok(page) => page.report(),
            Err(e) => format!("GitHub · {e}"),
        })
    }
}

impl Page {
    #[must_use]
    pub fn match_label(&self) -> Option<String> {
        let total = self.matches?;
        let count = if total == 1 {
            "1 match".into()
        } else {
            format!("{total} matches")
        };
        let cap = if total > 1000 {
            " · first 1,000 available"
        } else {
            ""
        };
        let partial = if self.incomplete {
            " · partial results, retry"
        } else {
            ""
        };
        Some(format!("{count}{cap}{partial}"))
    }
    fn report(&self) -> String {
        let mut lines = vec![format!(
            "GitHub · {} · {:?} · page {}",
            self.repo, self.query.section, self.query.page
        )];
        if let Some(note) = self.match_label() {
            lines.push(note);
        }
        for entry in self.entries.iter().take(20) {
            let number = entry.number.map_or_else(String::new, |n| format!("#{n}  "));
            lines.push(format!("{number}{}\n{}", entry.title, entry.detail));
            if let Some(head) = &entry.head {
                lines.push(head.clone());
            }
            if let Some(body) = &entry.body {
                lines.push(body.clone());
            }
        }
        if self.entries.is_empty() {
            lines.push("No items on this page.".into());
        }
        if self.more {
            lines.push("Add the next page number to continue.".into());
        }
        lines.join("\n")
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pull {
    pub repo: String,
    pub number: u64,
    pub head: String,
}

impl Page {
    #[must_use]
    pub fn pull(&self) -> Option<Pull> {
        if self.query.section != Section::Pr {
            return None;
        }
        Some(Pull {
            repo: self.repo.clone(),
            number: self.query.number,
            head: self.entries.first()?.head.clone()?,
        })
    }
}

impl Store {
    /// Open the exact reviewed PR commit in a new local project.
    /// # Errors
    /// Rejects a changed origin or head, invalid checkout or existing branch.
    pub fn github_worktree(&self, project: i64, folder: Option<&str>, pull: &Pull) -> Result<i64> {
        self.check_pull(project, folder, pull)?;
        let root = self.worktree_root(project, folder)?;
        let repo = Path::new(&root);
        check(
            self.github_repo(project, Some(&root))? == pull.repo,
            "GitHub origin changed",
        )?;
        let revision = format!("{}^{{commit}}", pull.head);
        if git(repo, &["cat-file", "-e", &revision]).is_err() {
            let mut args = vec![
                "fetch",
                "--quiet",
                "--no-write-fetch-head",
                "--no-tags",
                "--no-recurse-submodules",
                "--refmap=",
            ];
            if git(repo, &["rev-parse", "--is-shallow-repository"])?.trim() == "true" {
                args.push("--depth=1");
            }
            args.extend(["origin", &pull.head]);
            git(repo, &args).map_err(|_| {
                invalid(
                    "Cannot fetch this PR commit from origin. Check Git access and the connection.",
                )
            })?;
            git(repo, &["cat-file", "-e", &revision])?;
        }
        let short = pull.head.get(..10).ok_or_else(|| invalid("Invalid head"))?;
        self.checkout(
            repo,
            &format!("review/pr-{}-{short}", pull.number),
            &pull.head,
        )
    }
}
