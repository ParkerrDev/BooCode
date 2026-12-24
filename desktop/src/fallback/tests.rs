use super::{
    Input,
    switch::{Plan, Probe},
};
use crate::{
    Change, Studio,
    check::{click, open},
    samples::sample_usage_state,
    worker::{Done, Submission},
};
use anyhow::{Context, Result};
use omarchycode::{Store, Target, fallback::Mode, notices::Kind};
use rune::Runtime;
use std::os::unix::fs::PermissionsExt;

struct Fake {
    signed_in: &'static [&'static str],
    out: bool,
}

impl Probe for Fake {
    fn signed_in(&self, _: &Store, account: &str) -> std::result::Result<bool, String> {
        Ok(self.signed_in.contains(&account))
    }

    fn still_out(&self, _: &Store, _: &str) -> bool {
        self.out
    }
}

/// Three Codex accounts, signed in as far as their files say.
fn accounts(root: &std::path::Path, data: &std::path::Path) -> Result<()> {
    let names = ["Main", "Away", "Spare"];
    for name in names {
        std::fs::create_dir(root.join(name))?;
        std::fs::write(root.join(name).join("auth.json"), "{}")?;
    }
    let args = "exec --skip-git-repo-check --sandbox workspace-write -"
        .split(' ')
        .collect::<Vec<_>>();
    let profiles = names.map(|name| {
        serde_json::json!({"name":name,"command":"codex","args":args,"home":root.join(name)})
    });
    std::fs::write(
        data.join("providers.json"),
        serde_json::to_vec(&profiles.to_vec())?,
    )?;
    Ok(())
}

fn three(dir: &tempfile::TempDir) -> Result<(Store, i64)> {
    accounts(dir.path(), dir.path())?;
    let store = Store::at(dir.path())?;
    let id = store.thread(1, "Main", None)?;
    store.save_layout(&[id])?;
    Ok((store, id))
}

/// The send from the open pane, planned as if Main had refused a turn.
fn spent(rt: &mut Runtime<Studio>) -> Result<Plan> {
    let limit = omarchycode::fallback::Limit {
        at: crate::limits::now(),
        until: None,
    };
    rt.state.data.fallback.limits.insert("Main".into(), limit);
    let input = Submission::new(&rt.state.active, "Carry on".into());
    match rt.state.send_change(input) {
        Change::Fallback(plan) => Ok(*plan),
        _ => anyhow::bail!("no fallback planned: {:?}", rt.state.current_order()),
    }
}

#[test]
fn a_send_skips_a_signed_out_account_and_says_why() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (store, id) = three(&dir)?;
    let mut rt = open(&dir, (1420., 900.))?;
    let plan = spent(&mut rt)?;
    let probe = Fake {
        signed_in: &["Spare"],
        out: true,
    };
    let Done::Switched(thread, account, input) = plan.apply_with(&store, &probe)? else {
        anyhow::bail!("not switched");
    };
    assert_eq!((thread, account.as_str()), (id, "Spare"));
    assert_eq!(input.prompt, "Carry on");
    assert_eq!(store.thread_by_id(id)?.provider, "Spare");
    let notes = store.fallback_notes(id)?;
    let note = &notes.first().context("note")?.body;
    assert!(
        note.starts_with("Switched to Spare. Main is out of usage."),
        "{note}"
    );
    assert!(note.contains("Away is signed out."), "{note}");
    Ok(())
}

#[test]
fn a_send_stays_when_no_account_can_take_it_or_usage_is_back() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (store, id) = three(&dir)?;
    let mut rt = open(&dir, (1420., 900.))?;
    let nobody = Fake {
        signed_in: &[],
        out: true,
    };
    let plan = spent(&mut rt)?;
    assert!(matches!(plan.apply_with(&store, &nobody)?, Done::Start(t, _) if t == id));
    let mut plan = spent(&mut rt)?;
    plan.confirm = true;
    let back = Fake {
        signed_in: &["Away", "Spare"],
        out: false,
    };
    assert!(matches!(plan.apply_with(&store, &back)?, Done::Start(t, _) if t == id));
    assert_eq!(store.thread_by_id(id)?.provider, "Main");
    assert_eq!(store.fallback_notes(id)?.len(), 0);
    Ok(())
}

