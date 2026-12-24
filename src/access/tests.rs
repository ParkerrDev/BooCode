use super::*;
use crate::turn::Watch;
use anyhow::Context;
use serde_json::json;

fn running(store: &Store) -> anyhow::Result<(i64, Watch)> {
    let id = store.thread(1, "Codex", None)?;
    let turn: String = store.writer()?.query_row(
        "INSERT INTO live_turns(thread) VALUES(?) RETURNING turn",
        [id],
        |r| r.get(0),
    )?;
    Ok((id, Watch::new(store, id, &turn, "hello", None)?))
}

#[test]
fn a_thread_has_its_own_level_or_its_parents_or_the_default() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    let id = store.thread(1, "Codex", None)?;
    let child = store.thread(1, "Codex", Some(id))?;
    assert_eq!(store.thread_reach(id)?, Reach::Computer);
    store.set_thread_reach(id, Some(Reach::Sudo))?;
    assert_eq!(store.thread_reach(id)?, Reach::Sudo);
    assert_eq!(store.thread_reach(child)?, Reach::Sudo);
    assert_eq!(store.reach()?, Reach::Computer);
    store.set_thread_reach(child, Some(Reach::Project))?;
    assert_eq!(store.thread_reach(child)?, Reach::Project);
    store.set_thread_reach(id, None)?;
    store.set_reach(Reach::Sudo)?;
    assert_eq!(store.thread_reach(id)?, Reach::Sudo);
    Ok(())
}

#[test]
fn a_question_is_shown_once_and_its_answer_reaches_the_one_who_asked() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    let (id, watch) = running(&store)?;
    let mut outside = Outside::default();
    assert!(!outside.look(&watch));
    for (say, wants) in [(true, Wants::Sudo), (false, Wants::Password)] {
        let answer = std::thread::scope(|scope| -> anyhow::Result<bool> {
            let asking = scope.spawn(|| store.question(id, "sudo id", wants));
            let mut seen = None;
            for _ in 0..200 {
                if outside.look(&watch) {
                    seen = outside.shown.clone();
                    break;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            let seen = seen.ok_or_else(|| anyhow::anyhow!("never shown"))?;
            assert_eq!((seen.what.as_str(), seen.wants), ("sudo id", wants));
            assert!(!outside.look(&watch));
            assert_eq!(store.permission(id)?.map(|p| p.wants), Some(wants));
            store.decide(id, &seen.ticket, say)?;
            asking
                .join()
                .map_err(|_| anyhow::anyhow!("stopped"))?
                .map_err(Into::into)
        })?;
        assert_eq!(answer, say);
        assert!(outside.look(&watch) && outside.shown.is_none());
    }
    Ok(())
}

#[test]
fn a_question_nobody_waits_for_any_more_goes_away() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    let (id, watch) = running(&store)?;
    let mut child = std::process::Command::new("true").spawn()?;
    let gone = child.id();
    child.wait()?;
    let ticket = store.put_question(id, "sudo id", Wants::Sudo)?;
    assert!(ticket.is_some());
    // One question at a time while the first one's process lives.
    assert!(store.put_question(id, "sudo ls", Wants::Sudo)?.is_none());
    store.change("UPDATE sudo_questions SET pid=?", [gone])?;
    assert!(!Outside::default().look(&watch));
    assert!(store.permission(id)?.is_none());
    assert!(store.put_question(id, "sudo ls", Wants::Sudo)?.is_some());
    Ok(())
}

#[test]
fn a_thread_kept_to_its_project_has_no_root_tools_and_cannot_call_them() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    let id = store.thread(1, "Codex", None)?;
    let root = Root::new(&store, Some(id));
    assert!(root.offered() && Root::knows("sudo_run") && !Root::knows("status"));
    store.set_thread_reach(id, Some(Reach::Project))?;
    assert!(!root.offered());
    let arguments = serde_json::json!({"command": "id", "reason": "to see it refused"});
    assert!(root.call("sudo_run", &arguments).is_err());
    let words = ["id".to_owned()];
    let (mut out, mut err) = (Vec::new(), Vec::new());
    assert!(root.sudo(&words, &mut out, &mut err).is_err());
    assert!(out.is_empty() && err.is_empty());
    // An agent outside a thread has nobody to ask.
    assert!(!Root::new(&store, None).offered());
    Ok(())
}

