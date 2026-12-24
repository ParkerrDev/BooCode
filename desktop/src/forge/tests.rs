//! The pages driven by clicks against a made-up `gh`. Each test runs again in
//! a process whose PATH holds only that script and a few shell tools, so no
//! request can leave the computer.
use super::{Facet, Menu, Press, Tab, account};
use crate::{
    Panel, Studio,
    check::{click, wait_until},
    tests::workspace,
};
use anyhow::{Context, Result, ensure};
use omarchycode::{
    Store,
    github::forge::{Kind, Phase},
};
use rune::{Key, Runtime};
use serde_json::{Value, json};
use std::{
    os::unix::fs::{PermissionsExt, symlink},
    path::{Path, PathBuf},
    process::Command,
};

const GH: &str = r#"#!/bin/sh
set -eu
answer() {
  case "$1" in
  *mutation*)
    echo "$1" >>"$HOME/sent"
    if test -e "$HOME/refuse"; then
      echo '{"data":null,"errors":[{"message":"Base branch was modified"}]}'
      exit 1
    fi
    echo '{"data":{"mergePullRequest":{},"closePullRequest":{},"closeIssue":{},"addComment":{},"addPullRequestReview":{},"addPullRequestReviewThreadReply":{},"resolveReviewThread":{},"updatePullRequest":{}}}' ;;
  *is:issue*) cat "$HOME/issues.json" ;;
  *is:pr*) echo "$1" >>"$HOME/searches"; cat "$HOME/pulls.json" ;;
  *item:pullRequest*) cat "$HOME/pull.json" ;;
  *item:issue*) cat "$HOME/issue.json" ;;
  *) echo "$1" >>"$HOME/unexpected"; exit 1 ;;
  esac
}
if test -e "$HOME/signed-out" && test "$1" = api; then
  echo "To get started with GitHub CLI, please run:  gh auth login" >&2
  exit 4
fi
case "$*" in
--version) echo "gh version 2.80.0 (2026-01-01)" ;;
"auth status --hostname github.com --json hosts") cat "$HOME/status.json" ;;
"auth login --hostname github.com --web --skip-ssh-key")
  echo "! First copy your one-time code: AB12-CD34" >&2
  tries=0
  until test -e "$HOME/approved"; do
    tries=$((tries + 1))
    test $tries -lt 200
    sleep 0.05
  done
  cat "$HOME/two.json" >"$HOME/status.json" ;;
"auth switch "* | "auth logout "* | "pr checkout "*) echo "$*" >>"$HOME/calls" ;;
"api graphql --hostname github.com --input -") answer "$(cat)" ;;
"api --hostname github.com --method GET user") echo '{"login":"mira","name":"Mira Holm"}' ;;
"api --hostname github.com --method GET repos/harbor/app/pulls/128/files"*) cat "$HOME/files.json" ;;
"release view "*) exit 1 ;;
*) echo "$*" >>"$HOME/unexpected"; exit 1 ;;
esac
"#;

fn program(name: &str) -> Result<PathBuf> {
    ["/usr/bin", "/bin", "/usr/local/bin", "/opt/homebrew/bin"]
        .iter()
        .map(|dir| Path::new(dir).join(name))
        .find(|path| path.exists())
        .with_context(|| format!("{name} is not installed"))
}

fn write(home: &Path, name: &str, value: &Value) -> Result<()> {
    Ok(std::fs::write(home.join(name), value.to_string())?)
}

fn row(kind: &str, number: u64, title: &str) -> Value {
    let part = if kind == "Issue" { "issues" } else { "pull" };
    json!({"__typename": kind, "id": format!("ID{number}"), "number": number, "title": title,
        "url": format!("https://github.com/harbor/app/{part}/{number}"), "state": "OPEN",
        "createdAt": "2026-12-20T10:00:00Z", "updatedAt": "2026-12-22T10:00:00Z",
        "author": {"__typename": "User", "login": "tomas"},
        "repository": {"nameWithOwner": "harbor/app"}, "baseRefName": "main", "headRefName": "fix"})
}

