//! Writes to GitHub. Each runs once, when a person pressed its button.
use super::{
    super::{Method, publish::Verdict},
    gh::{Answer, Trouble, block, graph},
    item::text,
};
use crate::{Store, check};
use serde_json::{Value, json};

/// A comment on one line of the diff, held until the review is submitted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Draft {
    pub path: String,
    pub line: u64,
    pub before: bool,
    pub body: String,
}

/// One action on the pull request, issue or review thread with this GitHub id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    ClosePull(String),
    ReopenPull(String),
    /// Closed as completed, or as not planned.
    CloseIssue(String, bool),
    ReopenIssue(String),
    Ready(String),
    ToDraft(String),
    /// Merge only while the branch still points at this commit.
    Merge(String, Method, String),
    Arm(String, Method, String),
    Disarm(String),
    Comment(String, String),
    Review {
        id: String,
        tip: String,
        verdict: Verdict,
        body: String,
        lines: Vec<Draft>,
    },
    Reply(String, String),
    Resolve(String, bool),
    PullTitle(String, String),
    PullBody(String, String),
    IssueTitle(String, String),
    IssueBody(String, String),
    DeleteBranch(String),
    Revert(String),
}

/// What GitHub confirmed. A revert opens a new pull request.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Done {
    pub url: Option<String>,
}

fn words(body: &str) -> crate::Result<&str> {
    let body = body.trim();
    check(!body.is_empty(), "Write something first")?;
    size(body)
}

fn size(body: &str) -> crate::Result<&str> {
    check(
        body.len() <= 65_536 && !body.contains('\0'),
        "Keep this under 64 KiB",
    )?;
    Ok(body)
}

fn heading(title: &str) -> crate::Result<&str> {
    let title = title.trim();
    check(
        !title.is_empty() && title.chars().count() <= 256 && !title.chars().any(char::is_control),
        "Enter a title of up to 256 characters",
    )?;
    Ok(title)
}

fn verb(method: Method) -> &'static str {
    match method {
        Method::Merge => "MERGE",
        Method::Squash => "SQUASH",
        Method::Rebase => "REBASE",
    }
}

fn review(verdict: Verdict, body: &str, lines: &[Draft]) -> crate::Result<Vec<Value>> {
    size(body)?;
    let silent = body.trim().is_empty();
    check(
        !silent || matches!(verdict, Verdict::Approve) || !lines.is_empty(),
        "Summarize your review or add line comments",
    )?;
    check(lines.len() <= 100, "Send up to 100 line comments at a time")?;
    lines
        .iter()
        .map(|draft| {
            Ok(json!({
                "path": draft.path,
                "line": draft.line,
                "side": if draft.before { "LEFT" } else { "RIGHT" },
                "body": words(&draft.body)?,
            }))
        })
        .collect()
}

impl Act {
    /// The mutation and its input.
    fn request(&self) -> crate::Result<(&'static str, Value)> {
        Ok(match self {
            Self::ClosePull(id) => ("closePullRequest", json!({"pullRequestId": id})),
            Self::ReopenPull(id) => ("reopenPullRequest", json!({"pullRequestId": id})),
            Self::CloseIssue(id, done) => {
                let reason = if *done { "COMPLETED" } else { "NOT_PLANNED" };
                ("closeIssue", json!({"issueId": id, "stateReason": reason}))
            }
            Self::ReopenIssue(id) => ("reopenIssue", json!({"issueId": id})),
            Self::Ready(id) => (
                "markPullRequestReadyForReview",
                json!({"pullRequestId": id}),
            ),
            Self::ToDraft(id) => ("convertPullRequestToDraft", json!({"pullRequestId": id})),
            Self::Merge(id, method, tip) => (
                "mergePullRequest",
                json!({"pullRequestId": id, "mergeMethod": verb(*method), "expectedHeadOid": tip}),
            ),
            Self::Arm(id, method, tip) => (
                "enablePullRequestAutoMerge",
                json!({"pullRequestId": id, "mergeMethod": verb(*method), "expectedHeadOid": tip}),
            ),
            Self::Disarm(id) => ("disablePullRequestAutoMerge", json!({"pullRequestId": id})),
            Self::DeleteBranch(id) => ("deleteRef", json!({"refId": id})),
            Self::Revert(id) => ("revertPullRequest", json!({"pullRequestId": id})),
            _ => return self.written(),
        })
    }

