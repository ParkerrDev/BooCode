use super::*;
use crate::{
    Action,
    check::click,
    tests::{pump_until, workspace},
};
use anyhow::ensure;
use omarchycode_remote::{Phones, invite_phone, join_computer};
use rune::Runtime;
use std::sync::atomic::AtomicBool;

const ECHO: &str = r#"[{"name":"Echo","command":"cat","args":[]}]"#;
const BUSY: &str = r#"[{"name":"Echo","command":"sleep","args":["30"]}]"#;

/// The other computer, with its app open.
struct Desk {
    _dir: tempfile::TempDir,
    store: Store,
    _phones: Phones,
}

fn paired(command: &str) -> Result<(tempfile::TempDir, Runtime<Studio>, Desk)> {
    let host = tempfile::tempdir()?;
    std::fs::write(host.path().join("providers.json"), command)?;
    let store = Store::at(host.path())?;
    let phones = Phones::start(&store)?;
    let code = invite_phone(&store, "sync", Some(&phones.handle()))?;
    let dir = tempfile::tempdir()?;
    let rt = workspace(&dir, 1)?;
    let here = Store::at(dir.path())?;
    let met = join_computer(&here, &code.text)?;
    omarchycode_remote::add_computer(here.directory(), met)?;
    let host = Desk {
        _dir: host,
        store,
        _phones: phones,
    };
    Ok((dir, rt, host))
}

fn start(rt: &mut Runtime<Studio>) {
    rt.update(|s, _| {
        s.setup(std::sync::Arc::new(|| {}));
        s.load_computers();
    });
    rt.frame(0.);
}

/// Opens a thread of the other computer from the list, and returns its copy.
fn open_there(rt: &mut Runtime<Studio>, there: i64) -> Result<i64> {
    start(rt);
    pump_until(rt, |s| {
        s.data.elsewhere.iter().any(|e| !e.threads.is_empty())
    })?;
    let device = rt.state.data.elsewhere.first().context("no list")?;
    let row = format!("away-{}-{there}", device.device);
    click(rt, &row)?;
    pump_until(rt, |s| s.is_away(&s.active))?;
    rt.state.active.target.thread.context("no copy")
}

fn named(host: &Desk, title: &str) -> Result<i64> {
    let id = host.store.thread(1, "Echo", None)?;
    host.store.rename_thread(id, title)?;
    Ok(id)
}

fn said(host: &Desk, thread: i64) -> Result<Vec<String>> {
    let all = host.store.messages(thread)?;
    Ok(all.into_iter().map(|m| m.body).collect())
}

/// Every word on screen, for what a person would read.
fn bodies(s: &Studio) -> Vec<String> {
    let id = s.active.target.thread;
    let page = id.and_then(|id| s.data.histories.get(&id));
    page.map_or_default(|h| h.messages.iter().map(|m| m.body.clone()).collect())
}

#[test]
fn a_thread_on_another_computer_opens_and_answers_here() -> Result<()> {
    let (dir, mut rt, host) = paired(ECHO)?;
    let there = host.store.thread(1, "Echo", None)?;
    host.store
        .run(there, "Paint the fence", &AtomicBool::new(false), |_| ())?;
    open_there(&mut rt, there)?;
    pump_until(&mut rt, |s| bodies(s).len() == 2)?;
    ensure!(
        bodies(&rt.state)
            .iter()
            .all(|b| b.contains("Paint the fence"))
    );
    for gone in ["pane-1/access", "side"] {
        ensure!(rt.find(gone).is_none(), "{gone} is about this computer");
    }
    ensure!(rt.find("pane-1/device").is_some());

    // Sent from here, it runs there and both have the same conversation.
    rt.paste("And the gate");
    click(&mut rt, "pane-1/send")?;
    pump_until(&mut rt, |s| s.jobs.is_empty() && bodies(s).len() == 4)?;
    let said = host.store.messages(there)?;
    ensure!(said.len() == 4 && said.iter().any(|m| m.body == "And the gate"));
    ensure!(rt.state.active.draft.text.is_empty());
    ensure!(rt.state.note.is_none(), "{:?}", rt.state.note);

    // No local list has the copy, and a new window shows it again.
    let id = rt.state.active.target.thread.context("no thread")?;
    let copy = rt.state.thread(id).context("not open")?;
    ensure!(!rt.state.listed(copy));
    rt.state.save_workspace()?;
    drop(rt);
    let mut rt = crate::check::open(&dir, (1420., 900.))?;
    start(&mut rt);
    ensure!(
        rt.state.active.target.thread == Some(id),
        "the pane is gone"
    );
    pump_until(&mut rt, |s| bodies(s).len() == 4)?;
    Ok(())
}