#[test]
fn the_script_quotes_where_it_is_and_what_it_starts() {
    let text = script(Path::new("/opt/my apps/omarchycode"), Path::new("/data"));
    assert!(text.starts_with("#!/bin/sh\n"));
    assert!(text.contains("PBRAINCODE_HOME=/data\n"));
    assert!(text.contains("exec setsid -w '/opt/my apps/omarchycode' sudo-run \"$@\""));
}

/// The whole way from an agent's shell to root, in a throwaway container with
/// a made-up person: `tests/sudo_container.sh` runs it.
#[test]
#[ignore = "needs a container of its own"]
fn an_agent_gets_root_as_far_as_its_thread_may() -> anyhow::Result<()> {
    anyhow::ensure!(std::env::var_os("BOOCODE_SUDO_CONTAINER").is_some());
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    let (id, watch) = running(&store)?;
    let shims = store.shims()?.context("no program beside the tests")?;
    let shell = |command: &str| -> anyhow::Result<(Option<i32>, String)> {
        let path = std::env::var("PATH")?;
        let done = std::process::Command::new("sh")
            .args(["-c", command])
            .env("PATH", format!("{}:{path}", shims.display()))
            .env("OMARCHYCODE_THREAD", id.to_string())
            .stdin(std::process::Stdio::null())
            .output()?;
        let mut said = String::from_utf8_lossy(&done.stdout).into_owned();
        said.push_str(&String::from_utf8_lossy(&done.stderr));
        Ok((done.status.code(), said.trim().to_owned()))
    };
    // Answers the next question of the thread, once `ready` has run.
    let answered = |wants: Wants, say: bool, command: &str| {
        std::thread::scope(|scope| -> anyhow::Result<(Option<i32>, String)> {
            let asking = scope.spawn(|| shell(command));
            let mut outside = Outside::default();
            for _ in 0..300 {
                if outside.look(&watch) || asking.is_finished() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            let shown = outside.shown.take().context("nobody was asked")?;
            anyhow::ensure!(shown.wants == wants, "{shown:?}");
            if wants == Wants::Password {
                assert!(save_password(&Zeroizing::new("wrong".into())).is_err());
                save_password(&Zeroizing::new("testpw123".into()))?;
            }
            store.decide(id, &shown.ticket, say)?;
            asking.join().map_err(|_| anyhow::anyhow!("stopped"))?
        })
    };
    let root = (Some(0), "0".to_owned());
    assert_eq!(answered(Wants::Password, true, "sudo id -u")?, root);
    assert_eq!(answered(Wants::Sudo, true, "sudo id -u")?, root);
    let refused = answered(Wants::Sudo, false, "sudo id -u")?;
    assert_ne!(refused.0, Some(0), "{refused:?}");
    store.set_thread_reach(id, Some(Reach::Sudo))?;
    assert_eq!(shell("sudo id -u")?, root);
    assert_eq!(shell("echo hi | sudo cat")?, (Some(0), "hi".into()));
    assert_eq!(shell("sudo sh -c 'exit 7'")?.0, Some(7));
    let hidden = shell("sudo echo testpw123")?.1;
    assert!(!hidden.contains("testpw123"), "{hidden}");
    // Nothing is left behind for the real one.
    assert_ne!(shell("/usr/bin/sudo -n id -u")?.0, Some(0));
    let tool = Root::new(&store, Some(id)).call(
        "sudo_run",
        &json!({"command": "id -u", "reason": "To test the tool"}),
    )?;
    let error = tool.get("isError").and_then(Value::as_bool);
    anyhow::ensure!(error == Some(false), "{tool}");
    store.set_thread_reach(id, Some(Reach::Project))?;
    assert_ne!(shell("sudo id -u")?.0, Some(0));
    Ok(())
}