fn detail(mut item: Value, more: &Value) -> Value {
    if let (Some(item), Some(more)) = (item.as_object_mut(), more.as_object()) {
        item.extend(more.clone());
    }
    json!({"data": {"viewer": {"login": "mira"}, "repository": {"viewerPermission": "WRITE",
        "mergeCommitAllowed": true, "squashMergeAllowed": true, "rebaseMergeAllowed": false,
        "viewerDefaultMergeMethod": "SQUASH", "item": item}}})
}

fn listed(rows: &[Value]) -> Value {
    json!({"data": {"viewer": {"login": "mira"}, "search": {"issueCount": rows.len(),
        "pageInfo": {"hasNextPage": false}, "nodes": rows}}})
}

fn status(logins: &[&str]) -> Value {
    let hosts: Vec<_> = logins
        .iter()
        .enumerate()
        .map(|(at, login)| {
            json!({"state": "success", "active": at == 0, "host": "github.com",
                "login": login, "tokenSource": "keyring"})
        })
        .collect();
    json!({"hosts": {"github.com": hosts}})
}

fn answers(home: &Path) -> Result<()> {
    let pull = row("PullRequest", 128, "Restore the draft");
    let issue = row("Issue", 127, "Selection is lost");
    write(
        home,
        "pulls.json",
        &listed(&[pull.clone(), row("PullRequest", 119, "Search offline")]),
    )?;
    write(home, "issues.json", &listed(std::slice::from_ref(&issue)))?;
    let rights =
        json!({"viewerCanUpdate": true, "viewerCanClose": true, "body": "Steps to see it"});
    write(home, "issue.json", &detail(issue, &rights))?;
    let rights = json!({"viewerCanUpdate": true, "viewerCanClose": true, "headRefOid": "abc123",
        "body": "What changed", "mergeable": "MERGEABLE",
        "reviewThreads": {"totalCount": 1, "nodes": [{"id": "T1", "path": "a.rs", "line": 2,
            "diffSide": "RIGHT", "viewerCanResolve": true, "comments": {"totalCount": 1, "nodes": [
                {"id": "c1", "body": "Why here?", "createdAt": "2026-12-21T10:00:00Z",
                 "author": {"__typename": "User", "login": "ines"}}]}}]}});
    write(home, "pull.json", &detail(pull, &rights))?;
    let files = json!([{"filename": "a.rs", "status": "modified", "additions": 1, "deletions": 1,
        "patch": "@@ -1,2 +1,2 @@\n one\n-two\n+three"}]);
    write(home, "files.json", &files)?;
    write(home, "status.json", &status(&["mira"]))?;
    write(home, "two.json", &status(&["mira", "bo"]))
}

