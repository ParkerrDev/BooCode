use super::{Input, unsent};
use crate::{
    Action, Studio,
    check::{act, click, open},
    tests::pump_until,
};
use anyhow::{Context, Result, ensure};
use omarchycode::{Store, seat::Place};
use rune::Runtime;
use std::{path::Path, sync::Arc, time::Duration};
use tempfile::TempDir;

/// Plays the terminal app in a process of its own. How it behaves stands in
/// a file, what it was given it writes in another.
#[test]
fn plays_the_terminal() -> Result<()> {
    let Some(home) = std::env::var_os("BOOCODE_STAND_IN") else {
        return Ok(());
    };
    let home = Path::new(&home);
    let line = std::env::var("BOOCODE_STAND_IN_LINE")?;
    let store = Store::at(home)?;
    let mut words = line.split_whitespace();
    let place = match (words.next(), words.next()) {
        (Some("--page"), Some("usage")) => Place::Usage,
        (Some("--page"), Some("changes")) => Place::Changes,
        (Some(id), _) => Place::Thread(id.parse()?),
        _ => anyhow::bail!("Nothing to open"),
    };
    let seat = store.sit(place)?.context("taken")?;
    if let Place::Thread(id) = place {
        let given = store.unsent(id)?.unwrap_or_default();
        std::fs::write(home.join("given.json"), serde_json::to_vec(&given)?)?;
    }
    std::fs::write(home.join("line"), &line)?;
    std::fs::write(home.join("pid"), std::process::id().to_string())?;
    for _ in 0..3000 {
        if let Ok(draft) = std::fs::read_to_string(home.join("type"))
            && let Place::Thread(id) = place
        {
            let mut now = store.unsent(id)?.unwrap_or_default();
            now.draft = draft;
            seat.save(&now)?;
            std::fs::remove_file(home.join("type"))?;
        }
        if seat.wanted() && home.join("busy").exists() {
            seat.refuse()?;
        } else if seat.wanted() || home.join("close").exists() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Ok(())
}

fn stand_in(dir: &TempDir) -> Result<Vec<String>> {
    let test = std::env::current_exe()?.to_string_lossy().into_owned();
    let home = dir.path().to_string_lossy().into_owned();
    let run = r#"program=$1 home=$2; shift 2
        BOOCODE_STAND_IN=$home BOOCODE_STAND_IN_LINE="$*" \
        exec "$program" --exact popout::tests::plays_the_terminal"#;
    Ok(["sh", "-c", run, "sh", &test, &home]
        .map(str::to_owned)
        .into())
}

fn ready(rt: &mut Runtime<Studio>, dir: &TempDir) -> Result<()> {
    let terminal = stand_in(dir)?;
    rt.update(|s, _| {
        s.setup(Arc::new(|| {}));
        s.popout.stand_in = Some(terminal);
    });
    Ok(())
}

fn window(dir: &TempDir, threads: usize) -> Result<(Runtime<Studio>, Store)> {
    let slow = r#"[{"name":"Echo","command":"cat","args":[]},
        {"name":"Slow","command":"sh","args":["-c","cat; sleep 2"]}]"#;
    std::fs::write(dir.path().join("providers.json"), slow)?;
    let store = Store::at(dir.path())?;
    let ids = (0..threads).map(|n| {
        let id = store.thread(1, "Slow", None)?;
        store.rename_thread(id, &format!("Thread {n}"))?;
        Ok(id)
    });
    store.save_layout(&ids.collect::<omarchycode::Result<Vec<_>>>()?)?;
    let mut rt = open(dir, (1420., 900.))?;
    ready(&mut rt, dir)?;
    Ok((rt, store))
}

fn gone(rt: &mut Runtime<Studio>, thread: i64) -> Result<()> {
    pump_until(rt, |s| s.popped(thread) && s.popout.going.is_none())?;
    ensure!(!rt.state.ids().contains(&thread), "its pane is still here");
    Ok(())
}