    /// The actions that carry something the person wrote.
    fn written(&self) -> crate::Result<(&'static str, Value)> {
        Ok(match self {
            Self::Comment(id, body) => {
                ("addComment", json!({"subjectId": id, "body": words(body)?}))
            }
            Self::Review {
                id,
                tip,
                verdict,
                body,
                lines,
            } => (
                "addPullRequestReview",
                json!({"pullRequestId": id, "commitOID": tip, "event": verdict,
                    "body": body.trim(), "threads": review(*verdict, body, lines)?}),
            ),
            Self::Reply(id, body) => (
                "addPullRequestReviewThreadReply",
                json!({"pullRequestReviewThreadId": id, "body": words(body)?}),
            ),
            Self::Resolve(id, true) => ("resolveReviewThread", json!({"threadId": id})),
            Self::Resolve(id, false) => ("unresolveReviewThread", json!({"threadId": id})),
            Self::PullTitle(id, title) => (
                "updatePullRequest",
                json!({"pullRequestId": id, "title": heading(title)?}),
            ),
            Self::PullBody(id, body) => (
                "updatePullRequest",
                json!({"pullRequestId": id, "body": size(body)?}),
            ),
            Self::IssueTitle(id, title) => {
                ("updateIssue", json!({"id": id, "title": heading(title)?}))
            }
            Self::IssueBody(id, body) => ("updateIssue", json!({"id": id, "body": size(body)?})),
            _ => return Err(crate::rpc::invalid("Unknown GitHub action")),
        })
    }
}

/// `closeIssue` takes a `CloseIssueInput`.
fn document(name: &str) -> String {
    let mut letters = name.chars();
    let kind: String = letters
        .next()
        .into_iter()
        .flat_map(char::to_uppercase)
        .chain(letters)
        .collect();
    let answer = if name == "revertPullRequest" {
        "revertPullRequest{url}"
    } else {
        "clientMutationId"
    };
    format!("mutation($input:{kind}Input!){{{name}(input:$input){{{answer}}}}}")
}

impl Store {
    /// Send one action to GitHub, without retries.
    /// # Errors
    /// Reports GitHub's own refusal, or that it did not confirm the action.
    pub fn forge_act(&self, act: &Act) -> Answer<Done> {
        let (name, input) = act.request()?;
        let path = format!("/{name}");
        let data =
            block(graph(&document(name), json!({"input": input}), &path)).map_err(|trouble| {
                match trouble {
                    Trouble::Slow | Trouble::Offline => Trouble::Other(
                        "GitHub did not confirm this. Check it on GitHub before trying again."
                            .into(),
                    ),
                    other => other,
                }
            })?;
        let url = text(&data, "/revertPullRequest/revertPullRequest/url");
        Ok(Done {
            url: url.starts_with("https://github.com/").then_some(url),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{Act, Draft, document};
    use crate::github::{Method, Verdict};
    use anyhow::Result;
    use serde_json::json;

    #[test]
    fn a_merge_is_pinned_to_the_commit_on_screen() -> Result<()> {
        let act = Act::Merge("P".into(), Method::Squash, "abc".into());
        let (name, input) = act.request()?;
        assert_eq!(name, "mergePullRequest");
        assert_eq!(
            input,
            json!({"pullRequestId": "P", "expectedHeadOid": "abc", "mergeMethod": "SQUASH"})
        );
        assert_eq!(
            document(name),
            "mutation($input:MergePullRequestInput!){mergePullRequest(input:$input){clientMutationId}}"
        );
        Ok(())
    }

    #[test]
    fn a_review_needs_words_unless_it_approves() -> Result<()> {
        let act = |verdict, body: &str, lines| Act::Review {
            id: "P".into(),
            tip: "abc".into(),
            verdict,
            body: body.into(),
            lines,
        };
        assert!(act(Verdict::Comment, " ", vec![]).request().is_err());
        assert!(act(Verdict::RequestChanges, "", vec![]).request().is_err());
        assert!(act(Verdict::Approve, "", vec![]).request().is_ok());
        let line = Draft {
            path: "a.rs".into(),
            line: 3,
            before: true,
            body: "Why?".into(),
        };
        let (_, input) = act(Verdict::Comment, "", vec![line]).request()?;
        assert_eq!(input.get("event"), Some(&json!("COMMENT")));
        assert_eq!(input.pointer("/threads/0/side"), Some(&json!("LEFT")));
        assert!(Act::Comment("P".into(), "\n".into()).request().is_err());
        assert!(Act::PullTitle("P".into(), " ".into()).request().is_err());
        Ok(())
    }
}
