//! The lists behind the Pull requests and Issues pages: one search across
//! the GitHub repositories of every project.
use super::{
    super::search::terms,
    gh::{Answer, Trouble, block, graph},
    item::{Item, Kind, count, flag, nodes, text},
};
use crate::{Result, Store, alerts::origin_repo, check, git::git};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::path::Path;

const REPOS: usize = 60;
const PAGE: usize = 50;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Standing {
    #[default]
    Open,
    Closed,
    Merged,
    All,
}

/// How the signed-in person is involved.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Part {
    #[default]
    All,
    Reviewing,
    Authored,
    Assigned,
    Mentioned,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Order {
    #[default]
    Updated,
    Ready,
    Blocked,
    Newest,
    Oldest,
    Largest,
    Smallest,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Verdicts {
    Approved,
    Changes,
    Required,
    None,
}

/// Everything the toolbar of a list page can choose.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Scope {
    pub kind: Kind,
    pub text: String,
    pub standing: Standing,
    pub part: Part,
    pub order: Order,
    pub author: Option<String>,
    pub assignee: Option<String>,
    pub labels: Vec<String>,
    pub drafts: Option<bool>,
    pub verdict: Option<Verdicts>,
    pub passing: Option<bool>,
    pub project: Option<i64>,
}

fn login(name: &str) -> Result<&str> {
    let plain = name.strip_prefix("app/").unwrap_or(name);
    check(
        !plain.is_empty()
            && plain.len() <= 80
            && plain
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b)),
        "Choose a GitHub login",
    )?;
    Ok(name)
}

impl Scope {
    #[must_use]
    pub fn new(kind: Kind) -> Self {
        Self {
            kind,
            order: if kind == Kind::Pull {
                Order::Ready
            } else {
                Order::Updated
            },
            ..Self::default()
        }
    }

    /// How many choices in the Filters menu differ from their defaults.
    #[must_use]
    pub fn chosen(&self) -> usize {
        [
            self.standing != Standing::Open,
            self.part != Part::All,
            self.author.is_some(),
            self.assignee.is_some(),
            !self.labels.is_empty(),
            self.drafts.is_some(),
            self.verdict.is_some(),
            self.passing.is_some(),
            self.project.is_some(),
        ]
        .into_iter()
        .filter(|on| *on)
        .count()
    }

    fn involvement(&self) -> Option<&'static str> {
        match self.part {
            Part::All => None,
            Part::Reviewing => Some("review-requested:@me"),
            Part::Authored => Some("author:@me"),
            Part::Assigned => Some("assignee:@me"),
            Part::Mentioned => Some("mentions:@me"),
        }
    }

    fn standing_terms(&self) -> &'static str {
        match (self.standing, self.kind) {
            (Standing::All, _) => "",
            (Standing::Open, _) => "is:open",
            (Standing::Merged, Kind::Pull) => "is:merged",
            (Standing::Closed, Kind::Pull) => "is:closed is:unmerged",
            (Standing::Closed | Standing::Merged, Kind::Issue) => "is:closed",
        }
    }

    fn pull_terms(&self, words: &mut Vec<String>) {
        if let Some(only) = self.drafts {
            words.push(format!("draft:{only}"));
        }
        if let Some(verdict) = self.verdict {
            words.push(format!(
                "review:{}",
                match verdict {
                    Verdicts::Approved => "approved",
                    Verdicts::Changes => "changes_requested",
                    Verdicts::Required => "required",
                    Verdicts::None => "none",
                }
            ));
        }
        if let Some(passing) = self.passing {
            words.push(format!(
                "status:{}",
                if passing { "success" } else { "failure" }
            ));
        }
    }

    /// The GitHub search for this scope over `repos`.
    pub(super) fn search(&self, repos: &[String]) -> Result<String> {
        let pulls = self.kind == Kind::Pull;
        let mut words = vec![if pulls { "is:pr" } else { "is:issue" }.to_owned()];
        words.push(self.standing_terms().to_owned());
        words.extend(self.involvement().map(str::to_owned));
        if let Some(name) = &self.author {
            words.push(format!("author:{}", login(name)?));
        }
        if let Some(name) = &self.assignee {
            words.push(format!("assignee:{}", login(name)?));
        }
        for label in self.labels.iter().take(10) {
            words.push(format!("label:\"{}\"", label.replace(['"', '\\'], "")));
        }
        if pulls {
            self.pull_terms(&mut words);
        }
        words.push(terms(self.text.trim(), pulls)?);
        words.push(
            match self.order {
                Order::Newest => "sort:created-desc",
                Order::Oldest => "sort:created-asc",
                _ => "sort:updated-desc",
            }
            .to_owned(),
        );
        words.extend(repos.iter().map(|repo| format!("repo:{repo}")));
        words.retain(|word| !word.is_empty());
        Ok(words.join(" "))
    }
}