/// Run `body` in a process that can only reach the made-up `gh`.
fn apart(name: &str, body: fn(&Path) -> Result<()>) -> Result<()> {
    if let Some(home) = std::env::var_os("FORGE_FIXTURE") {
        let home = PathBuf::from(home);
        ensure!(std::env::var_os("PATH").as_deref() == Some(home.join("bin").as_os_str()));
        ensure!(std::fs::read_to_string(home.join("bin/gh"))? == GH);
        body(&home)?;
        let odd = std::fs::read_to_string(home.join("unexpected")).unwrap_or_default();
        ensure!(odd.is_empty(), "unexpected gh calls: {odd}");
        return Ok(());
    }
    let dir = tempfile::tempdir()?;
    let bin = dir.path().join("bin");
    std::fs::create_dir(&bin)?;
    std::fs::write(bin.join("gh"), GH)?;
    std::fs::set_permissions(bin.join("gh"), std::fs::Permissions::from_mode(0o700))?;
    for tool in ["git", "cat", "sleep"] {
        symlink(program(tool)?, bin.join(tool))?;
    }
    answers(dir.path())?;
    let output = Command::new(std::env::current_exe()?)
        .args(["--exact", &format!("forge::tests::{name}"), "--nocapture"])
        .env_clear()
        .env("HOME", dir.path())
        .env("PATH", &bin)
        .env("FORGE_FIXTURE", dir.path())
        .output()?;
    ensure!(
        output.status.success(),
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(())
}

/// A workspace whose second project is the clone of `harbor/app`.
fn started(home: &Path, dir: &tempfile::TempDir) -> Result<(Runtime<Studio>, i64)> {
    let root = home.join("app");
    std::fs::create_dir(&root)?;
    for args in [
        vec!["init", "--quiet"],
        vec![
            "remote",
            "add",
            "origin",
            "https://github.com/harbor/app.git",
        ],
    ] {
        ensure!(
            Command::new("git")
                .current_dir(&root)
                .args(args)
                .status()?
                .success()
        );
    }
    let store = Store::at(dir.path())?;
    let project = store.project("Harbor", &[root.display().to_string()])?;
    let mut rt = workspace(dir, 1)?;
    rt.state.library_ui.interactive = true;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    Ok((rt, project))
}

fn sent(home: &Path) -> Result<Vec<Value>> {
    std::fs::read_to_string(home.join("sent"))
        .unwrap_or_default()
        .lines()
        .map(|line| Ok(serde_json::from_str(line)?))
        .collect()
}

fn at<'a>(value: &'a Value, path: &str) -> &'a str {
    value
        .pointer(path)
        .and_then(Value::as_str)
        .unwrap_or_default()
}

fn nth(calls: &[Value], at: usize) -> Result<&Value> {
    calls
        .get(at)
        .with_context(|| format!("call {at} is missing"))
}

fn idle(s: &Studio, kind: Kind) -> bool {
    let page = s.forge.page(kind);
    let quiet = |o: &super::Open| o.busy.is_none() && !o.loading && !o.reading_files;
    !page.loading && page.due.is_none() && page.open.as_ref().is_none_or(quiet)
}

fn settle(rt: &mut Runtime<Studio>, kind: Kind) -> Result<()> {
    wait_until(rt, |s| idle(s, kind))
}

fn opened(home: &Path, dir: &tempfile::TempDir) -> Result<(Runtime<Studio>, i64)> {
    let (mut rt, project) = started(home, dir)?;
    click(&mut rt, "pulls")?;
    settle(&mut rt, Kind::Pull)?;
    click(&mut rt, "forge-harbor/app-128")?;
    settle(&mut rt, Kind::Pull)?;
    ensure!(
        rt.state
            .forge
            .pulls
            .open
            .as_ref()
            .is_some_and(|o| o.report.is_some()),
        "{:?}",
        rt.state
            .forge
            .pulls
            .open
            .as_ref()
            .and_then(|o| o.error.clone())
    );
    Ok((rt, project))
}

/// Escape as the window gets it when nothing focused takes it.
fn escape(rt: &mut Runtime<Studio>) {
    rt.update(|s, tx| {
        s.key(&Key::Escape.into(), tx);
    });
    rt.frame(0.);
}

fn write_words(rt: &mut Runtime<Studio>, words: &str) {
    rt.frame(0.);
    rt.paste(words);
    rt.frame(0.);
}

