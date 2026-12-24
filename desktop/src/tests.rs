use super::{
    Store, Studio,
    check::{click, open, open_models},
};
use anyhow::{Context, Result};
use rune::Runtime;
use tempfile::TempDir;

pub(crate) fn fixture(dir: &TempDir, panes: usize, n: i64) -> Result<Runtime<Studio>> {
    drop(workspace(dir, panes)?);
    let db = rusqlite::Connection::open(dir.path().join("state.db"))?;
    db.create_scalar_function(
        "reusable",
        1,
        rusqlite::functions::FunctionFlags::SQLITE_DETERMINISTIC,
        |_| Ok(true),
    )?;
    let tx = db.unchecked_transaction()?;
    for thread in 1..=panes {
        for i in 1..=n {
            tx.execute(
                "INSERT INTO messages(thread,role,body) VALUES(?1,'user',?2),(?1,'assistant',?3)",
                rusqlite::params![
                    i64::try_from(thread)?,
                    format!("Prompt {i}"),
                    format!("Reply {i}")
                ],
            )?;
        }
    }
    tx.commit()?;
    let mut rt = open(dir, (1420., 900.))?;
    frames(&mut rt);
    Ok(rt)
}

fn frames(rt: &mut Runtime<Studio>) {
    for _ in 0..7 {
        rt.frame(0.05);
    }
}

pub(crate) fn workspace(dir: &TempDir, threads: usize) -> Result<Runtime<Studio>> {
    let profiles = r#"[{"name":"Echo","command":"cat","args":[]},{"name":"Count","command":"wc","args":["-w"]}]"#;
    std::fs::write(dir.path().join("providers.json"), profiles)?;
    let store = Store::at(dir.path())?;
    let project = store
        .snapshot()?
        .projects
        .first()
        .context("no default project")?
        .id;
    let ids = (0..threads)
        .map(|_| store.thread(project, "Echo", None))
        .collect::<omarchycode::Result<Vec<_>>>()?;
    store.save_layout(&ids)?;
    open(dir, (1420., 900.))
}

fn drag(rt: &mut Runtime<Studio>, key: &str, dx: f32, dy: f32) -> Result<()> {
    let (x, y) = rt.find(key).context("divider not visible")?;
    rt.pointer_down(x, y);
    rt.pointer_move(x + dx, y + dy);
    rt.frame(0.);
    rt.pointer_up(x + dx, y + dy);
    rt.update(|_, tx| tx.settle());
    rt.frame(0.);
    Ok(())
}

#[test]
fn resizing_retains_slot_gaps_and_unsent_drafts_after_restart() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 1)?;
    for _ in 0..3 {
        click(&mut rt, "split")?;
    }
    click(&mut rt, "pane-2/close")?;
    click(&mut rt, "pane-4/prompt")?;
    rt.paste("Unsent");
    rt.frame(0.);
    let (before, _) = rt.find("columns-top").context("column")?;
    let (_, above) = rt.find("rows").context("row")?;
    drag(&mut rt, "columns-top", 100., 0.)?;
    drag(&mut rt, "rows", 0., 65.)?;
    rt.update(Studio::quit);
    drop(rt);
    let mut rt = open(&dir, (1420., 900.))?;
    let (after, _) = rt.find("columns-top").context("column")?;
    let (_, below) = rt.find("rows").context("row")?;
    assert!(after > before + 90., "horizontal {before} to {after}");
    assert!(below > above + 55., "vertical {above} to {below}");
    assert!(rt.find("pane-2/prompt").is_none());
    assert!(rt.find("pane-3/prompt").is_some());
    rt.paste(" after reopen");
    rt.frame(0.);
    assert_eq!(rt.state.active.number, 4);
    assert_eq!(rt.state.active.draft.text, "Unsent after reopen");
    Ok(())
}

#[test]
fn unreadable_session_is_not_overwritten_when_closing() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("desktop-1.json");
    std::fs::write(&path, b"{invalid")?;
    let mut rt = workspace(&dir, 1)?;
    rt.paste("Do not discard");
    rt.frame(0.);
    rt.update(Studio::quit);
    rt.frame(0.);
    click(&mut rt, "cancel")?;
    assert_eq!(rt.state.active.draft.text, "Do not discard");
    assert_eq!(std::fs::read(path)?, b"{invalid");
    Ok(())
}

#[test]
fn switching_threads_and_reopening_keeps_both_parked_and_new_drafts() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 1)?;
    rt.paste("Unsent follow-up");
    rt.frame(0.);
    click(&mut rt, "new")?;
    rt.paste("Unsent task");
    rt.frame(0.);
    rt.update(Studio::quit);
    drop(rt);
    let mut restored = open(&dir, (1100., 800.))?;
    assert_eq!(restored.state.active.draft.text, "Unsent task");
    click(&mut restored, "thread-1")?;
    assert_eq!(restored.state.active.draft.text, "Unsent follow-up");
    click(&mut restored, "new")?;
    assert_eq!(restored.state.active.draft.text, "Unsent task");
    Ok(())
}