/// One project folder whose `origin` is on github.com.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub repo: String,
    pub project: i64,
    pub name: String,
    pub root: String,
}

#[derive(Clone, Debug, Default)]
pub struct Board {
    pub viewer: String,
    pub sources: Vec<Source>,
    /// Repositories past the ones one search can hold.
    pub skipped: usize,
    pub rows: Vec<Item>,
    pub total: u64,
    /// Where the next page starts, while there is one.
    pub cursor: Option<String>,
}

const LIST: &str = "query($q:String!,$first:Int!,$after:String){viewer{login} \
search(query:$q,type:ISSUE,first:$first,after:$after){issueCount pageInfo{hasNextPage endCursor} nodes{__typename \
... on PullRequest{id number title url state isDraft createdAt updatedAt additions deletions changedFiles \
baseRefName headRefName mergeable reviewDecision author{__typename login avatarUrl(size:64)} \
repository{nameWithOwner isPrivate} labels(first:8){totalCount nodes{name color}} \
reviewRequests(first:20){nodes{requestedReviewer{__typename ... on User{login}}}} statusCheckRollup{state}} \
... on Issue{id number title url state stateReason createdAt updatedAt author{__typename login avatarUrl(size:64)} \
repository{nameWithOwner isPrivate} labels(first:8){totalCount nodes{name color}} \
assignees(first:5){nodes{login avatarUrl(size:64)}} comments{totalCount}}}}}";

impl Store {
    /// Every project folder with a github.com `origin`, first folder first.
    /// # Errors
    /// Requires a readable workspace.
    pub fn forge_sources(&self) -> Result<Vec<Source>> {
        let projects = self.snapshot()?.projects;
        let mut found: Vec<Source> = Vec::new();
        for project in projects.iter().take(256) {
            for root in project.roots.iter().take(16) {
                let Ok(remote) = git(Path::new(root), &["remote", "get-url", "origin"]) else {
                    continue;
                };
                let Some(repo) = origin_repo(&remote) else {
                    continue;
                };
                let known = found
                    .iter()
                    .any(|s| s.repo.eq_ignore_ascii_case(repo) && s.project == project.id);
                if !known && crate::alerts::repository(repo).is_ok() {
                    found.push(Source {
                        repo: repo.to_owned(),
                        project: project.id,
                        name: project.name.clone(),
                        root: root.clone(),
                    });
                }
            }
        }
        Ok(found)
    }

    /// One page of pull requests or issues. Reads GitHub through `gh`.
    /// # Errors
    /// Says whether `gh` is missing, signed out, limited or offline.
    pub fn forge_board(&self, scope: &Scope, after: Option<&str>) -> Answer<Board> {
        let sources = self.forge_sources()?;
        let mut repos: Vec<String> = Vec::new();
        for source in &sources {
            let wanted = scope.project.is_none_or(|id| id == source.project);
            if wanted && !repos.iter().any(|r| r.eq_ignore_ascii_case(&source.repo)) {
                repos.push(source.repo.clone());
            }
        }
        let skipped = repos.len().saturating_sub(REPOS);
        repos.truncate(REPOS);
        let mut board = Board {
            sources,
            skipped,
            ..Board::default()
        };
        if repos.is_empty() {
            return Ok(board);
        }
        let variables = json!({"q": scope.search(&repos)?, "first": PAGE, "after": after});
        let data = block(graph(LIST, variables, "/search"))?;
        board.viewer = text(&data, "/viewer/login");
        board.total = count(&data, "/search/issueCount");
        board.cursor = flag(&data, "/search/pageInfo/hasNextPage")
            .then(|| text(&data, "/search/pageInfo/endCursor"));
        board.rows = nodes(&data, "/search/nodes")
            .filter_map(|node| Item::read(node, &board.viewer))
            .filter(|item| item.kind == scope.kind)
            .collect();
        Ok(board)
    }
}

