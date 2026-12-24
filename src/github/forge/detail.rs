//! Everything the detail view of one pull request or issue shows.
use super::{
    super::Method,
    gh::{Answer, Trouble, block, graph},
    item::{Item, Kind, Person, Phase, count, flag, nodes, one_line, person, seconds, text},
};
use crate::{Store, alerts::repository};
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckState {
    Running,
    Action,
    Passed,
    Failed,
    Cancelled,
    Skipped,
    Neutral,
}

impl CheckState {
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Running => "Running",
            Self::Action => "Awaiting action",
            Self::Passed => "Passed",
            Self::Failed => "Failed",
            Self::Cancelled => "Cancelled",
            Self::Skipped => "Skipped",
            Self::Neutral => "Neutral",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Check {
    pub name: String,
    pub detail: Option<String>,
    pub url: Option<String>,
    pub state: CheckState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoteKind {
    Comment,
    Reviewed,
    Approved,
    ChangesRequested,
    Dismissed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub id: String,
    pub author: Option<Person>,
    pub body: String,
    pub at: i64,
    pub url: String,
    pub kind: NoteKind,
    /// Hidden on GitHub as outdated, resolved or spam.
    pub hidden: bool,
}

/// A review conversation on one line of the diff.
#[derive(Clone, Debug, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Independent facts from GitHub"
)]
pub struct Remark {
    pub id: String,
    pub path: String,
    pub line: Option<u64>,
    /// The line is numbered as before the change.
    pub before: bool,
    pub resolved: bool,
    pub outdated: bool,
    pub can_resolve: bool,
    pub notes: Vec<Note>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Commit {
    pub short: String,
    pub title: String,
    pub author: Option<Person>,
    pub at: i64,
    pub url: String,
}

/// One reviewer and their latest review, or none while it is awaited.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reviewer {
    pub person: Person,
    pub outcome: Option<NoteKind>,
}

/// What GitHub lets the signed-in person do here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "One answer from GitHub for each action"
)]
pub struct Access {
    pub edit: bool,
    pub close: bool,
    pub reopen: bool,
    pub merge: bool,
    pub arm: bool,
    pub disarm: bool,
    pub delete_branch: bool,
    pub author: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub item: Item,
    pub viewer: String,
    pub body: String,
    pub access: Access,
    pub closed: Option<i64>,
    pub merged: Option<i64>,
    /// The full commit the branch points at.
    pub tip: String,
    pub branch: Option<String>,
    pub fork: bool,
    pub methods: Vec<Method>,
    pub armed: Option<Method>,
    pub reviewers: Vec<Reviewer>,
    /// The signed-in person's latest review.
    pub mine: Option<NoteKind>,
    pub checks: Vec<Check>,
    pub notes: Vec<Note>,
    pub remarks: Vec<Remark>,
    pub commits: Vec<Commit>,
    /// Pull requests that close this issue.
    pub linked: Vec<Item>,
    /// GitHub holds more conversation, checks or commits than this.
    pub partial: bool,
}