#[test]
fn a_merge_is_sent_once_and_only_after_a_second_press() -> Result<()> {
    apart(
        "a_merge_is_sent_once_and_only_after_a_second_press",
        |home| {
            let dir = tempfile::tempdir()?;
            let (mut rt, _) = opened(home, &dir)?;
            assert_eq!(rt.state.panel, Some(Panel::Pulls));
            click(&mut rt, "forge-merge")?;
            let open = |rt: &Runtime<Studio>| {
                rt.state
                    .forge
                    .pulls
                    .open
                    .as_ref()
                    .map(|o| o.confirm.clone())
            };
            assert_eq!(open(&rt), Some(Some(Press::Merge)));
            escape(&mut rt);
            assert_eq!(open(&rt), Some(None), "Escape takes the question back");
            click(&mut rt, "forge-merge")?;
            click(&mut rt, "forge-tab-1")?;
            assert_eq!(open(&rt), Some(None), "another press takes it back too");
            assert_eq!(sent(home)?, [] as [Value; 0]);
            std::fs::write(home.join("refuse"), "")?;
            click(&mut rt, "forge-merge")?;
            click(&mut rt, "forge-merge")?;
            settle(&mut rt, Kind::Pull)?;
            let refused = rt
                .state
                .forge
                .pulls
                .open
                .as_ref()
                .and_then(|o| o.refused.clone());
            assert_eq!(refused.as_deref(), Some("Base branch was modified"));
            std::fs::remove_file(home.join("refuse"))?;
            click(&mut rt, "forge-merge")?;
            click(&mut rt, "forge-merge")?;
            settle(&mut rt, Kind::Pull)?;
            let calls = sent(home)?;
            assert_eq!(calls.len(), 2);
            let last = calls.last().context("no merge")?;
            assert!(at(last, "/query").contains("mergePullRequest(input"));
            assert_eq!(at(last, "/variables/input/pullRequestId"), "ID128");
            assert_eq!(at(last, "/variables/input/mergeMethod"), "SQUASH");
            assert_eq!(at(last, "/variables/input/expectedHeadOid"), "abc123");
            assert_eq!(rt.state.note.as_deref(), Some("Merged"));
            Ok(())
        },
    )
}

#[test]
fn comments_and_reviews_leave_only_when_sent() -> Result<()> {
    apart("comments_and_reviews_leave_only_when_sent", |home| {
        let dir = tempfile::tempdir()?;
        let (mut rt, _) = opened(home, &dir)?;
        click(&mut rt, "forge-composer")?;
        write_words(&mut rt, "Looks close");
        assert!(rt.state.forge.unsent());
        rt.update(|s, _| s.open_item(Kind::Pull, "harbor/app".into(), 119));
        let number = |rt: &Runtime<Studio>| rt.state.forge.pulls.open.as_ref().map(|o| o.number);
        assert_eq!(number(&rt), Some(128), "written words keep the item open");
        assert_eq!(sent(home)?, [] as [Value; 0]);
        click(&mut rt, "forge-send-comment")?;
        settle(&mut rt, Kind::Pull)?;
        assert!(!rt.state.forge.unsent());
        let calls = sent(home)?;
        assert_eq!(calls.len(), 1);
        assert_eq!(at(nth(&calls, 0)?, "/variables/input/body"), "Looks close");
        review_a_line(home, &mut rt)
    })
}

fn review_a_line(home: &Path, rt: &mut Runtime<Studio>) -> Result<()> {
    click(rt, "forge-tab-2")?;
    settle(rt, Kind::Pull)?;
    assert_eq!(
        rt.state.forge.pulls.open.as_ref().map(|o| o.tab),
        Some(Tab::Code)
    );
    click(rt, "forge-line-a.rs-new-2")?;
    write_words(rt, "Name this");
    click(rt, "forge-add-draft")?;
    assert_eq!(sent(home)?.len(), 1, "a line comment waits for the review");
    click(rt, "forge-composer")?;
    click(rt, "forge-verdict-2")?;
    click(rt, "forge-submit")?;
    settle(rt, Kind::Pull)?;
    let calls = sent(home)?;
    let review = calls.get(1).context("no review")?;
    assert!(at(review, "/query").contains("addPullRequestReview(input"));
    assert_eq!(at(review, "/variables/input/event"), "REQUEST_CHANGES");
    assert_eq!(at(review, "/variables/input/commitOID"), "abc123");
    assert_eq!(at(review, "/variables/input/threads/0/path"), "a.rs");
    assert_eq!(at(review, "/variables/input/threads/0/body"), "Name this");
    assert_eq!(
        review
            .pointer("/variables/input/threads/0/line")
            .and_then(Value::as_u64),
        Some(2)
    );
    assert!(!rt.state.forge.unsent());
    Ok(())
}

