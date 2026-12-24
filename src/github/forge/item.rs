//! One pull request or issue as the lists show it.
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    Pull,
    Issue,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Open,
    Draft,
    Merged,
    /// A closed pull request, or an issue closed without a reason.
    Closed,
    Completed,
    /// Not planned or a duplicate.
    Dropped,
}

impl Phase {
    #[must_use]
    pub fn open(self) -> bool {
        matches!(self, Self::Open | Self::Draft)
    }

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Open => "Open",
            Self::Draft => "Draft",
            Self::Merged => "Merged",
            Self::Closed => "Closed",
            Self::Completed => "Closed as completed",
            Self::Dropped => "Closed as not planned",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rollup {
    Passing,
    Failing,
    Pending,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Approved,
    ChangesRequested,
    ReviewRequired,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Person {
    pub login: String,
    pub avatar: Option<String>,
    pub bot: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Label {
    pub name: String,
    pub color: Option<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Item {
    pub kind: Kind,
    pub id: String,
    pub repo: String,
    pub private: bool,
    pub number: u64,
    pub title: String,
    pub url: String,
    pub phase: Phase,
    pub author: Option<Person>,
    pub labels: Vec<Label>,
    /// Labels GitHub counted beyond the ones it sent.
    pub more_labels: usize,
    pub created: i64,
    pub updated: i64,
    /// The signed-in person was asked for a review.
    pub asked: bool,
    pub conflicting: bool,
    pub base: String,
    pub head: String,
    pub added: u64,
    pub removed: u64,
    pub files: u64,
    pub checks: Option<Rollup>,
    pub verdict: Option<Verdict>,
    pub assignees: Vec<Person>,
    pub comments: u64,
}

/// What an open pull request waits on, in T3 Code's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wait {
    ChecksFailing,
    Conflicts,
    ChangesRequested,
    Draft,
    YourReview,
    ChecksRunning,
    ReviewRequired,
    Ready,
    Approved,
    ChecksPassing,
}

impl Item {
    #[must_use]
    pub fn wait(&self) -> Option<Wait> {
        if !self.phase.open() || self.kind == Kind::Issue {
            return None;
        }
        if self.checks == Some(Rollup::Failing) {
            return Some(Wait::ChecksFailing);
        }
        if self.conflicting {
            return Some(Wait::Conflicts);
        }
        if self.verdict == Some(Verdict::ChangesRequested) {
            return Some(Wait::ChangesRequested);
        }
        if self.phase == Phase::Draft {
            return Some(Wait::Draft);
        }
        if self.asked {
            return Some(Wait::YourReview);
        }
        match (self.checks, self.verdict) {
            (Some(Rollup::Pending), _) => Some(Wait::ChecksRunning),
            (_, Some(Verdict::ReviewRequired)) => Some(Wait::ReviewRequired),
            (Some(_), Some(Verdict::Approved)) => Some(Wait::Ready),
            (None, Some(Verdict::Approved)) => Some(Wait::Approved),
            (Some(_), _) => Some(Wait::ChecksPassing),
            (None, _) => None,
        }
    }

    pub(super) fn read(node: &Value, viewer: &str) -> Option<Self> {
        let kind = match text(node, "/__typename").as_str() {
            "PullRequest" => Kind::Pull,
            "Issue" => Kind::Issue,
            _ => return None,
        };
        let mut item = Self {
            kind,
            id: text(node, "/id"),
            repo: text(node, "/repository/nameWithOwner"),
            private: flag(node, "/repository/isPrivate"),
            number: count(node, "/number"),
            title: one_line(&text(node, "/title")),
            url: text(node, "/url"),
            phase: phase(kind, node),
            author: person(node.pointer("/author")),
            labels: labels(node),
            created: seconds(&text(node, "/createdAt")).unwrap_or_default(),
            updated: seconds(&text(node, "/updatedAt")).unwrap_or_default(),
            ..Self::default()
        };
        if item.number == 0 || item.repo.is_empty() {
            return None;
        }
        let known = u64::try_from(item.labels.len()).unwrap_or_default();
        let hidden = count(node, "/labels/totalCount").saturating_sub(known);
        item.more_labels = usize::try_from(hidden).unwrap_or_default();
        if kind == Kind::Issue {
            item.assignees = nodes(node, "/assignees/nodes")
                .filter_map(|n| person(Some(n)))
                .collect();
            item.comments = count(node, "/comments/totalCount");
            return Some(item);
        }
        item.pull(node, viewer);
        Some(item)
    }

    fn pull(&mut self, node: &Value, viewer: &str) {
        self.conflicting = text(node, "/mergeable") == "CONFLICTING";
        self.base = text(node, "/baseRefName");
        self.head = text(node, "/headRefName");
        self.added = count(node, "/additions");
        self.removed = count(node, "/deletions");
        self.files = count(node, "/changedFiles");
        self.checks = match text(node, "/statusCheckRollup/state").as_str() {
            "SUCCESS" => Some(Rollup::Passing),
            "FAILURE" | "ERROR" => Some(Rollup::Failing),
            "PENDING" | "EXPECTED" => Some(Rollup::Pending),
            _ => None,
        };
        self.verdict = match text(node, "/reviewDecision").as_str() {
            "APPROVED" => Some(Verdict::Approved),
            "CHANGES_REQUESTED" => Some(Verdict::ChangesRequested),
            "REVIEW_REQUIRED" => Some(Verdict::ReviewRequired),
            _ => None,
        };
        self.asked = nodes(node, "/reviewRequests/nodes")
            .any(|request| text(request, "/requestedReviewer/login").eq_ignore_ascii_case(viewer));
    }
}

fn phase(kind: Kind, node: &Value) -> Phase {
    match (kind, text(node, "/state").as_str()) {
        (Kind::Pull, "MERGED") => Phase::Merged,
        (Kind::Pull, "CLOSED") => Phase::Closed,
        (Kind::Pull, _) if flag(node, "/isDraft") => Phase::Draft,
        (Kind::Issue, "CLOSED") => match text(node, "/stateReason").as_str() {
            "NOT_PLANNED" | "DUPLICATE" => Phase::Dropped,
            "COMPLETED" => Phase::Completed,
            _ => Phase::Closed,
        },
        _ => Phase::Open,
    }
}

pub(super) fn text(node: &Value, path: &str) -> String {
    node.pointer(path)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

pub(super) fn count(node: &Value, path: &str) -> u64 {
    node.pointer(path)
        .and_then(Value::as_u64)
        .unwrap_or_default()
}

pub(super) fn flag(node: &Value, path: &str) -> bool {
    node.pointer(path).and_then(Value::as_bool) == Some(true)
}

pub(super) fn nodes<'a>(node: &'a Value, path: &str) -> impl Iterator<Item = &'a Value> {
    node.pointer(path)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .take(200)
}

/// Titles reach the terminal, the sidebar and prompts: keep them on one line
/// and drop what can reorder text.
pub(super) fn one_line(value: &str) -> String {
    let clean: String = value
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .filter(|c| {
            !c.is_control() && !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
        .take(500)
        .collect();
    clean.trim().to_owned()
}

pub(super) fn person(node: Option<&Value>) -> Option<Person> {
    let node = node.filter(|n| !n.is_null())?;
    let login = text(node, "/login");
    let name = if login.is_empty() {
        text(node, "/name")
    } else {
        login
    };
    if name.is_empty() {
        return None;
    }
    let avatar = text(node, "/avatarUrl");
    Some(Person {
        bot: text(node, "/__typename") == "Bot",
        login: one_line(&name),
        avatar: avatar.starts_with("https://").then_some(avatar),
    })
}

pub(super) fn labels(node: &Value) -> Vec<Label> {
    nodes(node, "/labels/nodes")
        .map(|label| Label {
            name: one_line(&text(label, "/name")),
            color: u32::from_str_radix(&text(label, "/color"), 16).ok(),
        })
        .filter(|label| !label.name.is_empty())
        .collect()
}

/// Seconds since 1970 for one of GitHub's timestamps.
#[must_use]
pub fn seconds(stamp: &str) -> Option<i64> {
    use time::{OffsetDateTime, format_description::well_known::Rfc3339};
    OffsetDateTime::parse(stamp, &Rfc3339)
        .ok()
        .map(OffsetDateTime::unix_timestamp)
}

/// T3 Code's relative time: `just now`, `5m ago`, `3h ago`, `2d ago`.
#[must_use]
pub fn elapsed(now: i64, then: i64) -> String {
    let age = now.saturating_sub(then).max(0);
    match age {
        0..60 => "just now".into(),
        60..3_600 => format!("{}m ago", age / 60),
        3_600..86_400 => format!("{}h ago", age / 3_600),
        _ => format!("{}d ago", age / 86_400),
    }
}

#[cfg(test)]
mod tests {
    use super::{Item, Kind, Phase, Rollup, Verdict, Wait, elapsed};
    use anyhow::{Context, Result};
    use serde_json::json;

    #[test]
    fn a_pull_request_node_becomes_a_row() -> Result<()> {
        let node = json!({"__typename":"PullRequest","id":"P","number":7,"title":"Fix\nit \u{202e}now",
            "url":"https://github.com/a/b/pull/7","state":"OPEN","isDraft":false,
            "createdAt":"2026-12-23T10:00:00Z","updatedAt":"2026-12-23T12:00:00Z",
            "mergeable":"CONFLICTING","reviewDecision":"APPROVED","additions":3,"deletions":1,
            "author":{"login":"ana","avatarUrl":"http://plain"},
            "repository":{"nameWithOwner":"a/b","isPrivate":true},
            "labels":{"totalCount":3,"nodes":[{"name":"bug","color":"ff0000"}]},
            "reviewRequests":{"nodes":[{"requestedReviewer":{"login":"ME"}}]},
            "statusCheckRollup":{"state":"SUCCESS"}});
        let item = Item::read(&node, "me").context("no row")?;
        assert_eq!(item.title, "Fix it now");
        assert_eq!((item.kind, item.phase), (Kind::Pull, Phase::Open));
        assert_eq!(item.more_labels, 2);
        assert!(item.asked && item.private && item.conflicting);
        assert_eq!(item.author.context("no author")?.avatar, None);
        assert!(Item::read(&json!({"__typename":"User"}), "me").is_none());
        Ok(())
    }

    #[test]
    fn a_row_names_the_first_thing_it_waits_on() {
        let item = |checks, verdict| Item {
            checks,
            verdict,
            ..Item::default()
        };
        let both = item(Some(Rollup::Failing), Some(Verdict::ChangesRequested));
        assert_eq!(both.wait(), Some(Wait::ChecksFailing));
        assert_eq!(
            item(Some(Rollup::Passing), Some(Verdict::Approved)).wait(),
            Some(Wait::Ready)
        );
        assert_eq!(
            item(Some(Rollup::Pending), Some(Verdict::Approved)).wait(),
            Some(Wait::ChecksRunning)
        );
        assert_eq!(item(None, None).wait(), None);
        let merged = Item {
            phase: Phase::Merged,
            ..both
        };
        assert_eq!(merged.wait(), None);
    }

    #[test]
    fn ages_are_short() {
        assert_eq!(elapsed(100, 90), "just now");
        assert_eq!(elapsed(10_000, 9_000), "16m ago");
        assert_eq!(elapsed(90_000, 0), "1d ago");
        assert_eq!(elapsed(0, 50), "just now");
    }
}