#[test]
fn off_and_delegated_and_unlimited_sends_do_not_move() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (_store, id) = three(&dir)?;
    let mut rt = open(&dir, (1420., 900.))?;
    let plain = |s: &Studio| {
        matches!(
            s.send_change(Submission::new(&s.active, "Go".into())),
            Change::Start(..)
        )
    };
    assert!(plain(&rt.state));
    spent(&mut rt)?;
    assert!(!plain(&rt.state));
    rt.state.data.fallback.settings.mode = Mode::Off;
    assert!(plain(&rt.state));
    rt.state.data.fallback.settings.mode = Mode::Automatic;
    let threads = &mut rt.state.data.overview.threads;
    threads
        .iter_mut()
        .find(|t| t.id == id)
        .context("thread")?
        .parent = Some(id);
    assert!(plain(&rt.state));
    // An account taken off the picker is not used either.
    let threads = &mut rt.state.data.overview.threads;
    threads
        .iter_mut()
        .find(|t| t.id == id)
        .context("thread")?
        .parent = None;
    rt.state
        .data
        .overview
        .providers
        .retain(|p| p.name == "Main");
    assert!(plain(&rt.state));
    Ok(())
}

#[test]
fn accounts_rank_by_model_and_usage_left() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    store.save_layout(&[store.thread(1, "Codex", None)?])?;
    let mut rt = open(&dir, (1420., 900.))?;
    rt.update(|s, _| sample_usage_state(s));
    let order = rt.state.current_order();
    let usable: Vec<_> = order
        .usable("Codex")
        .map(|e| e.candidate.account.as_str())
        .collect();
    assert_eq!(usable.first(), Some(&"Studio"), "{order:#?}");
    let codex = order.get("Codex").context("Codex")?;
    assert!(codex.reason.starts_with("Out of usage, resets in"));
    let travel = order.get("Travel").context("Travel")?;
    assert!(travel.reason.contains("Nearly out"), "{}", travel.reason);
    Ok(())
}

#[test]
fn an_account_that_cannot_be_checked_joins_only_by_hand() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    store.save_layout(&[store.thread(1, "Codex", None)?])?;
    let mut rt = open(&dir, (1420., 900.))?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    let listed = |s: &Studio| {
        let order = &s.data.fallback.settings.accounts;
        order.iter().any(|n| n == "Brainshell")
    };
    rt.update(|s, tx| s.fallback_input(Input::Mode(Mode::Manual), tx));
    crate::check::wait_until(&mut rt, |s| {
        !s.pending.write && s.data.fallback.settings.mode == Mode::Manual
    })?;
    assert!(!listed(&rt.state));
    let order = rt.state.current_order();
    assert!(
        !order
            .usable("")
            .any(|e| e.candidate.account == "Brainshell")
    );
    rt.update(|s, tx| s.fallback_input(Input::Earlier("Brainshell".into()), tx));
    crate::check::wait_until(&mut rt, |s| !s.pending.write && listed(s))?;
    let order = rt.state.current_order();
    assert!(
        order
            .usable("")
            .any(|e| e.candidate.account == "Brainshell")
    );
    Ok(())
}