#[test]
fn conversations_and_the_title_are_answered_in_place() -> Result<()> {
    apart(
        "conversations_and_the_title_are_answered_in_place",
        |home| {
            let dir = tempfile::tempdir()?;
            let (mut rt, _) = opened(home, &dir)?;
            click(&mut rt, "forge-reply-T1")?;
            write_words(&mut rt, "To keep order");
            click(&mut rt, "forge-send-reply")?;
            settle(&mut rt, Kind::Pull)?;
            click(&mut rt, "forge-resolve-T1")?;
            settle(&mut rt, Kind::Pull)?;
            click(&mut rt, "forge-edit-title")?;
            write_words(&mut rt, " again");
            click(&mut rt, "forge-save-title")?;
            settle(&mut rt, Kind::Pull)?;
            click(&mut rt, "forge-edit-title")?;
            click(&mut rt, "forge-save-title")?;
            settle(&mut rt, Kind::Pull)?;
            let calls = sent(home)?;
            assert_eq!(calls.len(), 3, "an unchanged title is not sent");
            assert_eq!(
                at(
                    nth(&calls, 0)?,
                    "/variables/input/pullRequestReviewThreadId"
                ),
                "T1"
            );
            assert_eq!(
                at(nth(&calls, 0)?, "/variables/input/body"),
                "To keep order"
            );
            assert!(at(nth(&calls, 1)?, "/query").contains("resolveReviewThread(input"));
            assert!(at(nth(&calls, 2)?, "/variables/input/title").contains("again"));
            Ok(())
        },
    )
}

#[test]
fn filters_ask_github_again_and_escape_steps_out() -> Result<()> {
    apart("filters_ask_github_again_and_escape_steps_out", |home| {
        let dir = tempfile::tempdir()?;
        let (mut rt, _) = opened(home, &dir)?;
        click(&mut rt, "forge-filters")?;
        click(&mut rt, "forge-facet-Review")?;
        assert_eq!(
            rt.state.forge.pulls.menu,
            Some(Menu::Filters(Some(Facet::Review))),
            "the second menu opens beside the first"
        );
        click(&mut rt, "forge-choice-1")?;
        settle(&mut rt, Kind::Pull)?;
        let asked = std::fs::read_to_string(home.join("searches"))?;
        let last = asked.lines().last().context("no search")?;
        assert!(last.contains("is:pr is:open review:approved"), "{last}");
        assert!(last.contains("repo:harbor/app"), "{last}");
        for menu in [Some(Menu::Filters(None)), None] {
            // An open menu takes the key before the window does.
            rt.key(Key::Escape.into());
            rt.frame(0.);
            assert_eq!(rt.state.forge.pulls.menu, menu);
        }
        assert!(rt.state.forge.pulls.open.is_some());
        escape(&mut rt);
        assert!(rt.state.forge.pulls.open.is_none());
        assert_eq!(rt.state.panel, Some(Panel::Pulls));
        escape(&mut rt);
        assert_eq!(rt.state.panel, None);
        assert!(rt.find("github").is_none(), "one button opens the page");
        assert!(rt.find("pulls").is_some());
        Ok(())
    })
}

#[test]
fn an_issue_becomes_an_unsent_thread_in_its_project() -> Result<()> {
    apart("an_issue_becomes_an_unsent_thread_in_its_project", |home| {
        let dir = tempfile::tempdir()?;
        let (mut rt, project) = started(home, &dir)?;
        click(&mut rt, "issues")?;
        settle(&mut rt, Kind::Issue)?;
        assert_eq!(rt.state.panel, Some(Panel::Issues));
        click(&mut rt, "forge-harbor/app-127")?;
        settle(&mut rt, Kind::Issue)?;
        click(&mut rt, "forge-state")?;
        assert_eq!(
            sent(home)?,
            [] as [Value; 0],
            "the first press opens the choices"
        );
        click(&mut rt, "forge-state-done")?;
        settle(&mut rt, Kind::Issue)?;
        let calls = sent(home)?;
        assert_eq!(calls.len(), 1);
        assert_eq!(
            at(nth(&calls, 0)?, "/variables/input/stateReason"),
            "COMPLETED"
        );
        click(&mut rt, "forge-work")?;
        assert_eq!(rt.state.panel, None);
        assert_eq!(rt.state.active.target.project, project);
        assert_eq!(rt.state.active.target.thread, None);
        let words = &rt.state.active.draft.text;
        assert!(
            words.contains("https://github.com/harbor/app/issues/127"),
            "{words}"
        );
        assert!(rt.state.jobs.is_empty(), "nothing runs until it is sent");
        assert_eq!(sent(home)?.len(), 1);
        Ok(())
    })
}