const PULL: &str = "query($owner:String!,$name:String!,$number:Int!){viewer{login} \
repository(owner:$owner,name:$name){viewerPermission mergeCommitAllowed squashMergeAllowed rebaseMergeAllowed \
autoMergeAllowed viewerDefaultMergeMethod item:pullRequest(number:$number){__typename id number title url state isDraft \
body createdAt updatedAt closedAt mergedAt additions deletions changedFiles baseRefName headRefName headRefOid \
isCrossRepository mergeable reviewDecision viewerCanUpdate viewerCanClose viewerCanReopen viewerDidAuthor \
viewerCanEnableAutoMerge viewerCanDisableAutoMerge viewerCanDeleteHeadRef headRef{id} autoMergeRequest{mergeMethod} \
author{__typename login avatarUrl(size:64)} repository{nameWithOwner isPrivate} \
labels(first:20){totalCount nodes{name color}} \
reviewRequests(first:20){nodes{requestedReviewer{__typename ... on User{login avatarUrl(size:64)} ... on Team{name}}}} \
latestReviews(first:20){nodes{state author{__typename login avatarUrl(size:64)}}} viewerLatestReview{state} \
statusCheckRollup{state contexts(first:100){totalCount nodes{__typename \
... on CheckRun{name status conclusion detailsUrl title checkSuite{workflowRun{workflow{name}}}} \
... on StatusContext{context state targetUrl description}}}} \
comments(last:60){totalCount nodes{id body createdAt url isMinimized author{__typename login avatarUrl(size:64)}}} \
reviews(last:60){totalCount nodes{id state body submittedAt url author{__typename login avatarUrl(size:64)}}} \
reviewThreads(last:60){totalCount nodes{id isResolved isOutdated path line originalLine diffSide viewerCanResolve \
viewerCanUnresolve comments(first:20){totalCount nodes{id body createdAt url author{__typename login avatarUrl(size:64)}}}}} \
commits(last:60){totalCount nodes{commit{abbreviatedOid messageHeadline committedDate url \
author{name user{login avatarUrl(size:64)}}}}}}}}";

const ISSUE: &str = "query($owner:String!,$name:String!,$number:Int!){viewer{login} \
repository(owner:$owner,name:$name){viewerPermission item:issue(number:$number){__typename id number title url state \
stateReason body createdAt updatedAt closedAt viewerCanUpdate viewerCanClose viewerCanReopen viewerDidAuthor \
author{__typename login avatarUrl(size:64)} repository{nameWithOwner isPrivate} \
labels(first:20){totalCount nodes{name color}} assignees(first:10){nodes{login avatarUrl(size:64)}} \
closedByPullRequestsReferences(first:10,includeClosedPrs:true){nodes{__typename id number title state isDraft url \
repository{nameWithOwner}}} \
comments(last:80){totalCount nodes{id body createdAt url isMinimized author{__typename login avatarUrl(size:64)}}}}}}";

fn note(node: &Value, at: &str, kind: NoteKind) -> Note {
    Note {
        id: text(node, "/id"),
        author: person(node.pointer("/author")),
        body: text(node, "/body"),
        at: seconds(&text(node, at)).unwrap_or_default(),
        url: text(node, "/url"),
        kind,
        hidden: flag(node, "/isMinimized"),
    }
}

fn outcome(state: &str) -> Option<NoteKind> {
    match state {
        "APPROVED" => Some(NoteKind::Approved),
        "CHANGES_REQUESTED" => Some(NoteKind::ChangesRequested),
        "COMMENTED" => Some(NoteKind::Reviewed),
        "DISMISSED" => Some(NoteKind::Dismissed),
        _ => None,
    }
}

fn check(node: &Value) -> Check {
    let link = |path| Some(text(node, path)).filter(|url| url.starts_with("https://"));
    let words = |value: String| Some(one_line(&value)).filter(|v| !v.is_empty());
    if text(node, "/__typename") == "StatusContext" {
        return Check {
            name: one_line(&text(node, "/context")),
            detail: words(text(node, "/description")),
            url: link("/targetUrl"),
            state: match text(node, "/state").as_str() {
                "SUCCESS" => CheckState::Passed,
                "FAILURE" | "ERROR" => CheckState::Failed,
                _ => CheckState::Running,
            },
        };
    }
    let state = match (
        text(node, "/status").as_str(),
        text(node, "/conclusion").as_str(),
    ) {
        ("COMPLETED", "SUCCESS") => CheckState::Passed,
        ("COMPLETED", "FAILURE" | "TIMED_OUT" | "STARTUP_FAILURE") => CheckState::Failed,
        ("COMPLETED", "CANCELLED" | "STALE") => CheckState::Cancelled,
        ("COMPLETED", "SKIPPED") => CheckState::Skipped,
        ("COMPLETED", "ACTION_REQUIRED") | ("WAITING", _) => CheckState::Action,
        ("COMPLETED", _) => CheckState::Neutral,
        _ => CheckState::Running,
    };
    let workflow = one_line(&text(node, "/checkSuite/workflowRun/workflow/name"));
    let name = one_line(&text(node, "/name"));
    Check {
        name: if workflow.is_empty() {
            name
        } else {
            format!("{workflow} / {name}")
        },
        detail: words(text(node, "/title")),
        url: link("/detailsUrl"),
        state,
    }
}