#[test]
fn the_users_order_starts_as_the_automatic_one_and_moves() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (store, _) = three(&dir)?;
    let path = dir.path().join("providers.json");
    let mut list: Vec<serde_json::Value> = serde_json::from_slice(&std::fs::read(&path)?)?;
    list.push(serde_json::json!({"name":"Other","command":"claude","args":["-p"]}));
    std::fs::write(&path, serde_json::to_vec(&list)?)?;
    let mut rt = open(&dir, (1420., 900.))?;
    rt.update(|s, tx| {
        s.setup(std::sync::Arc::new(|| {}));
        s.open_limits(tx);
        tx.settle();
    });
    rt.frame(0.);
    rt.update(|_, tx| {
        tx.scroll_to_bottom("settings-Usage");
        tx.settle();
    });
    rt.frame(0.);
    click(&mut rt, "fallback-manual")?;
    crate::check::wait_until(&mut rt, |s| {
        !s.pending.write && s.data.fallback.settings.mode == Mode::Manual
    })?;
    let saved = store.fallback_state()?.settings;
    assert_eq!(saved.accounts, ["Main", "Away", "Spare", "Other"]);
    // The accounts of a provider move together.
    rt.update(|s, tx| s.fallback_input(Input::Later("Spare".into()), tx));
    crate::check::wait_until(&mut rt, |s| {
        !s.pending.write
            && s.data
                .fallback
                .settings
                .accounts
                .first()
                .map(String::as_str)
                == Some("Other")
    })?;
    assert_eq!(rt.state.panel, Some(crate::Panel::Settings));
    let order = store.fallback_state()?.settings.accounts;
    assert_eq!(order, ["Other", "Main", "Away", "Spare"]);
    Ok(())
}

/// A `codex` whose Main account is out of usage and whose Away is signed out.
const CODEX: &str = r#"#!/usr/bin/env python3
import json, os, sys
home = os.path.basename(os.environ["CODEX_HOME"])
assert "app-server" in sys.argv
def send(**data):
    print(json.dumps(data), flush=True)
for line in sys.stdin:
    data = json.loads(line)
    method = data["method"]
    if method == "initialized":
        continue
    result = {}
    if method == "account/read":
        account = dict(type="chatgpt", email="test@example.org", planType="plus")
        result = dict(account=None if home == "Away" else account)
    elif method == "thread/start":
        result = dict(thread=dict(id="t"))
    elif method == "turn/start":
        with open(os.path.join(os.environ["HOME"], "turns"), "a") as log:
            log.write(home + "\n")
        send(id=data["id"], result=dict(turn=dict(id="turn")))
        if home == "Main":
            error = dict(message="You have hit your usage limit.", codexErrorInfo="usageLimitExceeded")
            if os.path.exists(os.path.join(os.environ["HOME"], "nobody")):
                error = dict(message="Main is signed out. Sign in once and send it again.")
            turn = dict(id="turn", status="failed", error=error)
        else:
            send(method="item/completed", params=dict(threadId="t", turnId="turn",
                 item=dict(type="agentMessage", text="Done on " + home)))
            turn = dict(id="turn", status="completed")
        send(method="turn/completed", params=dict(threadId="t", turn=turn))
        break
    send(id=data["id"], result=result)
"#;

/// Runs again as a child whose only `codex` is the stand-in above.
#[test]
fn a_turn_refused_for_usage_continues_on_the_next_account() -> Result<()> {
    if let Some(root) = std::env::var_os("FALLBACK_FIXTURE") {
        return continue_fixture(std::path::Path::new(&root));
    }
    let dir = tempfile::tempdir()?;
    child(
        &dir,
        "a_turn_refused_for_usage_continues_on_the_next_account",
    )
}

/// `ChatGPT` in the browser says so when its window has nobody signed in.
#[test]
fn a_turn_that_met_a_signed_out_account_continues_on_the_next_one() -> Result<()> {
    if let Some(root) = std::env::var_os("FALLBACK_FIXTURE") {
        return signed_out_fixture(std::path::Path::new(&root));
    }
    let dir = tempfile::tempdir()?;
    std::fs::write(dir.path().join("nobody"), "")?;
    let name = "a_turn_that_met_a_signed_out_account_continues_on_the_next_one";
    child(&dir, name)
}