fn settle_write(rt: &mut Runtime<Studio>) -> Result<()> {
    for _ in 0..200 {
        rt.update(|studio, tx| {
            studio.poll(0., tx);
        });
        rt.frame(0.);
        if !rt.state.pending.write
            && !rt.state.pending.search
            && rt.state.pending.history == super::RequestState::Idle
            && rt.state.pending.read == super::RequestState::Idle
        {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    anyhow::bail!("Workspace change timed out")
}

pub(crate) fn pump_until(
    rt: &mut Runtime<Studio>,
    condition: impl Fn(&Studio) -> bool,
) -> Result<()> {
    for _ in 0..900 {
        rt.update(|studio, tx| {
            studio.poll(0., tx);
        });
        rt.frame(0.);
        if condition(&rt.state) {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    anyhow::bail!(
        "Timed out waiting for the desk. Last notice {:?}",
        rt.state.note
    )
}

fn start_four_agents(rt: &mut Runtime<Studio>) -> Result<()> {
    for n in 1..=4 {
        click(rt, &format!("pane-{n}/prompt"))?;
        if n == 2 {
            rt.state.attach_files(vec!["/tmp/review.png".into()]);
            pump_until(rt, |s| !s.pending.write)?;
            assert_eq!(rt.state.active.files.len(), 1, "{:?}", rt.state.note);
            std::fs::remove_file("/tmp/review.png")?;
        }
        rt.paste(format!("task-{n}"));
        rt.frame(0.);
        rt.try_click(&format!("pane-{n}/send"))?;
        assert!(
            rt.state.pending.write,
            "{:?} {:?}",
            rt.state.note, rt.state.active.draft.text
        );
        pump_until(rt, |s| s.jobs.contains_key(&n))?;
    }
    Ok(())
}

#[test]
#[ignore = "bin/check-agents --desktop supplies a private network and four isolated Codex profiles"]
fn four_installed_agents_in_rune() -> Result<()> {
    use std::path::Path;
    anyhow::ensure!(
        std::env::current_exe()? == Path::new("/desktop-test") && Path::new("/check.py").is_file(),
        "Use bin/check-agents with --desktop"
    );
    let store = Store::open()?;
    store.save_layout(&[1, 2, 3, 4])?;
    let make = || live_runtime(&store);
    let mut rt = make();
    start_four_agents(&mut rt)?;
    pump_until(&mut rt, |s| {
        s.jobs.len() == 4 && Path::new("/tmp/all-active").is_file()
    })?;
    running_tool(&mut rt)?;
    let position = if std::env::var_os("OC_TEST_HISTORY").is_some() {
        Some(older_while_running(&mut rt)?)
    } else {
        None
    };
    click(&mut rt, "pane-1/prompt")?;
    rt.paste("keep");
    rt.frame(0.);
    let (before, _) = rt.find("columns-top").context("columns")?;
    drag(&mut rt, "columns-top", 74., 0.)?;
    click(&mut rt, "pane-2/maximize")?;
    assert!(rt.find("pane-4/prompt").is_none());
    click(&mut rt, "pane-2/stop")?;
    pump_until(&mut rt, |s| s.jobs.len() == 3 && !s.jobs.contains_key(&2))?;
    assert_eq!(store.inspect(2)?.status, "stopped");
    click(&mut rt, "pane-2/maximize")?;
    click(&mut rt, "pane-2/close")?;
    assert_eq!(rt.state.jobs.len(), 3);
    std::fs::write("/tmp/closed", "")?;
    pump_until(&mut rt, |s| {
        s.jobs.is_empty() && s.pending.layout == super::RequestState::Idle
    })?;
    saved_tool(&mut rt, &store)?;
    rt.update(Studio::quit);
    drop(rt);
    let mut rt = make();
    settle_write(&mut rt)?;
    assert_eq!(rt.state.ids(), [1, 3, 4]);
    assert_eq!(rt.state.pane(1).context("first")?.draft.text, "keep");
    let (after, _) = rt.find("columns-top").context("restored columns")?;
    assert!(after > before + 40.);
    if let Some((key, position)) = position {
        let (_, actual) = rt.scroll_offset_f64(&key).context("restored history")?;
        assert!((actual - position).abs() < 2., "{actual} from {position}");
    }
    installed_organizer(&mut rt, &store)
}

fn running_tool(rt: &mut Runtime<Studio>) -> Result<()> {
    use omarchycode::ToolState;
    pump_until(rt, |s| {
        s.jobs.get(&3).is_some_and(|j| {
            j.live
                .tools
                .front()
                .is_some_and(|t| t.state == ToolState::Running)
        })
    })?;
    assert!(rt.find("active-tool-3").is_some());
    assert!(rt.find("active-tool-2").is_none());
    click(rt, "working-tools-3")?;
    assert!(rt.find("live-tools-3-0").is_some());
    std::fs::write("/project/checked", "")?;
    pump_until(rt, |s| {
        s.jobs.get(&3).is_some_and(|j| {
            j.live
                .tools
                .front()
                .is_some_and(|t| t.state != ToolState::Running)
        })
    })?;
    let live = &rt.state.jobs.get(&3).context("third job")?.live;
    assert_eq!(live.tools.len(), 1);
    let call = live.tools.front().context("finished shell call")?;
    assert_eq!(call.state, ToolState::Completed, "{call:?}");
    assert!(call.elapsed_ms.is_some());
    assert!(rt.find("live-tools-3-0").is_some());
    assert!(rt.find("live-tools-3-1").is_none());
    Ok(())
}

fn saved_tool(rt: &mut Runtime<Studio>, store: &Store) -> Result<()> {
    let (page, _) = store.desktop_page(3, None)?;
    let reply = page.last().context("third reply")?;
    let work = reply.work.as_ref().context("third turn")?;
    assert_eq!((work.tools, work.issues), (1, 0));
    let calls = store.reply_tools(3, &work.turn)?;
    let [tool] = calls.as_slice() else {
        anyhow::bail!("Wrong persisted calls {calls:?}")
    };
    assert_eq!(tool.detail, "Exit 0");
    assert!(!reply.body.contains("synthetic-private-result"));
    pump_until(rt, |s| s.work.ready(reply.id))?;
    assert!(rt.find(&format!("calls-{}-0", reply.id)).is_some());
    click(rt, &format!("tools-{}", reply.id))?;
    assert!(rt.find(&format!("calls-{}", reply.id)).is_none());
    Ok(())
}

fn installed_organizer(rt: &mut Runtime<Studio>, store: &Store) -> Result<()> {
    click(rt, "pane-1/prompt")?;
    let start = std::time::Instant::now();
    click(rt, "organize")?;
    settle_write(rt)?;
    rt.update(|_, tx| tx.settle());
    rt.frame(0.);
    let elapsed = start.elapsed().as_micros();
    assert!(rt.state.active.organizing(), "{:?}", rt.state.note);
    assert_eq!(rt.presented_focus_key(), Some("pane-1/prompt"));
    let id = rt.state.active.target.thread.context("organizer")?;
    let t = store.thread_by_id(id)?;
    assert_eq!(t.provider, "Profile1");
    assert_eq!(t.model.as_deref(), Some("fixture-1"));
    assert!(store.messages(id)?.is_empty() && rt.state.jobs.is_empty());
    std::fs::write("/tmp/organize-us", elapsed.to_string())?;
    click(rt, "pane-1/send")?;
    pump_until(rt, |s| !s.pending.write && s.jobs.is_empty())?;
    let reply = store.messages(id)?.pop().context("missing response")?;
    assert!(reply.organization, "{:?} {}", rt.state.note, reply.body);
    let plan = Store::open()?.organization_plan(id, reply.id)?;
    assert_eq!(plan.len(), 4);
    assert!(plan.iter().all(|p| p.group == "Workspace"));
    assert!(store.groups()?.is_empty());
    Ok(())
}

#[test]
fn user_revisions_are_searchable_after_restart_and_insert_without_sending() -> Result<()> {
    let dir = tempfile::tempdir()?;
    drop(workspace(&dir, 1)?);
    let store = Store::at(dir.path())?;
    store.run(
        1,
        "First prompt",
        &std::sync::atomic::AtomicBool::new(false),
        |_| {},
    )?;
    let mut rt = open(&dir, (1220., 780.))?;
    rt.update(|studio, _| studio.setup(std::sync::Arc::new(|| {})));
    click(&mut rt, "edit-1")?;
    rt.paste("Northstar");
    rt.frame(0.);
    let saved = rt.state.editing.text.clone();
    assert!(saved.contains("Northstar"));
    click(&mut rt, "save")?;
    settle_write(&mut rt)?;
    drop(rt);
    store.import_prompts(
        &(0..150)
            .map(|i| format!("Subsequent {i}"))
            .collect::<Vec<_>>(),
    )?;
    let mut rt = open(&dir, (1220., 780.))?;
    rt.update(|studio, _| studio.setup(std::sync::Arc::new(|| {})));
    assert!(!rt.state.data.overview.prompts.contains(&saved));
    click(&mut rt, "pane-1/prompts")?;
    rt.paste("northstar");
    rt.frame(0.);
    pump_until(&mut rt, |s| s.matches.is_some())?;
    rt.frame(0.);
    click(&mut rt, "reuse-0")?;
    assert_eq!(rt.state.active.draft.text, saved);
    assert_eq!(store.messages(1)?.len(), 2);
    assert_eq!(
        store.prompts("First prompt")?.last().context("original")?,
        "First prompt"
    );
    Ok(())
}

pub(crate) fn live_runtime(store: &Store) -> Runtime<Studio> {
    let state = Studio::open(Ok(store.clone()), String::new());
    let mut rt = Runtime::new(state, Studio::view, (1420., 900.), rune::Env::new(true, 1.));
    rt.frame(0.);
    rt.update(|studio, _| studio.setup(std::sync::Arc::new(|| {})));
    rt.frame(0.);
    rt
}

fn find_while_running(rt: &mut Runtime<Studio>, number: u16) -> Result<u128> {
    let query = format!("prior-4-{number:04}");
    let latest = rt.state.data.histories.get(&4).context("fourth page")?;
    assert!(latest.before.is_none());
    assert!(latest.messages.iter().all(|m| m.body != query));
    click(rt, "pane-4/prompt")?;
    click(rt, "find-in-thread")?;
    let pasted = query.clone();
    let start = std::time::Instant::now();
    rt.paste(pasted);
    rt.frame(0.);
    assert_eq!(rt.presented_focus_key(), Some("thread-query"));
    assert_eq!(rt.state.active.target.thread, Some(4));
    let visible = |s: &Studio| {
        s.data
            .histories
            .get(&4)
            .and_then(|page| page.messages.iter().find(|m| m.body == query))
            .is_some_and(|m| {
                s.reading
                    .get(&4)
                    .is_some_and(|r| r.map.visible.contains(&m.id))
            })
    };
    for _ in 0..480 {
        rt.update(|s, tx| {
            s.poll(0., tx);
        });
        rt.frame(0.016);
        if visible(&rt.state) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert!(visible(&rt.state), "The selected hit never became visible");
    let elapsed = start.elapsed().as_micros();
    assert_eq!(rt.state.jobs.len(), 4);
    assert_eq!(rt.presented_focus_key(), Some("thread-query"));
    click(rt, "find-close")?;
    click(rt, "latest-4")?;
    settle_write(rt)?;
    Ok(elapsed)
}

fn history_samples(rt: &mut Runtime<Studio>) -> Result<()> {
    let warmup = find_while_running(rt, 11)?;
    std::fs::write("/tmp/find-us", warmup.to_string())?;
    if std::env::var_os("OC_HISTORY_SAMPLES").is_some() {
        let mut samples = Vec::with_capacity(20);
        for number in [
            3607, 88, 1933, 1257, 2713, 683, 3950, 2375, 1609, 489, 3014, 148, 2044, 1363, 2549,
            808, 3421, 1792, 970, 3237,
        ] {
            samples.push((number, find_while_running(rt, number)?));
        }
        std::fs::write("/tmp/history-us", serde_json::to_vec(&samples)?)?;
    }
    Ok(())
}

fn older_while_running(rt: &mut Runtime<Studio>) -> Result<(String, f64)> {
    settle_write(rt)?;
    history_samples(rt)?;
    click(rt, "more-1")?;
    settle_write(rt)?;
    let first = rt.state.data.histories.get(&1).context("pane history")?;
    let cursor = first.before.context("older page")?;
    assert_eq!(first.messages.len(), 128);
    assert!(
        first
            .messages
            .iter()
            .all(|m| m.body.starts_with("prior-1-") && m.id < cursor)
    );
    let key = format!("thread-1/before-{cursor}");
    let (x, y) = rt.find(&key).context("scroller")?;
    let (_, bottom) = rt.scroll_offset_f64(&key).context("initial position")?;
    rt.wheel(x, y, 450.);
    for _ in 0..12 {
        rt.frame(0.05);
    }
    let (_, reading) = rt.scroll_offset_f64(&key).context("reader")?;
    assert!(reading < bottom - 10. && reading > 0.);
    rt.set_viewport((760., 580.), 1.);
    rt.frame(0.);
    assert_eq!(rt.state.jobs.len(), 4);
    assert_eq!(rt.state.ids(), [1, 2, 3, 4]);
    rt.set_viewport((1420., 900.), 1.);
    rt.frame(0.);
    assert!(rt.find("pane-4/prompt").is_some());
    Ok((key, reading))
}

#[test]
fn project_knowledge_stays_in_its_pane_and_out_of_provider_context() -> Result<()> {
    let dir = tempfile::tempdir()?;
    workspace(&dir, 2)?;
    let store = Store::at(dir.path())?;
    let mut rt = live_runtime(&store);
    settle_write(&mut rt)?;
    click(&mut rt, "pane-2/prompt")?;
    rt.paste("another draft");
    rt.frame(0.);
    click(&mut rt, "pane-1/prompt")?;
    rt.paste("/brain run private");
    rt.frame(0.);
    click(&mut rt, "pane-1/send")?;
    pump_until(&mut rt, |s| {
        s.reports
            .get(&1)
            .is_some_and(|r| r.contains("Nothing was sent"))
    })?;
    assert!(rt.find("pbrain-1").is_some());
    assert!(store.messages(1)?.is_empty());
    assert_eq!(store.prompts("private")?, Vec::<String>::new());
    assert_eq!(
        rt.state.pane(2).context("second pane")?.draft.text,
        "another draft"
    );
    click(&mut rt, "pane-1/prompt")?;
    rt.paste("new task");
    rt.frame(0.);
    click(&mut rt, "pane-1/send")?;
    pump_until(&mut rt, |s| s.jobs.is_empty() && s.reports.is_empty())?;
    let answer = store.messages(1)?.pop().context("no response")?;
    assert_eq!(answer.body, "new task");
    Ok(())
}

#[test]
fn rune_binds_the_account_id_and_tracks_the_selected_record() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 1)?;
    let file = dir.path().join("shared.json");
    let set = |fraction: &str| {
        std::fs::write(
            &file,
            format!(
                r#"{{"accounts":[{{"id":"a","active":true,"limits":[{{"percent":1}}]}},{{"id":"b","limits":[{{"percent":{fraction}}}]}}]}}"#
            ),
        )
    };
    set("0.52")?;
    rt.update(|studio, _| studio.setup(std::sync::Arc::new(|| {})));
    click(&mut rt, "settings")?;
    click(&mut rt, "edit-Count")?;
    assert!(rt.find("usage").is_none(), "optional fields start folded");
    click(&mut rt, "profile-more")?;
    click(&mut rt, "usage")?;
    rt.paste(file.to_str().context("usage file")?);
    rt.frame(0.);
    click(&mut rt, "usage-account")?;
    rt.paste("b");
    rt.frame(0.);
    click(&mut rt, "save")?;
    settle_write(&mut rt)?;
    let current = |s: &Studio| {
        s.data
            .overview
            .providers
            .iter()
            .find(|p| p.name == "Count")
            .and_then(|p| p.usage.clone())
    };
    pump_until(&mut rt, |s| {
        current(s).is_some_and(|line| line.contains("52% used"))
    })?;
    set("0.24")?;
    pump_until(&mut rt, |s| {
        current(s).is_some_and(|line| line.contains("24% used"))
    })?;
    click(&mut rt, "edit-Count")?;
    assert!(rt.find("usage").is_some(), "saved usage opens the fields");
    assert_eq!(
        rt.state.profile_from_form().usage_account.as_deref(),
        Some("b")
    );
    Ok(())
}

#[test]
fn crash_report_opens_unsent_repair_without_disturbing_active_draft() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 1)?;
    let store = Store::at(dir.path())?;
    let id = store.capture_crash(780, "/opt/private/example", "SIGABRT")?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    rt.paste("Parent follow-up");
    rt.frame(0.);
    let thread = rt.state.active.target.thread.context("Missing thread")?;
    click(&mut rt, "inbox")?;
    click(&mut rt, "notice-reports")?;
    settle_write(&mut rt)?;
    click(&mut rt, &format!("report-{id}"))?;
    click(&mut rt, "report-omarchy")?;
    assert!(rt.find("issue-approve").is_none());
    click(&mut rt, "issue-search")?;
    settle_write(&mut rt)?;
    assert!(
        rt.state
            .note
            .as_deref()
            .is_some_and(|n| n.contains("reproduction"))
    );
    click(&mut rt, "report-back")?;
    click(&mut rt, "report-repair")?;
    settle_write(&mut rt)?;
    assert_eq!(
        rt.state.panel, None,
        "no window between the click and the draft"
    );
    assert_eq!(rt.state.active.target.thread, None);
    let draft = &rt.state.active.draft.text;
    assert!(draft.starts_with("A process crashed on this Omarchy machine and I want to know why."));
    assert!(draft.contains("  PID:      780\n"));
    assert!(draft.contains("  signal:   SIGABRT\n"));
    assert!(draft.contains("Use the omarchy-diagnose-crash skill"));
    assert!(!rt.state.active.draft.text.contains("/opt/private"));
    assert_eq!(
        rt.state.others.get(&1).context("Draft lost")?.draft.text,
        "Parent follow-up"
    );
    assert!(store.messages(thread)?.is_empty());
    assert!(rt.state.jobs.is_empty());
    Ok(())
}

#[test]
fn report_publication_requires_exact_fresh_review() -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    if let Some(root) = std::env::var_os("REPORT_FIXTURE") {
        let path = std::path::PathBuf::from(root);
        assert_eq!(
            std::env::var_os("PATH").as_ref(),
            Some(&path.clone().into_os_string())
        );
        assert_eq!(std::fs::read_to_string(path.join("gh"))?, REPORT_GH);
        return approve_fixture(&path);
    }
    let dir = tempfile::tempdir()?;
    let stub = dir.path().join("gh");
    std::fs::write(&stub, REPORT_GH)?;
    std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o700))?;
    let output = std::process::Command::new(std::env::current_exe()?)
        .args([
            "--exact",
            "tests::report_publication_requires_exact_fresh_review",
            "--nocapture",
        ])
        .env_clear()
        .env("HOME", dir.path())
        .env("PATH", dir.path())
        .env("REPORT_FIXTURE", dir.path())
        .output()?;
    anyhow::ensure!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(dir.path().join("posts").exists());
    Ok(())
}