fn given(dir: &TempDir) -> Result<omarchycode::seat::Unsent> {
    for _ in 0..200 {
        if dir.path().join("pid").exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Ok(serde_json::from_slice(&std::fs::read(
        dir.path().join("given.json"),
    )?)?)
}

fn kill(dir: &TempDir) -> Result<()> {
    given(dir)?;
    let pid = std::fs::read_to_string(dir.path().join("pid"))?;
    ensure!(
        std::process::Command::new("kill")
            .args(["-9", &pid])
            .status()?
            .success()
    );
    Ok(())
}

fn attach(rt: &mut Runtime<Studio>, dir: &TempDir, store: &Store) -> Result<()> {
    let path = dir.path().join("notes.txt");
    std::fs::write(&path, "Some notes")?;
    let file = store.stage_file(&path)?;
    rt.update(|s, _| s.active.files.push(file));
    Ok(())
}

#[test]
fn the_last_pane_goes_with_its_draft_and_leaves_a_new_thread() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (mut rt, store) = window(&dir, 1)?;
    rt.paste("Half a thought");
    attach(&mut rt, &dir, &store)?;
    pump_until(&mut rt, |s| !s.active.draft.text.is_empty())?;
    let had = unsent(&rt.state.active);
    ensure!(
        rt.find("terminal").is_none(),
        "the shell still has a button"
    );
    click(&mut rt, "pane-1/popout")?;
    gone(&mut rt, 1)?;
    let there = given(&dir)?;
    ensure!(
        there == had && had.files.len() == 1,
        "{there:?} is not {had:?}"
    );
    ensure!(std::fs::read_to_string(dir.path().join("line"))? == "1 --from-desktop");
    ensure!(rt.state.panes().count() == 1 && rt.state.active.target.thread.is_none());
    ensure!(!rt.state.active.has_draft() && rt.state.drafts.is_empty());
    rt.settle_all();
    rt.frame(0.);
    ensure!(rt.find("thread-row-1").is_some(), "it left the list");
    // Nothing of it comes back with the window either.
    rt.state.save_workspace()?;
    let mut again = open(&dir, (1420., 900.))?;
    ready(&mut again, &dir)?;
    pump_until(&mut again, |s| s.popped(1))?;
    ensure!(again.state.home(1).is_none());
    drop(again);

    // A click opens it here again, with what was written there meanwhile.
    std::fs::write(dir.path().join("type"), "A whole thought")?;
    pump_until(&mut rt, |_| !dir.path().join("type").exists())?;
    click(&mut rt, "thread-1")?;
    ensure!(
        rt.state.active.target.thread == Some(1),
        "it waited for the terminal"
    );
    pump_until(&mut rt, |s| !s.popped(1) && s.active.composing())?;
    ensure!(rt.state.active.draft.text == "A whole thought");
    ensure!(rt.state.active.files == had.files && rt.state.note.is_none());
    ensure!(store.unsent(1)?.is_none(), "two places have the draft");
    Ok(())
}

#[test]
fn nothing_is_lost_when_no_terminal_opens() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (mut rt, store) = window(&dir, 2)?;
    rt.paste("Keep me");
    pump_until(&mut rt, |s| !s.active.draft.text.is_empty())?;
    let had = unsent(&rt.state.active);
    let id = rt.state.active.target.thread.context("no thread")?;
    for (command, why) in [
        ("/no/such/terminal", "is missing"),
        ("false", "closed again at once"),
        ("true", "did not start"),
    ] {
        rt.state.popout.stand_in = Some(vec![command.to_owned()]);
        act(&mut rt, Action::Popout(Input::Thread(id)));
        ensure!(rt.state.popout.going.is_some(), "{:?}", rt.state.note);
        pump_until(&mut rt, |s| s.popout.going.is_none())?;
        let note = rt.state.note.clone().unwrap_or_default();
        ensure!(
            note.starts_with("Not moved.") && note.contains(why),
            "{note}"
        );
        ensure!(rt.state.ids().contains(&id) && !rt.state.popped(id));
        let now = rt.state.home(id).map(unsent);
        ensure!(now.as_ref() == Some(&had), "{now:?} is not {had:?}");
        ensure!(store.unsent(id)?.is_none(), "a copy was left");
    }
    Ok(())
}