fn remark(node: &Value) -> Remark {
    let line = |path| node.pointer(path).and_then(Value::as_u64);
    let resolved = flag(node, "/isResolved");
    Remark {
        id: text(node, "/id"),
        path: one_line(&text(node, "/path")),
        line: line("/line").or(line("/originalLine")),
        before: text(node, "/diffSide") == "LEFT",
        resolved,
        outdated: flag(node, "/isOutdated"),
        can_resolve: flag(
            node,
            if resolved {
                "/viewerCanUnresolve"
            } else {
                "/viewerCanResolve"
            },
        ),
        notes: nodes(node, "/comments/nodes")
            .map(|n| note(n, "/createdAt", NoteKind::Comment))
            .collect(),
    }
}

fn commit(node: &Value) -> Commit {
    let user = person(node.pointer("/commit/author/user"));
    Commit {
        short: text(node, "/commit/abbreviatedOid"),
        title: one_line(&text(node, "/commit/messageHeadline")),
        author: user.or_else(|| person(node.pointer("/commit/author"))),
        at: seconds(&text(node, "/commit/committedDate")).unwrap_or_default(),
        url: text(node, "/commit/url"),
    }
}

fn reviewers(node: &Value) -> Vec<Reviewer> {
    let asked = nodes(node, "/reviewRequests/nodes").filter_map(|request| {
        Some(Reviewer {
            person: person(request.pointer("/requestedReviewer"))?,
            outcome: None,
        })
    });
    let mut found: Vec<Reviewer> = asked.collect();
    for review in nodes(node, "/latestReviews/nodes") {
        let Some(person) = person(review.pointer("/author")) else {
            continue;
        };
        if !found.iter().any(|r| r.person.login == person.login) {
            found.push(Reviewer {
                person,
                outcome: outcome(&text(review, "/state")),
            });
        }
    }
    found
}

fn method(name: &str) -> Option<Method> {
    match name {
        "MERGE" => Some(Method::Merge),
        "SQUASH" => Some(Method::Squash),
        "REBASE" => Some(Method::Rebase),
        _ => None,
    }
}

/// The allowed merge methods, the person's default first.
fn methods(repo: &Value) -> Vec<Method> {
    let mut allowed: Vec<_> = [
        ("/squashMergeAllowed", Method::Squash),
        ("/mergeCommitAllowed", Method::Merge),
        ("/rebaseMergeAllowed", Method::Rebase),
    ]
    .into_iter()
    .filter(|(path, _)| flag(repo, path))
    .map(|(_, method)| method)
    .collect();
    let first = method(&text(repo, "/viewerDefaultMergeMethod"));
    allowed.sort_by_key(|m| Some(*m) != first);
    allowed
}

impl Report {
    fn read(data: &Value) -> Option<Self> {
        let repo = data.pointer("/repository")?;
        let node = repo.pointer("/item")?;
        let viewer = text(data, "/viewer/login");
        let item = Item::read(node, &viewer)?;
        let writer = matches!(
            text(repo, "/viewerPermission").as_str(),
            "WRITE" | "MAINTAIN" | "ADMIN"
        );
        let kind = item.kind;
        let mut report = Self {
            viewer,
            body: text(node, "/body"),
            access: Access {
                edit: flag(node, "/viewerCanUpdate"),
                close: flag(node, "/viewerCanClose"),
                reopen: flag(node, "/viewerCanReopen"),
                author: flag(node, "/viewerDidAuthor"),
                ..Access::default()
            },
            closed: seconds(&text(node, "/closedAt")),
            notes: nodes(node, "/comments/nodes")
                .map(|n| note(n, "/createdAt", NoteKind::Comment))
                .collect(),
            partial: more(node, "/comments"),
            linked: nodes(node, "/closedByPullRequestsReferences/nodes")
                .filter_map(|n| Item::read(n, ""))
                .collect(),
            item,
            ..Self::default()
        };
        if kind == Kind::Pull {
            report.pull(repo, node, writer);
        }
        Some(report)
    }

