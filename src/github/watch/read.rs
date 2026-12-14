use super::{Location, Snapshot};
use crate::{Result, check, github, rpc};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize)]
struct Response {
    data: Data,
    #[serde(default)]
    errors: Vec<serde_json::Value>,
}

#[derive(Deserialize)]
struct Data {
    viewer: Identity,
    repository: Repo,
}

#[derive(Deserialize)]
struct Identity {
    id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Repo {
    name_with_owner: String,
    pull_request: Pull,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Pull {
    number: u64,
    title: String,
    state: String,
    is_draft: bool,
    head_ref_oid: String,
    mergeable: String,
    merge_queue_entry: Option<Identity>,
    comments: Page<Note>,
    reviews: Page<Note>,
    review_threads: Page<Discussion>,
    commits: Commits,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Page<T> {
    total_count: usize,
    nodes: Vec<T>,
}

impl<T> Page<T> {
    fn partial(&self) -> bool {
        self.total_count != self.nodes.len()
    }
}

#[derive(Deserialize)]
struct Discussion {
    comments: Page<Note>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Note {
    id: String,
    updated_at: String,
    viewer_did_author: bool,
    #[serde(default)]
    is_minimized: bool,
    #[serde(default)]
    state: String,
}

#[derive(Deserialize)]
struct Commits {
    nodes: [CommitNode; 1],
}

#[derive(Deserialize)]
struct CommitNode {
    commit: Commit,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Commit {
    oid: String,
    status_check_rollup: Option<Rollup>,
}

#[derive(Deserialize)]
struct Rollup {
    contexts: Page<Context>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Context {
    id: String,
    is_required: bool,
    #[serde(default)]
    status: String,
    conclusion: Option<String>,
    state: Option<String>,
}

impl Pull {
    fn status(&self) -> Result<&'static str> {
        match self.state.as_str() {
            "OPEN" if self.is_draft => Ok("draft"),
            "OPEN" => Ok("open"),
            "CLOSED" => Ok("closed"),
            "MERGED" => Ok("merged"),
            _ => Err(rpc::invalid("Invalid pull request state")),
        }
    }

    fn notes(&self, snapshot: &mut Snapshot) {
        snapshot.partial =
            self.comments.partial() || self.reviews.partial() || self.review_threads.partial();
        let discussions = self
            .review_threads
            .nodes
            .iter()
            .take(50)
            .flat_map(|thread| {
                snapshot.partial |= thread.comments.partial();
                thread.comments.nodes.iter().take(10)
            });
        let notes = self
            .comments
            .nodes
            .iter()
            .take(100)
            .chain(self.reviews.nodes.iter().take(100))
            .chain(discussions);
        for note in notes {
            if !note.viewer_did_author && !note.is_minimized {
                snapshot.notes.insert(
                    note.id.clone(),
                    (note.updated_at.clone(), note.state.clone()),
                );
            }
        }
    }
}

impl Snapshot {
    fn checks(&mut self, page: &Page<Context>) {
        self.partial |= page.partial();
        let mut required = false;
        let mut passed = !page.partial();
        for item in page.nodes.iter().take(100) {
            let result = match item.status.as_str() {
                "COMPLETED" => item.conclusion.as_deref(),
                "" => item.state.as_deref(),
                _ => None,
            };
            if matches!(
                result,
                Some("FAILURE" | "ERROR" | "TIMED_OUT" | "ACTION_REQUIRED" | "STARTUP_FAILURE")
            ) {
                self.failed.insert(item.id.clone());
            }
            if item.is_required {
                required = true;
                passed &= matches!(result, Some("SUCCESS" | "NEUTRAL" | "SKIPPED"));
            }
        }
        self.passed = required && passed;
    }
}

pub(super) struct Reading {
    pub title: String,
    pub status: &'static str,
    pub snapshot: Snapshot,
}

fn parse(item: &Location, text: &str) -> Result<Reading> {
    let response: Response = serde_json::from_str(text)?;
    let viewer = response.data.viewer.id;
    let repo = response.data.repository;
    let pr = repo.pull_request;
    let [node] = &pr.commits.nodes;
    check(
        response.errors.is_empty()
            && !viewer.is_empty()
            && item.repo.eq_ignore_ascii_case(&repo.name_with_owner)
            && item.number == pr.number
            && github::sha(&pr.head_ref_oid)
            && node.commit.oid == pr.head_ref_oid,
        "Incomplete or inconsistent GitHub review data",
    )?;
    let mut snapshot = Snapshot {
        viewer,
        head: pr.head_ref_oid.clone(),
        queued: pr.merge_queue_entry.is_some(),
        conflict: match pr.mergeable.as_str() {
            "CONFLICTING" => Some(true),
            "MERGEABLE" => Some(false),
            "UNKNOWN" => None,
            _ => return Err(rpc::invalid("Invalid merge status")),
        },
        notes: BTreeMap::new(),
        failed: BTreeSet::new(),
        passed: false,
        partial: false,
    };
    pr.notes(&mut snapshot);
    if let Some(rollup) = &node.commit.status_check_rollup {
        snapshot.checks(&rollup.contexts);
    }
    let mut title = pr.title.chars().take(512).collect();
    github::clean(&mut title);
    Ok(Reading {
        title,
        status: pr.status()?,
        snapshot,
    })
}

pub(super) fn fetch(item: &Location) -> Result<Reading> {
    let (owner, name) = item
        .repo
        .split_once('/')
        .ok_or_else(|| rpc::invalid("Invalid repository"))?;
    let request = serde_json::json!({
        "query":include_str!("query.graphql"),
        "variables":{"owner":owner,"name":name,"number":item.number}
    });
    let mut cmd = tokio::process::Command::new("gh");
    cmd.args(["api", "graphql", "--hostname", "github.com", "--input", "-"])
        .env("GH_PROMPT_DISABLED", "1")
        .env("GH_NO_UPDATE_NOTIFIER", "1");
    let text = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(rpc::exchange(cmd, Some(&request)))?;
    parse(item, &text)
}