fn child(dir: &tempfile::TempDir, name: &str) -> Result<()> {
    let bin = dir.path().join("bin");
    std::fs::create_dir(&bin)?;
    std::fs::write(bin.join("codex"), CODEX)?;
    std::fs::set_permissions(bin.join("codex"), std::fs::Permissions::from_mode(0o700))?;
    let output = std::process::Command::new(std::env::current_exe()?)
        .args([
            "--exact",
            &format!("fallback::tests::{name}"),
            "--nocapture",
        ])
        .env_clear()
        .env("HOME", dir.path())
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .env("FALLBACK_FIXTURE", dir.path())
        .output()?;
    anyhow::ensure!(
        output.status.success(),
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(())
}

/// Sends one message to Main and waits until Spare has answered it.
fn answered_on_spare(root: &std::path::Path) -> Result<(tempfile::TempDir, Runtime<Studio>, i64)> {
    let data = tempfile::tempdir_in(root)?;
    accounts(root, data.path())?;
    let store = Store::at(data.path())?;
    let origin = store.thread(1, "Main", None)?;
    store.save_layout(&[origin])?;
    let mut rt = open(&data, (1420., 900.))?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    click(&mut rt, "pane-1/prompt")?;
    rt.paste("Fix the parser");
    rt.frame(0.);
    click(&mut rt, "pane-1/send")?;
    let replied = |s: &Studio| {
        s.jobs.is_empty()
            && s.active.target.thread != Some(origin)
            && s.data.histories.values().any(|h| {
                h.messages
                    .iter()
                    .any(|m| m.role == "assistant" && m.body == "Done on Spare")
            })
    };
    crate::tests::pump_until(&mut rt, replied)
        .with_context(|| format!("{:?}", store.messages(origin)))?;
    Ok((data, rt, origin))
}

fn signed_out_fixture(root: &std::path::Path) -> Result<()> {
    let (data, rt, origin) = answered_on_spare(root)?;
    let store = Store::at(data.path())?;
    assert_eq!(rt.state.active.provider, "Spare");
    let moved = rt.state.active.target.thread.context("thread")?;
    let notes = store.fallback_notes(moved)?;
    let note = &notes.first().context("note")?.body;
    assert!(note.contains("Main is signed out"), "{note}");
    // It has usage left, so nothing waits for a reset.
    assert!(!store.fallback_state()?.limits.contains_key("Main"));
    let said = store.messages(origin)?;
    let error = said.iter().find(|m| m.role == "error").context("error")?;
    assert!(rt.state.sign_in_again("Main", error).is_some());
    Ok(())
}

fn continue_fixture(root: &std::path::Path) -> Result<()> {
    let (data, mut rt, origin) = answered_on_spare(root)?;
    let store = Store::at(data.path())?;
    let moved = rt.state.active.target.thread.context("thread")?;
    assert_eq!(rt.state.active.provider, "Spare");
    assert_eq!(
        std::fs::read_to_string(root.join("turns"))?,
        "Main\nSpare\n"
    );
    let note = store.fallback_notes(moved)?;
    let note = &note.first().context("note")?.body;
    assert!(note.contains("Main is out of usage"), "{note}");
    assert!(note.contains("Away is signed out."), "{note}");
    assert_ne!(store.fallback_notes(origin)?.len(), 0);
    assert!(store.fallback_state()?.limits.contains_key("Main"));
    crate::tests::pump_until(&mut rt, |s| {
        [Kind::Limit, Kind::Switch, Kind::Finished]
            .iter()
            .all(|k| s.data.notices.iter().any(|n| n.kind == *k))
    })?;
    // The next message to Main moves before it is sent.
    rt.update(move |s, tx| {
        s.select(
            Target {
                project: 1,
                thread: Some(origin),
                parent: None,
            },
            tx,
        );
    });
    crate::tests::pump_until(&mut rt, |s| {
        s.pending.read == crate::RequestState::Idle && s.data.histories.contains_key(&origin)
    })?;
    assert_eq!(rt.state.active.provider, "Main");
    let input = Submission::new(&rt.state.active, "And the tests".into());
    assert!(matches!(rt.state.send_change(input), Change::Fallback(_)));
    Ok(())
}