    fn pull(&mut self, repo: &Value, node: &Value, writer: bool) {
        self.merged = seconds(&text(node, "/mergedAt"));
        self.tip = text(node, "/headRefOid");
        self.branch = Some(text(node, "/headRef/id")).filter(|id| !id.is_empty());
        self.fork = flag(node, "/isCrossRepository");
        self.methods = methods(repo);
        self.armed = method(&text(node, "/autoMergeRequest/mergeMethod"));
        self.access.merge = writer && !self.methods.is_empty();
        self.access.arm = flag(node, "/viewerCanEnableAutoMerge");
        self.access.disarm = flag(node, "/viewerCanDisableAutoMerge");
        self.access.delete_branch =
            flag(node, "/viewerCanDeleteHeadRef") && self.branch.is_some() && writer;
        self.reviewers = reviewers(node);
        self.mine = outcome(&text(node, "/viewerLatestReview/state"));
        self.checks = nodes(node, "/statusCheckRollup/contexts/nodes")
            .map(check)
            .collect();
        // A review without words only carries line comments, which show as threads.
        self.notes.extend(
            nodes(node, "/reviews/nodes")
                .filter_map(|n| Some(note(n, "/submittedAt", outcome(&text(n, "/state"))?)))
                .filter(|n| n.kind != NoteKind::Reviewed || !n.body.trim().is_empty()),
        );
        self.notes.sort_by_key(|n| n.at);
        self.remarks = nodes(node, "/reviewThreads/nodes").map(remark).collect();
        self.commits = nodes(node, "/commits/nodes").map(commit).collect();
        self.partial |= [
            "/reviews",
            "/reviewThreads",
            "/commits",
            "/statusCheckRollup/contexts",
        ]
        .iter()
        .any(|path| more(node, path));
    }

    /// How the checks stand, as T3 Code's tab bar says it.
    #[must_use]
    pub fn checks_line(&self) -> String {
        let total = self.checks.len();
        let some = |state| self.checks.iter().filter(|c| c.state == state).count();
        let (failed, running) = (
            some(CheckState::Failed),
            some(CheckState::Running).saturating_add(some(CheckState::Action)),
        );
        match (failed, running) {
            _ if total == 0 => "No checks reported".into(),
            (0, 0) => "All checks passed".into(),
            (0, n) => format!("{n} of {total} running"),
            (n, _) => format!("{n} of {total} failing"),
        }
    }

    #[must_use]
    pub fn open(&self) -> bool {
        self.item.phase.open()
    }

    /// The phase a pull request's ready button would leave.
    #[must_use]
    pub fn draft(&self) -> bool {
        self.item.phase == Phase::Draft
    }
}

fn more(node: &Value, path: &str) -> bool {
    let held = nodes(node, &format!("{path}/nodes")).count();
    count(node, &format!("{path}/totalCount")) > u64::try_from(held).unwrap_or(u64::MAX)
}