#[test]
fn a_new_thread_starts_on_the_computer_that_was_chosen() -> Result<()> {
    let (_dir, mut rt, host) = paired(ECHO)?;
    start(&mut rt);
    rt.paste("Sort the shed");
    click(&mut rt, "pane-1/device")?;
    click(&mut rt, "place-0")?;
    pump_until(&mut rt, |s| {
        matches!(s.guests.offer, Some((_, Some(Ok(_)))))
    })?;
    click(&mut rt, "place-project-1")?;
    pump_until(&mut rt, |s| s.is_away(&s.active))?;
    ensure!(rt.state.active.draft.text == "Sort the shed", "draft lost");
    ensure!(rt.find("place-0").is_none(), "the menu stayed open");
    click(&mut rt, "pane-1/send")?;
    pump_until(&mut rt, |s| s.jobs.is_empty() && bodies(s).len() == 2)?;
    let there = host.store.snapshot()?.threads;
    ensure!(there.iter().any(|t| t.title.contains("Sort the shed")));

    // Another one goes there and comes back before anything is sent.
    rt.update(|s, tx| s.act(Action::Select(Target::blank(1)), tx));
    rt.frame(0.);
    rt.paste("Sweep up");
    click(&mut rt, "pane-1/device")?;
    click(&mut rt, "place-0")?;
    pump_until(&mut rt, |s| {
        matches!(s.guests.offer, Some((_, Some(Ok(_)))))
    })?;
    click(&mut rt, "place-project-1")?;
    pump_until(&mut rt, |s| {
        s.is_away(&s.active) && s.blank_draft(&s.active)
    })?;
    click(&mut rt, "pane-1/device")?;
    click(&mut rt, "place-here")?;
    ensure!(!rt.state.is_away(&rt.state.active) && rt.state.active.draft.text == "Sweep up");
    Ok(())
}

#[test]
fn a_turn_started_there_is_followed_and_stopped_here() -> Result<()> {
    let (_dir, mut rt, host) = paired(BUSY)?;
    let there = host.store.thread(1, "Echo", None)?;
    host.store.rename_thread(there, "Watch the oven")?;
    let store = host.store.clone();
    let agent = std::thread::spawn(move || {
        let stop = AtomicBool::new(false);
        store.run(there, "Bake", &stop, |_| ()).is_err()
    });
    start(&mut rt);
    pump_until(&mut rt, |s| {
        s.data.elsewhere.iter().any(|e| !e.threads.is_empty())
    })?;
    let device = rt.state.data.elsewhere.first().context("no list")?;
    let row = format!("away-{}-{there}", device.device);
    rt.update(|s, _| s.active.draft = rune::TextEdit::new("Half a thought"));
    click(&mut rt, &row)?;
    pump_until(&mut rt, |s| {
        s.jobs.values().any(|job| job.live.turn.is_some())
    })?;
    rt.update(|s, tx| {
        s.active.draft = rune::TextEdit::new("Next idea");
        s.draft_changed(tx);
    });
    let id = rt.state.active.target.thread.context("no thread")?;
    rt.update(|s, _| {
        if let Some(job) = s.jobs.get(&id) {
            job.stop();
        }
    });
    pump_until(&mut rt, |s| s.jobs.is_empty())?;
    ensure!(host.store.inspect(there)?.status == "stopped");
    ensure!(rt.state.active.draft.text == "Next idea", "draft lost");
    agent
        .join()
        .map_err(|_| anyhow::anyhow!("agent panicked"))?;
    Ok(())
}

#[test]
fn a_message_that_cannot_be_delivered_comes_back() -> Result<()> {
    let (_dir, mut rt, host) = paired(ECHO)?;
    let there = host.store.thread(1, "Echo", None)?;
    host.store.rename_thread(there, "Water the plants")?;
    open_there(&mut rt, there)?;
    drop(host);
    rt.paste("Only the ferns");
    click(&mut rt, "pane-1/send")?;
    pump_until(&mut rt, |s| s.note.is_some())?;
    ensure!(rt.state.jobs.is_empty() && rt.state.active.draft.text == "Only the ferns");
    Ok(())
}

#[test]
fn a_new_thread_beside_a_copy_runs_on_this_computer() -> Result<()> {
    let (_dir, mut rt, host) = paired(ECHO)?;
    let there = host.store.thread(1, "Echo", None)?;
    host.store.rename_thread(there, "Oil the gate")?;
    open_there(&mut rt, there)?;
    let copied = rt.state.active.target.project;
    click(&mut rt, "pane-1/providers")?;
    ensure!(rt.find("guest-models").is_some(), "no models menu");
    crate::check::act(&mut rt, Action::Split);
    ensure!(rt.find("guest-models").is_none(), "the menu stayed open");
    let own = |s: &Studio| {
        let project = s.active.target.project;
        project != copied && s.data.overview.projects.iter().any(|p| p.id == project)
    };
    ensure!(own(&rt.state), "split into the other computer's project");
    click(&mut rt, "pane-1/title")?;
    crate::check::act(&mut rt, Action::New);
    ensure!(own(&rt.state), "started in the other computer's project");
    Ok(())
}