#[test]
fn a_turn_runs_on_here_and_its_line_goes_with_the_pane() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (mut rt, store) = window(&dir, 2)?;
    let id = rt.state.active.target.thread.context("no thread")?;
    rt.paste("Go");
    act(&mut rt, Action::Submit);
    pump_until(&mut rt, |s| {
        s.jobs.get(&id).is_some_and(|j| j.live.turn.is_some())
    })?;
    rt.paste("Then this");
    act(&mut rt, Action::Submit);
    ensure!(rt.state.active.queue.len() == 1, "{:?}", rt.state.note);
    let number = rt.state.active.number;
    act(&mut rt, Action::Popout(Input::Pane(number)));
    gone(&mut rt, id)?;
    ensure!(rt.state.jobs.contains_key(&id), "the turn was stopped");
    let given = given(&dir)?;
    ensure!(given.running && given.queue.len() == 1, "{given:?}");
    let ahead = given.queue.first().and_then(|q| q.delivery.clone());
    pump_until(&mut rt, |s| s.jobs.is_empty())?;
    for _ in 0..20 {
        rt.update(|s, tx| {
            s.poll(0., tx);
        });
    }
    let said = store.messages(id)?;
    ensure!(said.len() == 2, "sent twice, or by the wrong app: {said:?}");
    ensure!(store.thread_by_id(id)?.status == "idle");
    // The line fits right behind the turn that ran here.
    ahead
        .context("no target")?
        .verify(&store.delivery_target(id, "Slow")?)?;
    Ok(())
}

#[test]
fn a_message_on_its_way_goes_out_before_the_pane_does() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (mut rt, store) = window(&dir, 2)?;
    let id = rt.state.active.target.thread.context("no thread")?;
    rt.paste("Go");
    act(&mut rt, Action::Submit);
    act(&mut rt, Action::Popout(Input::Thread(id)));
    gone(&mut rt, id)?;
    ensure!(given(&dir)?.is_empty(), "the message is there twice");
    pump_until(&mut rt, |s| s.jobs.is_empty())?;
    ensure!(store.messages(id)?.len() == 2);
    Ok(())
}

#[test]
fn one_thread_opens_in_one_terminal() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (mut rt, _store) = window(&dir, 2)?;
    act(&mut rt, Action::Popout(Input::Thread(1)));
    act(&mut rt, Action::Popout(Input::Thread(1)));
    ensure!(rt.state.note.as_deref() == Some("Another terminal is still opening."));
    gone(&mut rt, 1)?;
    act(&mut rt, Action::Popout(Input::Thread(1)));
    ensure!(rt.state.popout.going.is_none());
    ensure!(rt.state.note.as_deref() == Some("It is open in a terminal already."));
    Ok(())
}

#[test]
fn a_killed_terminal_leaves_its_draft_to_the_window() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (mut rt, store) = window(&dir, 2)?;
    let id = rt.state.active.target.thread.context("no thread")?;
    rt.paste("Written here");
    act(&mut rt, Action::Popout(Input::Thread(id)));
    gone(&mut rt, id)?;
    std::fs::write(dir.path().join("type"), "Written there")?;
    pump_until(&mut rt, |_| !dir.path().join("type").exists())?;
    kill(&dir)?;
    pump_until(&mut rt, |s| !s.popped(id) && s.home(id).is_some())?;
    ensure!(!rt.state.ids().contains(&id), "a pane opened by itself");
    let text = |s: &Studio| s.home(id).map(|p| p.draft.text.clone());
    ensure!(text(&rt.state).as_deref() == Some("Written there"));
    ensure!(store.unsent(id)?.is_none());
    drop(rt);
    let rt = open(&dir, (1420., 900.))?;
    ensure!(
        text(&rt.state).as_deref() == Some("Written there"),
        "not on disk"
    );
    Ok(())
}