impl Store {
    /// Read one pull request or issue through `gh`.
    /// # Errors
    /// Says whether `gh` is missing, signed out, limited or offline.
    pub fn forge_report(&self, kind: Kind, repo: &str, number: u64) -> Answer<Report> {
        let repo = repository(repo)?;
        let (owner, name) = repo.split_once('/').unwrap_or_default();
        let query = match kind {
            Kind::Pull => PULL,
            Kind::Issue => ISSUE,
        };
        let variables = json!({"owner": owner, "name": name, "number": number});
        let data = block(graph(query, variables, "/repository/item"))?;
        Report::read(&data)
            .ok_or_else(|| Trouble::Other("GitHub sent an answer BooCode cannot read.".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::{CheckState, NoteKind, Report};
    use crate::github::{Method, forge::Phase};
    use anyhow::{Context, Result};
    use serde_json::json;

    #[test]
    fn a_pull_request_report_keeps_what_github_said() -> Result<()> {
        let who = r#"{"__typename":"User","login":"ana","avatarUrl":"https://x/y"}"#;
        let raw = r#"{"viewer":{"login":"me"},"repository":{"viewerPermission":"WRITE",
            "mergeCommitAllowed":true,"squashMergeAllowed":true,"rebaseMergeAllowed":false,
            "viewerDefaultMergeMethod":"MERGE","item":{"__typename":"PullRequest","id":"P","number":4,
            "title":"T","url":"https://github.com/a/b/pull/4","state":"OPEN","isDraft":true,"body":"B",
            "createdAt":"2026-12-23T10:00:00Z","updatedAt":"2026-12-23T10:00:00Z",
            "repository":{"nameWithOwner":"a/b"},"headRefOid":"abc","headRef":{"id":"R"},
            "viewerCanDeleteHeadRef":true,
            "reviewRequests":{"nodes":[{"requestedReviewer":{"__typename":"Team","name":"core"}}]},
            "latestReviews":{"nodes":[{"state":"APPROVED","author":WHO}]},
            "statusCheckRollup":{"state":"FAILURE","contexts":{"totalCount":3,"nodes":[
                {"__typename":"CheckRun","name":"lint","status":"COMPLETED","conclusion":"FAILURE",
                 "detailsUrl":"https://ci","checkSuite":{"workflowRun":{"workflow":{"name":"CI"}}}},
                {"__typename":"StatusContext","context":"deploy","state":"PENDING"}]}},
            "comments":{"totalCount":1,"nodes":[{"id":"c","body":"later","createdAt":"2026-12-23T12:00:00Z","author":WHO}]},
            "reviews":{"totalCount":2,"nodes":[
                {"id":"r","state":"COMMENTED","body":"","submittedAt":"2026-12-23T11:00:00Z","author":WHO},
                {"id":"s","state":"APPROVED","body":"","submittedAt":"2026-12-23T11:30:00Z","author":WHO}]},
            "reviewThreads":{"totalCount":1,"nodes":[{"id":"t","path":"a.rs","originalLine":9,"diffSide":"LEFT",
                "viewerCanResolve":true,"comments":{"totalCount":0,"nodes":[]}}]}}}}"#;
        let data = serde_json::from_str(&raw.replace("WHO", who))?;
        let report = Report::read(&data).context("no report")?;
        assert_eq!(report.item.phase, Phase::Draft);
        assert_eq!(report.methods, [Method::Merge, Method::Squash]);
        assert!(report.access.merge && report.access.delete_branch && !report.access.close);
        let checks: Vec<_> = report
            .checks
            .iter()
            .map(|c| (c.name.as_str(), c.state))
            .collect();
        assert_eq!(
            checks,
            [
                ("CI / lint", CheckState::Failed),
                ("deploy", CheckState::Running)
            ]
        );
        assert_eq!(report.checks_line(), "1 of 2 failing");
        let kinds: Vec<_> = report.notes.iter().map(|n| n.kind).collect();
        assert_eq!(kinds, [NoteKind::Approved, NoteKind::Comment]);
        let remark = report.remarks.first().context("no remark")?;
        assert_eq!(remark.line, Some(9));
        assert!(remark.before && remark.can_resolve);
        assert_eq!(report.reviewers.len(), 2);
        assert!(report.partial, "a third check was not sent");
        assert!(Report::read(&json!({"repository":{"item":null}})).is_none());
        Ok(())
    }
}