#[test]
fn stopping_a_turn_from_there_keeps_the_line_waiting() -> Result<()> {
    let (_dir, mut rt, host) = paired(BUSY)?;
    let there = named(&host, "Watch the oven")?;
    let store = host.store.clone();
    let agent = std::thread::spawn(move || {
        let stop = AtomicBool::new(false);
        store.run(there, "Bake", &stop, |_| ()).is_err()
    });
    let copy = open_there(&mut rt, there)?;
    pump_until(&mut rt, |s| {
        s.jobs.values().any(|job| job.live.turn.is_some())
    })?;
    rt.update(|s, tx| {
        s.active.draft = rune::TextEdit::new("Set the table");
        s.draft_changed(tx);
        s.submit();
    });
    ensure!(rt.state.active.queue.len() == 1, "{:?}", rt.state.note);
    rt.state.jobs.get(&copy).context("no job")?.stop();
    pump_until(&mut rt, |s| s.jobs.is_empty())?;
    for _ in 0..50 {
        rt.update(|s, tx| {
            s.poll(0., tx);
        });
        std::thread::sleep(Duration::from_millis(10));
    }
    ensure!(rt.state.jobs.is_empty() && rt.state.active.queue.len() == 1);
    ensure!(!said(&host, there)?.contains(&"Set the table".into()));
    agent
        .join()
        .map_err(|_| anyhow::anyhow!("agent panicked"))?;
    Ok(())
}

#[test]
fn a_message_that_arrived_never_comes_back_to_the_draft() -> Result<()> {
    let (_dir, mut rt, host) = paired(BUSY)?;
    let there = named(&host, "Pay")?;
    let copy = open_there(&mut rt, there)?;
    rt.paste("Pay the invoice");
    click(&mut rt, "pane-1/send")?;
    pump_until(&mut rt, |s| {
        s.jobs.values().any(|job| job.live.turn.is_some())
    })?;
    // What the worker says when nobody answered for minutes.
    let lost = "Lost contact. The agent may still be working there";
    rt.update(|s, tx| s.receive(Event::Finished(copy, Some(lost.into())), tx));
    ensure!(rt.state.active.draft.text.is_empty() && rt.state.active.queue.is_empty());
    ensure!(rt.state.note.as_deref() == Some(lost));
    ensure!(said(&host, there)? == ["Pay the invoice"]);
    host.store.stop_thread(there)?;
    Ok(())
}

fn doubtful(rt: &mut Runtime<Studio>, copy: i64, prompt: &str) {
    rt.update(|s, _| {
        let doubt = Doubt {
            after: 0,
            why: "It could not be reached.".into(),
        };
        s.keep_doubtful(copy, Submission::plain(prompt.into(), nowhere()), doubt);
    });
}

#[test]
fn a_message_that_may_be_there_waits_for_the_person() -> Result<()> {
    let (dir, mut rt, host) = paired(ECHO)?;
    let there = named(&host, "Pay")?;
    let copy = open_there(&mut rt, there)?;
    doubtful(&mut rt, copy, "Pay the invoice");
    rt.state.save_workspace()?;
    drop(rt);
    // It is still there after a restart, and is not sent by itself.
    let mut rt = crate::check::open(&dir, (1420., 900.))?;
    start(&mut rt);
    pump_until(&mut rt, |s| s.guests.due.contains_key(&copy))?;
    let queue = &rt.state.active.queue;
    let tag = queue.doubtful().first().context("it was dropped")?.0;
    ensure!(rt.find(&format!("queued-{tag}-doubt")).is_some(), "unsaid");
    ensure!(rt.find(&format!("queued-{tag}-edit")).is_none());
    let doubt = Doubt {
        after: 0,
        why: "It could not be reached.".into(),
    };
    let (words, why) = rt.state.doubt_words(copy, &doubt);
    ensure!(words.starts_with("It may have arrived on ") && why == doubt.why);
    ensure!(said(&host, there)?.is_empty() && rt.state.active.draft.text.is_empty());

    // Sending it again is the person's choice.
    click(&mut rt, &format!("queued-{tag}-now"))?;
    pump_until(&mut rt, |s| s.jobs.is_empty() && bodies(s).len() == 2)?;
    ensure!(rt.state.active.queue.is_empty() && said(&host, there)?.len() == 2);
    Ok(())
}