#[test]
fn both_texts_stay_when_both_apps_have_one() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (mut rt, _store) = window(&dir, 1)?;
    act(&mut rt, Action::Popout(Input::Pane(1)));
    gone(&mut rt, 1)?;
    std::fs::write(dir.path().join("type"), "There")?;
    std::fs::write(dir.path().join("busy"), "")?;
    pump_until(&mut rt, |_| !dir.path().join("type").exists())?;
    click(&mut rt, "thread-1")?;
    rt.paste("Here");
    pump_until(&mut rt, |s| s.popout.asked.is_empty())?;
    let note = rt.state.note.clone().unwrap_or_default();
    ensure!(
        note.starts_with("An agent works in the terminal."),
        "{note}"
    );
    ensure!(rt.state.popped(1) && rt.state.active.draft.text == "Here");
    std::fs::write(dir.path().join("close"), "")?;
    pump_until(&mut rt, |s| !s.popped(1) && s.active.draft.text != "Here")?;
    ensure!(rt.state.active.draft.text == "There\n\nHere");
    Ok(())
}

#[test]
fn a_new_thread_goes_too_and_is_not_swept_away() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (mut rt, store) = window(&dir, 1)?;
    click(&mut rt, "new")?;
    rt.paste("Not sent yet");
    click(&mut rt, "pane-1/popout")?;
    pump_until(&mut rt, |s| {
        s.popout.going.is_none() && !s.popout.held.is_empty()
    })?;
    let id = store.snapshot()?.threads.iter().map(|t| t.id).max();
    let id = id.filter(|id| *id != 1).context("it has no thread")?;
    ensure!(rt.state.popped(id) && given(&dir)?.draft == "Not sent yet");
    pump_until(&mut rt, |s| s.thread(id).is_some())?;
    ensure!(!store.discard_blank(id)?);
    ensure!(rt.state.thread(id).is_some_and(|t| rt.state.listed(t)));
    Ok(())
}

#[test]
fn usage_and_changes_open_as_pages() -> Result<()> {
    for (opener, key, line) in [
        ("providers", "usage-popout", "--page usage 1 --from-desktop"),
        ("side", "changes-popout", "--page changes 1 --from-desktop"),
    ] {
        let dir = tempfile::tempdir()?;
        let (mut rt, _store) = window(&dir, 1)?;
        click(&mut rt, opener)?;
        click(&mut rt, key)?;
        pump_until(&mut rt, |s| {
            s.popout.going.is_none() && !s.popout.held.is_empty()
        })?;
        rt.settle_all();
        rt.frame(0.);
        ensure!(rt.find(key).is_none(), "{key}: the panel is still open");
        ensure!(rt.state.ids() == [1], "{key}: a pane went");
        for _ in 0..200 {
            if dir.path().join("line").exists() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let told = std::fs::read_to_string(dir.path().join("line"))?;
        ensure!(told == line, "{told}");
    }
    Ok(())
}

#[test]
fn the_shortcut_the_menu_and_the_search_lead_there() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (mut rt, _store) = window(&dir, 1)?;
    ensure!(
        rt.state
            .palette()
            .iter()
            .any(|e| e.title == "Open in terminal")
    );
    click(&mut rt, "pane-1/menu")?;
    ensure!(rt.find("thread-menu-shell").is_some(), "no way to a shell");
    click(&mut rt, "thread-menu-popout")?;
    gone(&mut rt, 1)?;
    act(
        &mut rt,
        Action::Reference(crate::references::Input::Menu(Some(1))),
    );
    click(&mut rt, "thread-menu-popout")?;
    pump_until(&mut rt, |s| !s.popped(1))?;
    ensure!(
        rt.state.active.target.thread == Some(1),
        "it did not come back"
    );
    let key = rune::KeyEvent {
        key: rune::Key::Command('T'),
        mods: rune::Mods::CMD,
    };
    rt.update(|s, tx| assert!(s.key(&key, tx)));
    gone(&mut rt, 1)
}