const REPORT_GH: &str = r#"#!/bin/sh
set -eu
if test "$1" = auth; then test "$2" = status && exit 0; fi
test "$1" = api && test "$2" = --hostname && test "$3" = github.com && test "$4" = --method || exit 1
case "$5:$6" in
 GET:user) if test -e "$HOME/switch"; then echo '{"login":"other"}'; else echo '{"login":"owner"}'; fi ;;
 GET:search/issues*)
    test "$7" = --jq
    if test -e "$HOME/duplicate"; then
      echo '{"incomplete_results":false,"total_count":1,"items":[{"repository_url":"https://api.github.com/repos/omacom/omarchy","number":7,"state":"closed","title":"menu: Suspected bug"}]}'
    else
      echo '{"incomplete_results":false,"total_count":0,"items":[]}'
    fi ;;
 POST:repos/*/issues)
    echo "$6" >>"$HOME/posts"
    /bin/cat >"$HOME/payload"
    test ! -e "$HOME/lost" || exit 1
    echo '{"id":500,"number":45}' ;;
 *) exit 1 ;;
esac
"#;

fn approve_fixture(root: &std::path::Path) -> Result<()> {
    use omarchycode::incidents::Destination;
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 1)?;
    let store = Store::at(dir.path())?;
    let id = store.suggest(Destination::Omarchy, "menu")?;
    let report = store.incident(id)?;
    let prepare = || report.preview(Destination::Omarchy, &report.title(), "test");
    std::fs::write(root.join("duplicate"), "")?;
    assert!(prepare().is_err());
    std::fs::remove_file(root.join("duplicate"))?;
    let pending = prepare()?;
    std::fs::write(root.join("switch"), "")?;
    assert!(pending.approve(&store).is_err());
    std::fs::remove_file(root.join("switch"))?;
    let pending = prepare()?;
    store.suggest(Destination::Omarchy, "menu")?;
    assert!(pending.approve(&store).is_err());
    let stale = store
        .incident(id)?
        .preview(Destination::Omarchy, "menu", "test")?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    click(&mut rt, "inbox")?;
    click(&mut rt, "notice-reports")?;
    settle_write(&mut rt)?;
    click(&mut rt, &format!("report-{id}"))?;
    click(&mut rt, "report-omarchy")?;
    click(&mut rt, "edit")?;
    rt.paste("Reproduce on a clean install");
    rt.frame(0.);
    click(&mut rt, "issue-search")?;
    settle_write(&mut rt)?;
    assert!(rt.find("issue-approve").is_some(), "{:?}", rt.state.note);
    rt.update(|s, _| s.submit());
    assert!(!root.join("posts").exists());
    click(&mut rt, "issue-approve")?;
    settle_write(&mut rt)?;
    assert_eq!(store.incident(id)?.issue, Some(45));
    assert!(stale.approve(&store).is_err());
    let sent: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(root.join("payload"))?)?;
    assert_eq!(
        sent.get("title").and_then(|v| v.as_str()),
        Some("menu: Suspected bug")
    );
    assert!(
        sent.get("body")
            .and_then(|v| v.as_str())
            .is_some_and(|b| b.ends_with("Reproduce on a clean install"))
    );
    lost_delivery(root, &store)
}

fn lost_delivery(root: &std::path::Path, store: &Store) -> Result<()> {
    use omarchycode::incidents::Destination;
    std::fs::write(root.join("lost"), "")?;
    let own = store.capture_fault("Desktop", "failure", None)?;
    let prepare = || {
        store
            .incident(own)?
            .preview(Destination::Code, "failure", "test")
    };
    let retry = prepare()?;
    assert!(prepare()?.approve(store).is_err());
    assert_eq!(store.incident(own)?.status, "unconfirmed");
    assert!(retry.approve(store).is_err());
    assert_eq!(
        std::fs::read_to_string(root.join("posts"))?,
        "repos/omacom/omarchy/issues\nrepos/ParkerrDev/pBrainCode/issues\n"
    );
    Ok(())
}

#[test]
fn workspace_details_ignore_a_late_result_from_another_folder() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 1)?;
    rt.paste("Keep this draft");
    rt.frame(0.);
    click(&mut rt, "inspector")?;
    let id = rt.state.active.target.project;
    rt.update(|s, tx| {
        s.update_review(id, Some("/other".into()), "other branch".into());
        tx.settle();
    });
    assert!(rt.state.review.is_none());
    rt.update(|s, tx| {
        s.update_review(id, None, "current".into());
        tx.settle();
    });
    rt.frame(0.);
    assert!(rt.state.review_matches());
    click(&mut rt, "inspector-diff")?;
    assert_eq!(rt.state.panel, Some(super::Panel::Changes));
    click(&mut rt, "close-panel")?;
    assert!(rt.find("inspector-term").is_some());
    assert_eq!(rt.state.active.draft.text, "Keep this draft");
    Ok(())
}

#[test]
fn first_run_local_path_returns_to_the_original_draft() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = open(&dir, (540., 420.))?;
    click(&mut rt, "pane-1/prompt")?;
    rt.paste("Draft");
    rt.frame(0.);
    assert_eq!(rt.state.active.draft.text, "Draft");
    rt.update(|s, tx| {
        s.show(super::Panel::Welcome, tx);
        tx.settle();
    });
    rt.frame(0.);
    click(&mut rt, "account-Codex")?;
    assert!(rt.find("device-code").is_some());
    click(&mut rt, "accounts-back")?;
    click(&mut rt, "skip-setup")?;
    assert!(rt.state.panel.is_none());
    assert_eq!(rt.state.active.draft.text, "Draft");
    // Interrupt the app before the normal quit handler gets a chance to save.
    assert!(dir.path().join("desktop-1.json").is_file());
    drop(rt);
    let reopened = open(&dir, (540., 420.))?;
    assert_eq!(reopened.state.active.draft.text, "Draft");
    assert!(reopened.state.data.overview.threads.is_empty());
    Ok(())
}

#[test]
fn action_inspection_ignores_stale_revisions_and_other_projects() -> Result<()> {
    use super::actions::Response;
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 0)?;
    rt.update(|s, _| {
        s.library.inspection = Some((7, None));
        s.action_result(Response::Evidence(1, 7, "previous project".into()));
        s.action_result(Response::Evidence(0, 6, "other revision".into()));
        assert_eq!(s.library.inspection, Some((7, None)));
        s.action_result(Response::Evidence(0, 7, "current".into()));
        assert_eq!(s.library.inspection, Some((7, Some("current".into()))));
        s.inspect_evidence(7);
        assert!(s.library.inspection.is_none());
    });
    Ok(())
}

#[test]
fn unreadable_import_preferences_do_not_block_session_recovery() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 1)?;
    click(&mut rt, "pane-1/prompt")?;
    rt.paste("Still writing");
    rt.frame(0.);
    assert_eq!(rt.state.active.draft.text, "Still writing");
    rt.state.save_workspace()?;
    drop(rt);
    let status = std::process::Command::new("python3")
        .arg("-c")
        .arg("import sys,sqlite3;db=sqlite3.connect(sys.argv[1]);db.execute(\"INSERT INTO t3_configuration VALUES(1,'invalid','{}')\");db.commit()")
        .arg(dir.path().join("state.db")).status()?;
    assert!(status.success());
    let restored = open(&dir, (1040., 790.))?;
    assert_eq!(restored.state.active.draft.text, "Still writing");
    assert!(restored.state.session.is_some());
    Ok(())
}

#[test]
fn picking_the_current_offline_model_retains_saved_effort() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    let id = store.configure_model(
        omarchycode::Target::blank(1),
        "Claude",
        Some("offline-check"),
        Some("high"),
    )?;
    store.save_layout(&[id])?;
    let mut rt = open(&dir, (1040., 790.))?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    open_models(&mut rt, 1)?;
    rt.paste("offline-check");
    rt.frame(0.);
    rt.key(rune::KeyEvent {
        key: rune::Key::Enter,
        mods: rune::Mods::NONE,
    });
    rt.frame(0.);
    settle_write(&mut rt)?;
    assert!(rt.state.panel.is_none());
    assert_eq!(store.thread_by_id(id)?.effort.as_deref(), Some("high"));
    Ok(())
}

#[test]
fn paired_preference_updates_preserve_drafts_and_resist_stale_refreshes() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 1)?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    settle_write(&mut rt)?;
    click(&mut rt, "pane-1/prompt")?;
    rt.paste("Private window draft");
    rt.frame(0.);
    let stale = rt.state.data.clone();
    let store = Store::at(dir.path())?;
    let mut peer = store.interface()?;
    peer.value.chat.large = true;
    peer.value
        .models
        .favorites
        .insert(("Claude".into(), "offline".into()));
    store.save_interface(peer.revision, &peer.value)?;
    pump_until(&mut rt, |s| s.display.chat.large)?;
    assert!(
        rt.state
            .prefs
            .favorites
            .contains(&("Claude".into(), "offline".into()))
    );
    rt.update(|s, tx| s.loaded(Ok(Box::new(stale)), tx));
    assert!(rt.state.display.chat.large);
    assert_eq!(rt.state.active.draft.text, "Private window draft");
    assert_eq!(store.prompts("")?, Vec::<String>::new());
    Ok(())
}

#[test]
fn device_access_can_be_reviewed_cancelled_and_revoked_individually() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    omarchycode_remote::devices(&store)?;
    let db = rusqlite::Connection::open(dir.path().join("pairing.db"))?;
    db.execute("INSERT INTO devices(issuer,digest,scope,workspace) VALUES('a','1','sync','test'),('b','2','view','test')",[])?;
    let mut rt = workspace(&dir, 1)?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    click(&mut rt, "settings")?;
    click(&mut rt, "category-access")?;
    pump_until(&mut rt, |s| s.devices.ready())?;
    click(&mut rt, "revoke-2")?;
    click(&mut rt, "keep-2")?;
    assert_eq!(omarchycode_remote::devices(&store)?.len(), 2);
    click(&mut rt, "revoke-1")?;
    click(&mut rt, "disconnect-1")?;
    pump_until(&mut rt, |s| s.devices.ready())?;
    let rows = omarchycode_remote::devices(&store)?;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows.first().context("grant")?.0, 2);
    assert!(rt.find("revoke-1").is_none());
    assert!(rt.find("revoke-2").is_some());
    Ok(())
}

#[test]
fn quote_and_fork_a_saved_response_while_the_next_turn_runs() -> Result<()> {
    use std::{
        sync::{atomic::AtomicBool, mpsc},
        time::Duration,
    };
    let dir = tempfile::tempdir()?;
    drop(workspace(&dir, 1)?);
    let store = Store::at(dir.path())?;
    store.run(1, "First\nAnswer", &AtomicBool::new(false), |_| {})?;
    let (notify, started) = mpsc::channel();
    let (release, paused) = mpsc::channel();
    let worker = store.clone();
    let job = std::thread::spawn(move || {
        worker.run_notified(
            1,
            "Follow-up",
            &AtomicBool::new(false),
            (
                move |turn| {
                    let _sent = notify.send(turn);
                    let _wait = paused.recv_timeout(Duration::from_secs(15));
                },
                |_| {},
            ),
        )
    });
    let turn = started.recv_timeout(Duration::from_secs(5))?;
    let mut rt = open(&dir, (1280., 780.))?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    rt.paste("My question");
    rt.frame(0.);
    assert!(rt.find("edit-2").is_none());
    assert!(store.branch(2, Some(0), Some("edit"), false).is_err());
    assert!(store.branch(2, Some(0), None, true).is_err());
    assert!(store.branch(2, Some(1), None, false).is_err());
    click(&mut rt, "reply-2")?;
    assert_eq!(
        rt.state.active.draft.text,
        "> First\n> Answer\n\nMy question"
    );
    click(&mut rt, "fork-2")?;
    settle_write(&mut rt)?;
    assert_eq!(rt.state.active.target.thread, Some(2));
    assert_eq!(store.messages(2)?.len(), 2);
    assert_eq!(store.inspect(1)?.turn, Some(turn));
    release.send(())?;
    job.join()
        .map_err(|_| anyhow::anyhow!("Provider interrupted"))??;
    assert_eq!(store.messages(1)?.len(), 4);
    assert_eq!(store.messages(2)?.len(), 2);
    assert!(
        rt.state
            .pane(1)
            .context("original")?
            .draft
            .text
            .ends_with("My question")
    );
    Ok(())
}

#[test]
fn undo_send_never_commits_a_turn_and_rewind_never_resends() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 1)?;
    let store = Store::at(dir.path())?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    rt.paste("wrong thread");
    rt.frame(0.);
    click(&mut rt, "pane-1/send")?;
    pump_until(&mut rt, |s| s.jobs.contains_key(&1))?;
    click(&mut rt, "undo-send-1")?;
    assert_eq!(rt.state.active.draft.text, "wrong thread");
    assert!(rt.state.jobs.is_empty());
    assert!(store.messages(1)?.is_empty() && store.prompts("wrong thread")?.is_empty());
    click(&mut rt, "pane-1/send")?;
    pump_until(&mut rt, |s| s.jobs.contains_key(&1))?;
    click(&mut rt, "now-1")?;
    pump_until(&mut rt, |s| {
        s.jobs.is_empty()
            && s.data
                .histories
                .get(&1)
                .is_some_and(|h| h.messages.len() == 2)
    })?;
    click(&mut rt, "rewind-1")?;
    settle_write(&mut rt)?;
    let destination = rt.state.active.target.thread.context("clean thread")?;
    assert_ne!(destination, 1);
    assert!(store.messages(destination)?.is_empty() && rt.state.jobs.is_empty());
    assert_eq!(store.messages(1)?.len(), 2);
    Ok(())
}

#[test]
fn profile_form_tests_without_saving_then_edits_and_disables_the_same_profile() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 1)?;
    let store = Store::at(dir.path())?;
    rt.update(|studio, _| studio.setup(std::sync::Arc::new(|| {})));
    click(&mut rt, "settings")?;
    click(&mut rt, "add")?;
    click(&mut rt, "name")?;
    rt.paste("Local");
    rt.frame(0.);
    click(&mut rt, "field")?;
    rt.paste("cat");
    rt.frame(0.);
    click(&mut rt, "test-profile")?;
    settle_write(&mut rt)?;
    assert!(
        rt.state
            .note
            .as_deref()
            .is_some_and(|s| s.contains("returned a reply"))
    );
    assert_eq!(store.configured()?.len(), 2);
    click(&mut rt, "save")?;
    settle_write(&mut rt)?;
    click(&mut rt, "edit-Local")?;
    assert_eq!(rt.state.field.text, "cat");
    rt.update(|studio, tx| {
        studio.field = rune::TextEdit::new("wc");
        studio.editing = rune::TextEdit::new("-w");
        tx.settle();
    });
    rt.frame(0.);
    click(&mut rt, "save")?;
    settle_write(&mut rt)?;
    let edited = store.profiles()?.pop().context("Local")?;
    assert_eq!(edited.command, "wc");
    assert_eq!(edited.args, ["-w"]);
    click(&mut rt, "toggle-Local")?;
    settle_write(&mut rt)?;
    assert!(!store.profiles()?.contains(&edited));
    click(&mut rt, "toggle-Local")?;
    settle_write(&mut rt)?;
    assert!(store.profiles()?.contains(&edited));
    Ok(())
}

#[test]
fn a_plan_names_its_creating_turn_apart_from_a_later_reporting_turn() {
    use crate::branches::turn_caption;
    assert_eq!(
        turn_caption(Some(1), Some(3)).as_deref(),
        Some("Turn 1, updated in turn 3")
    );
    assert_eq!(turn_caption(Some(2), Some(2)).as_deref(), Some("Turn 2"));
    assert_eq!(turn_caption(Some(2), None).as_deref(), Some("Turn 2"));
    assert_eq!(
        turn_caption(None, Some(4)).as_deref(),
        Some("Updated in turn 4")
    );
    assert_eq!(turn_caption(None, None), None);
}