#[test]
fn a_pull_request_is_checked_out_in_its_own_folder() -> Result<()> {
    apart("a_pull_request_is_checked_out_in_its_own_folder", |home| {
        let dir = tempfile::tempdir()?;
        let (mut rt, project) = opened(home, &dir)?;
        let phase = rt
            .state
            .forge
            .pulls
            .open
            .as_ref()
            .and_then(|o| Some(o.report.as_ref()?.item.phase));
        assert_eq!(phase, Some(Phase::Open));
        click(&mut rt, "forge-checkout")?;
        click(&mut rt, "forge-switch")?;
        wait_until(&mut rt, |s| s.active.target.project == project)?;
        assert_eq!(
            std::fs::read_to_string(home.join("calls"))?,
            "pr checkout 128 --repo harbor/app\n"
        );
        assert_eq!(sent(home)?, [] as [Value; 0]);
        Ok(())
    })
}

#[test]
fn signing_in_shows_a_code_and_signing_out_asks() -> Result<()> {
    apart("signing_in_shows_a_code_and_signing_out_asks", |home| {
        let dir = tempfile::tempdir()?;
        write(home, "status.json", &json!({"hosts": {}}))?;
        std::fs::write(home.join("signed-out"), "")?;
        let (mut rt, _) = started(home, &dir)?;
        click(&mut rt, "pulls")?;
        settle(&mut rt, Kind::Pull)?;
        click(&mut rt, "forge-sign-in")?;
        wait_until(&mut rt, |s| {
            s.forge.account.profile.is_some() && !s.forge.account.reading
        })?;
        click(&mut rt, "github-sign-in")?;
        wait_until(&mut rt, |s| s.forge.account.code.is_some())?;
        let code = |a: &account::State| a.code.as_ref().map(|c| c.code.clone());
        assert_eq!(code(&rt.state.forge.account).as_deref(), Some("AB12-CD34"));
        click(&mut rt, "github-cancel")?;
        assert_eq!(code(&rt.state.forge.account), None);
        click(&mut rt, "github-sign-in")?;
        wait_until(&mut rt, |s| s.forge.account.code.is_some())?;
        std::fs::remove_file(home.join("signed-out"))?;
        std::fs::write(home.join("approved"), "")?;
        wait_until(&mut rt, |s| {
            let a = &s.forge.account;
            a.waiting.is_none()
                && !a.reading
                && matches!(&a.profile, Some(Ok(p)) if p.active().is_some())
        })?;
        change_accounts(home, &mut rt)
    })
}

fn change_accounts(home: &Path, rt: &mut Runtime<Studio>) -> Result<()> {
    let calm = |s: &Studio| !s.forge.account.busy && !s.forge.account.reading;
    let calls = || std::fs::read_to_string(home.join("calls")).unwrap_or_default();
    click(rt, "github-use-bo")?;
    wait_until(rt, calm)?;
    assert_eq!(calls(), "auth switch --hostname github.com --user bo\n");
    click(rt, "github-sign-out")?;
    click(rt, "github-keep")?;
    assert_eq!(rt.state.forge.account.leaving, None);
    assert_eq!(calls().lines().count(), 1, "asking signs nobody out");
    click(rt, "github-sign-out")?;
    click(rt, "github-leave")?;
    wait_until(rt, calm)?;
    assert_eq!(
        calls().lines().last(),
        Some("auth logout --hostname github.com --user mira")
    );
    Ok(())
}