/// Pictures of the button and the marks, into the folder in `BOOCODE_PICTURES`.
#[test]
#[ignore = "draws pictures to look at"]
fn pictures() -> Result<()> {
    use rune::render::{Gpu, OFFSCREEN_FORMAT, Offscreen, Renderer, write_png};
    let out = std::env::var_os("BOOCODE_PICTURES").context("no folder")?;
    let gpu = Gpu::try_new(Gpu::instance(), None).map_err(anyhow::Error::msg)?;
    let target = Offscreen::new(&gpu.device, 1420, 900);
    let draw = |rt: &mut Runtime<Studio>, renderer: &mut Renderer, name: &str| -> Result<()> {
        rt.settle_all();
        rt.frame(0.);
        renderer.render_runtime_to_offscreen(&gpu.device, &gpu.queue, &target, rt);
        let path = Path::new(&out).join(format!("popout-{name}.png"));
        write_png(&path, 1420, 900, &target.read(&gpu.device))?;
        Ok(())
    };
    let dir = tempfile::tempdir()?;
    let (mut rt, _store) = window(&dir, 1)?;
    let mut one = Renderer::new(&gpu.device, OFFSCREEN_FORMAT);
    draw(&mut rt, &mut one, "one")?;
    click(&mut rt, "pane-1/menu")?;
    draw(&mut rt, &mut one, "menu")?;
    drop(rt);
    for (opener, name) in [("providers", "usage"), ("side", "changes")] {
        let dir = tempfile::tempdir()?;
        let (mut rt, _store) = window(&dir, 1)?;
        let mut own = Renderer::new(&gpu.device, OFFSCREEN_FORMAT);
        click(&mut rt, opener)?;
        draw(&mut rt, &mut own, name)?;
    }
    let dir = tempfile::tempdir()?;
    let (mut rt, _store) = window(&dir, 3)?;
    let mut many = Renderer::new(&gpu.device, OFFSCREEN_FORMAT);
    draw(&mut rt, &mut many, "panes")?;
    act(&mut rt, Action::Popout(Input::Thread(2)));
    gone(&mut rt, 2)?;
    draw(&mut rt, &mut many, "gone")
}

/// The real terminal app, at the path in `BOOCODE_TERMINAL`, on a terminal
/// without a window.
#[test]
#[ignore = "needs a built omarchycode-terminal"]
fn the_real_terminal_app_takes_the_draft_and_gives_it_back() -> Result<()> {
    let program = std::env::var("BOOCODE_TERMINAL")?;
    let dir = tempfile::tempdir()?;
    let (mut rt, store) = window(&dir, 2)?;
    let home = dir.path().to_string_lossy().into_owned();
    let run = r#"program=$1; export TASTO_HOME=$2 TERM=xterm-256color; shift 2
        sleep 20 |
            script -qec "stty rows 40 cols 120; exec $program $*" /dev/null >"$TASTO_HOME/screen""#;
    rt.state.popout.stand_in = Some(
        ["sh", "-c", run, "sh", &program, &home]
            .map(str::to_owned)
            .into(),
    );
    let id = rt.state.active.target.thread.context("no thread")?;
    rt.paste("Half a thought");
    attach(&mut rt, &dir, &store)?;
    pump_until(&mut rt, |s| !s.active.draft.text.is_empty())?;
    let had = unsent(&rt.state.active);
    act(&mut rt, Action::Popout(Input::Thread(id)));
    pump_until(&mut rt, |s| s.popout.going.is_none())?;
    let screen = std::fs::read_to_string(dir.path().join("screen"))?;
    ensure!(rt.state.popped(id), "{:?} {screen:?}", rt.state.note);
    std::thread::sleep(Duration::from_secs(1));
    act(
        &mut rt,
        Action::Popout(Input::Back(crate::Target {
            project: 1,
            thread: Some(id),
            parent: None,
        })),
    );
    pump_until(&mut rt, |s| !s.popped(id) && s.popout.asked.is_empty())?;
    ensure!(unsent(&rt.state.active) == had, "{:?}", rt.state.note);
    ensure!(store.unsent(id)?.is_none());
    Ok(())
}