impl Board {
    /// The project a repository belongs to, preferring `wanted`.
    #[must_use]
    pub fn source(&self, repo: &str, wanted: Option<i64>) -> Option<&Source> {
        let mut matches = self
            .sources
            .iter()
            .filter(|s| s.repo.eq_ignore_ascii_case(repo));
        let first = matches.clone().next();
        matches.find(|s| Some(s.project) == wanted).or(first)
    }
}

/// A pasted github.com address of a pull request or issue.
/// # Errors
/// Rejects every other address.
pub fn address(url: &str) -> Answer<(Kind, String, u64)> {
    let bad = || Trouble::Other("This is not a GitHub pull request or issue address.".into());
    let path = url
        .trim()
        .strip_prefix("https://github.com/")
        .ok_or_else(bad)?;
    let mut parts = path.split(['/', '?', '#']);
    let (Some(owner), Some(name), Some(kind), Some(number)) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(bad());
    };
    let kind = match kind {
        "pull" => Kind::Pull,
        "issues" => Kind::Issue,
        _ => return Err(bad()),
    };
    let repo = crate::alerts::repository(&format!("{owner}/{name}")).map_err(|_| bad())?;
    let number = number.parse().ok().filter(|n| *n > 0).ok_or_else(bad)?;
    Ok((kind, repo, number))
}

#[cfg(test)]
mod tests {
    use super::{Order, Part, Scope, Standing, Verdicts, address};
    use crate::github::forge::Kind;
    use anyhow::Result;

    #[test]
    fn a_scope_becomes_one_search() -> Result<()> {
        let repos = ["a/b".to_owned(), "c/d".to_owned()];
        assert_eq!(
            Scope::new(Kind::Pull).search(&repos)?,
            "is:pr is:open sort:updated-desc repo:a/b repo:c/d"
        );
        let scope = Scope {
            text: "label:bug slow start".into(),
            standing: Standing::Closed,
            part: Part::Reviewing,
            order: Order::Oldest,
            author: Some("app/dependabot".into()),
            labels: vec!["needs \"care\"".into()],
            drafts: Some(false),
            verdict: Some(Verdicts::Changes),
            passing: Some(true),
            ..Scope::new(Kind::Pull)
        };
        assert_eq!(
            scope.search(&["a/b".to_owned()])?,
            "is:pr is:closed is:unmerged review-requested:@me author:app/dependabot \
             label:\"needs care\" draft:false review:changes_requested status:success \
             label:\"bug\" \"slow\" \"start\" sort:created-asc repo:a/b"
        );
        assert_eq!(scope.chosen(), 7);
        Ok(())
    }

    #[test]
    fn a_scope_cannot_leave_its_repositories() {
        let scope = Scope {
            text: "repo:other/place".into(),
            ..Scope::new(Kind::Issue)
        };
        assert!(scope.search(&["a/b".into()]).is_err());
        let scope = Scope {
            author: Some("x repo:other/place".into()),
            ..Scope::new(Kind::Issue)
        };
        assert!(scope.search(&["a/b".into()]).is_err());
    }

    #[test]
    fn a_pasted_address_opens_its_item() -> Result<()> {
        assert_eq!(
            address(" https://github.com/cli/cli/pull/12/files#x ")?,
            (Kind::Pull, "cli/cli".into(), 12)
        );
        assert_eq!(
            address("https://github.com/cli/cli/issues/3")?.0,
            Kind::Issue
        );
        for bad in [
            "https://github.com/cli/cli",
            "https://evil.com/cli/cli/pull/1",
            "https://github.com/cli/cli/pull/0",
            "https://github.com/cli/cli/commit/12",
        ] {
            assert!(address(bad).is_err(), "{bad}");
        }
        Ok(())
    }
}
