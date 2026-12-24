use super::{Pull, Query, Section, check, invalid, repository, sha};
use crate::{Result, Store, rpc::exchange};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::process::Command;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Verdict {
    Approve,
    RequestChanges,
    Comment,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Method {
    Merge,
    Squash,
    Rebase,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Inline {
    pub path: String,
    pub line: u32,
    pub side: Side,
    pub body: String,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Side {
    Left,
    Right,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "action", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Publication {
    Issue {
        title: String,
        body: String,
    },
    Pull {
        title: String,
        body: String,
        base: String,
        head: String,
        #[serde(default)]
        draft: bool,
    },
    Comment {
        number: u64,
        body: String,
    },
    Review {
        number: u64,
        head: String,
        event: Verdict,
        body: String,
        #[serde(default)]
        comments: Vec<Inline>,
    },
    Merge {
        number: u64,
        head: String,
        method: Method,
    },
}

struct Write {
    path: String,
    payload: Value,
    method: &'static str,
}

fn valid_title(title: &str) -> bool {
    !title.trim().is_empty() && title.len() <= 256 && !title.chars().any(char::is_control)
}

fn message(body: &str, required: bool) -> Result<()> {
    check(
        body.len() <= 65536 && (!required || !body.trim().is_empty()) && !body.contains('\0'),
        "Check the GitHub message (64 KiB maximum)",
    )
}

impl Publication {
    fn request(&self) -> Result<Write> {
        let (path, payload) = match self {
            Self::Issue { title, body } => {
                check(valid_title(title), "Enter an issue title")?;
                message(body, false)?;
                ("issues".into(), json!({ "title":title,"body":body }))
            }
            Self::Pull {
                title,
                body,
                head,
                base,
                draft,
            } => {
                check(
                    valid_title(title) && valid_title(head) && valid_title(base) && head != base,
                    "Check the title, head and base branches",
                )?;
                message(body, false)?;
                (
                    "pulls".into(),
                    json!({"title":title,"body":body,"head":head,"base":base,"draft":draft}),
                )
            }
            Self::Comment { number, body } => {
                check(*number > 0, "Select an issue or pull request")?;
                message(body, true)?;
                (format!("issues/{number}/comments"), json!({"body":body}))
            }
            Self::Review {
                number,
                head,
                event,
                body,
                comments,
            } => {
                review_body(comments, body, *event)?;
                (
                    format!("pulls/{number}/reviews"),
                    json!({"event":event,"commit_id":head,"body":body,"comments":comments}),
                )
            }
            Self::Merge {
                number,
                head,
                method,
            } => {
                return Ok(Write {
                    path: format!("pulls/{number}/merge"),
                    method: "PUT",
                    payload: json!({"sha":head,"merge_method":method}),
                });
            }
        };
        Ok(Write {
            path,
            method: "POST",
            payload,
        })
    }
}

impl Store {
    pub(super) fn check_pull(&self, project: i64, folder: Option<&str>, pull: &Pull) -> Result<()> {
        check(sha(&pull.head), "Select the full pull request head")?;
        let q = Query {
            section: Section::Pr,
            number: pull.number,
            ..Query::default()
        };
        let page = self.github(project, folder, q, Some(&pull.repo))?;
        check(
            page.pull().as_ref() == Some(pull),
            "Pull request changed. Reload before continuing.",
        )
    }

    /// Submit one manually confirmed action to the selected repository, without retries.
    /// # Errors
    /// Fails for stale heads, changed origins, invalid requests or unconfirmed writes.
    pub fn github_publish(
        &self,
        project: i64,
        folder: Option<&str>,
        repo: &str,
        action: &Publication,
    ) -> Result<Value> {
        let repo = repository(repo)?;
        let request = action.request()?;
        check(
            serde_json::to_vec(&request.payload)?.len() <= 131_072,
            "GitHub submission exceeds 128 KiB",
        )?;
        check(
            self.github_repo(project, folder)? == repo,
            "GitHub origin changed. Reopen GitHub.",
        )?;
        if let Publication::Review { number, head, .. } | Publication::Merge { number, head, .. } =
            action
        {
            self.check_pull(
                project,
                folder,
                &Pull {
                    repo: repo.clone(),
                    number: *number,
                    head: head.clone(),
                },
            )?;
        }
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?
            .block_on(send(&repo, request))
    }
}

async fn send(repo: &str, request: Write) -> Result<Value> {
    let mut cmd = Command::new("gh");
    cmd.args([
        "api",
        "--hostname",
        "github.com",
        "--method",
        request.method,
        &format!("repos/{repo}/{}", request.path),
        "--input",
        "-",
        "--jq",
        "{id,number,merged,sha,state}",
    ])
    .env("GH_PROMPT_DISABLED", "1")
    .env("GH_NO_UPDATE_NOTIFIER", "1");
    let unknown = "GitHub did not confirm the action. Check the repository before retrying.";
    let reply = exchange(cmd, Some(&request.payload))
        .await
        .map_err(|_| invalid(unknown))?;
    let value: Value = serde_json::from_str(&reply).map_err(|_| invalid(unknown))?;
    if request.method == "PUT" {
        check(
            value.get("merged") == Some(&Value::Bool(true)),
            "GitHub did not merge this pull request",
        )?;
        let commit = crate::rpc::string(&value, "sha")?;
        check(sha(commit), unknown)?;
        return Ok(json!({"repo":repo,"merged":true,"sha":commit}));
    }
    let id = value
        .get("id")
        .and_then(Value::as_u64)
        .filter(|n| *n > 0)
        .ok_or_else(|| invalid(unknown))?;
    let number = value.get("number").and_then(Value::as_u64);
    Ok(json!({"repo":repo,"id":id,"number":number}))
}

fn review_body(comments: &[Inline], body: &str, event: Verdict) -> Result<()> {
    check(comments.len() <= 50, "Send up to 50 comments per review")?;
    for note in comments {
        check(
            valid_title(&note.path) && note.line > 0,
            "Check the inline comment location",
        )?;
        message(&note.body, true)?;
    }
    message(
        body,
        matches!(event, Verdict::RequestChanges)
            || (matches!(event, Verdict::Comment) && comments.is_empty()),
    )?;
    Ok(())
}

pub(crate) async fn file_issue(repo: &str, title: String, body: String) -> Result<i64> {
    let reply = send(repo, Publication::Issue { title, body }.request()?).await?;
    reply
        .get("number")
        .and_then(Value::as_i64)
        .filter(|n| *n > 0)
        .ok_or_else(|| invalid("Missing issue number. Check GitHub before retrying."))
}