#[test]
fn a_message_that_did_arrive_leaves_the_line() -> Result<()> {
    let (_dir, mut rt, host) = paired(ECHO)?;
    let there = named(&host, "Pay")?;
    let copy = open_there(&mut rt, there)?;
    pump_until(&mut rt, |s| s.guests.due.contains_key(&copy))?;
    let stop = AtomicBool::new(false);
    host.store.run(there, "Pay the invoice", &stop, |_| ())?;
    doubtful(&mut rt, copy, "Pay the invoice");
    rt.update(|s, _| s.look_again(Some(copy)));
    pump_until(&mut rt, |s| s.active.queue.is_empty())?;
    ensure!(said(&host, there)?.len() == 2);
    Ok(())
}

#[test]
fn quitting_right_after_sending_loses_nothing() -> Result<()> {
    let (dir, mut rt, host) = paired(ECHO)?;
    let there = named(&host, "Pay")?;
    open_there(&mut rt, there)?;
    pump_until(&mut rt, |s| s.jobs.is_empty())?;
    rt.paste("Pay the invoice");
    click(&mut rt, "pane-1/send")?;
    pump_until(&mut rt, |s| !s.jobs.is_empty())?;
    rt.update(|s, tx| {
        s.finish_quit(tx);
        s.shutdown(tx);
    });
    drop(rt);
    // On a slow network it did not leave in time, and is in the draft instead.
    let arrived = said(&host, there)?
        .iter()
        .any(|body| body == "Pay the invoice");
    let mut rt = crate::check::open(&dir, (1420., 900.))?;
    start(&mut rt);
    ensure!(rt.state.active.queue.is_empty());
    ensure!(rt.state.active.draft.text == if arrived { "" } else { "Pay the invoice" });
    rt.update(|s, _| s.active.draft.clear());

    // With nobody there, it is in the draft of the next window.
    drop(host);
    rt.paste("Water the ferns");
    click(&mut rt, "pane-1/send")?;
    rt.update(|s, tx| {
        s.finish_quit(tx);
        s.shutdown(tx);
    });
    drop(rt);
    let rt = crate::check::open(&dir, (1420., 900.))?;
    ensure!(rt.state.active.draft.text == "Water the ferns");
    Ok(())
}

#[test]
fn a_copy_has_no_rename_and_can_be_removed() -> Result<()> {
    let (dir, mut rt, host) = paired(ECHO)?;
    let there = named(&host, "Oil the gate")?;
    let copy = open_there(&mut rt, there)?;
    ensure!(rt.state.thread_shortcut("rename").is_none());
    // Something unsent keeps it.
    rt.paste("Both hinges");
    crate::check::act(&mut rt, Action::Guest(Input::Remove(copy)));
    ensure!(rt.state.note.is_some() && rt.state.is_away(&rt.state.active));
    rt.update(|s, tx| {
        s.active.draft.clear();
        s.draft_changed(tx);
    });
    click(&mut rt, "pane-1/menu")?;
    click(&mut rt, "thread-menu-forget")?;
    pump_until(&mut rt, |s| s.data.copies.threads.is_empty())?;
    ensure!(rt.state.active.target.thread.is_none() && rt.state.origin(copy).is_none());
    let here = Store::at(dir.path())?;
    ensure!(here.copies()?.projects.is_empty() && host.store.thread_by_id(there).is_ok());
    Ok(())
}

#[test]
fn unpairing_can_take_the_copies_along() -> Result<()> {
    let (_dir, mut rt, host) = paired(ECHO)?;
    let there = named(&host, "Oil the gate")?;
    open_there(&mut rt, there)?;
    let device = rt.state.devices.computers.list.first();
    let device = device.context("not paired")?.id.clone();
    let forget = crate::devices::computers::Act::Forget(device, true);
    crate::check::act(&mut rt, Action::Computers(forget));
    pump_until(&mut rt, |s| s.devices.computers.list.is_empty())?;
    ensure!(rt.state.data.copies.threads.is_empty() && !rt.state.is_away(&rt.state.active));
    ensure!(omarchycode_remote::clients(&host.store)?.is_empty());
    Ok(())
}

#[test]
fn a_terminal_and_this_window_keep_the_same_doubt() -> Result<()> {
    let mut sent = Submission::plain("Pay the invoice".into(), nowhere());
    sent.doubt = Some(Doubt {
        after: 7,
        why: "It could not be reached.".into(),
    });
    let left = omarchycode::seat::Waiting::from(&sent);
    ensure!(left.doubt == sent.doubt && left.delivery.is_none());
    ensure!(Submission::from(left).doubt == sent.doubt);
    Ok(())
}
