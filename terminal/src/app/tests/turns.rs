//! Turns of this window and of others.
use super::*;
use crate::app::clock::{self, When};

#[test]
fn a_message_is_answered_and_saved() -> Result<()> {
    let dir = folder()?;
    let mut rig = Rig::open(dir.path(), "")?;
    rig.write("hello there")?;
    rig.sees("finished hello there")?;
    rig.idle()?;
    assert_eq!(rig.draft(), "");
    let store = Store::at(dir.path())?;
    let said = messages(&store, 1)?;
    assert_eq!(said.len(), 2, "{said:?}");
    assert_eq!(calls(dir.path()), ["hello there"]);
    rig.quit()
}

#[test]
fn a_turn_elsewhere_is_followed_and_a_message_waits_for_it() -> Result<()> {
    let dir = folder()?;
    let mut rig = Rig::open(dir.path(), "")?;
    let path = dir.path().to_owned();
    let other = std::thread::spawn(move || elsewhere(&path, 1, "hold it"));
    rig.sees("holding hold it")?;
    assert!(
        rig.slot()?
            .live
            .as_ref()
            .is_some_and(super::super::live::Live::outside)
    );
    rig.write("after that")?;
    assert_eq!(rig.waiting(), ["after that"]);
    for _ in 0..30 {
        rig.turn();
    }
    assert_eq!(calls(dir.path()), ["hold it"], "it waits");
    std::fs::write(dir.path().join("go"), "")?;
    let ended = other.join().ok().context("The other window died")?;
    ended??;
    rig.sees("finished after that")?;
    rig.idle()?;
    let said = messages(&Store::at(dir.path())?, 1)?;
    let said: Vec<&str> = said.iter().map(|(_, body)| body.as_str()).collect();
    assert_eq!(calls(dir.path()), ["hold it", "after that"]);
    assert_eq!(said.len(), 4, "nothing twice: {said:?}");
    rig.quit()
}

#[test]
fn a_window_that_opens_in_the_middle_of_a_turn_shows_it() -> Result<()> {
    let dir = folder()?;
    drop(Rig::open(dir.path(), "")?);
    let path = dir.path().to_owned();
    let other = std::thread::spawn(move || elsewhere(&path, 1, "hold it"));
    let store = Store::at(dir.path())?;
    let start = Instant::now();
    while !store.inspect(1)?.running() {
        ensure!(start.elapsed() < Duration::from_secs(10), "It never began");
        std::thread::sleep(Duration::from_millis(5));
    }
    let mut rig = Rig::open(dir.path(), "1 --from-desktop")?;
    rig.sees("holding hold it")?;
    // The list can say later than the conversation when the turn began.
    rig.until("the list is here", |app| !app.board.times.is_empty())?;
    let minute = When::Working(clock::unix().saturating_sub(60));
    rig.app.board.times.fill(minute);
    rig.app.date();
    let mut panes = rig.app.view.screen.panes.iter();
    let since = panes.find_map(|p| p.started).context("It runs")?;
    assert!(since.elapsed() >= Duration::from_secs(59));
    // Closing this window leaves the turn alone.
    rig.quit()?;
    assert!(store.inspect(1)?.running());
    std::fs::write(dir.path().join("go"), "")?;
    other.join().ok().context("The other window died")???;
    assert_eq!(calls(dir.path()), ["hold it"]);
    Ok(())
}

#[test]
fn two_windows_never_run_one_thread_at_once() -> Result<()> {
    let dir = folder()?;
    let mut rig = Rig::open(dir.path(), "")?;
    rig.write("hold mine")?;
    rig.sees("holding hold mine")?;
    let refused = elsewhere(dir.path(), 1, "me too")?;
    assert!(refused.is_err(), "the second one is refused");
    let said = messages(&Store::at(dir.path())?, 1)?;
    assert!(
        !said.iter().any(|(_, body)| body == "me too"),
        "before it is saved"
    );
    std::fs::write(dir.path().join("go"), "")?;
    rig.sees("finished hold mine")?;
    assert_eq!(calls(dir.path()), ["hold mine"]);
    rig.quit()
}

/// The other one started after this window looked, so it is sent and refused.
#[test]
fn a_message_that_was_refused_comes_back() -> Result<()> {
    let dir = folder()?;
    let mut rig = Rig::open(dir.path(), "")?;
    let path = dir.path().to_owned();
    let other = std::thread::spawn(move || elsewhere(&path, 1, "hold it"));
    let store = Store::at(dir.path())?;
    let start = Instant::now();
    while !store.inspect(1)?.running() {
        ensure!(start.elapsed() < Duration::from_secs(10), "It never began");
        std::thread::sleep(Duration::from_millis(5));
    }
    // This window has not heard of it yet.
    rig.write("too late")?;
    rig.until("it comes back", |app| {
        app.all()
            .all(|(s, _)| !s.live.as_ref().is_some_and(super::super::live::Live::here))
    })?;
    let kept = rig.draft() == "too late" || rig.waiting() == ["too late"];
    assert!(kept, "{:?} {:?}", rig.draft(), rig.waiting());
    std::fs::write(dir.path().join("go"), "")?;
    other.join().ok().context("The other window died")???;
    assert_eq!(calls(dir.path()), ["hold it"]);
    rig.quit()
}

#[test]
fn escape_twice_stops_the_agent() -> Result<()> {
    let dir = folder()?;
    let mut rig = Rig::open(dir.path(), "")?;
    rig.write("hold on")?;
    rig.sees("holding hold on")?;
    rig.press(KeyCode::Esc, NONE)?;
    assert!(rig.app.working(), "once only asks");
    rig.press(KeyCode::Esc, NONE)?;
    rig.idle()?;
    assert!(!rig.text().contains("finished hold on"));
    rig.quit()
}

/// A stop that comes late belongs to its own pane.
#[test]
fn a_late_stop_keeps_the_words_under_the_pane_in_use() -> Result<()> {
    let dir = folder()?;
    let mut rig = Rig::open(dir.path(), "")?;
    rig.app.create(None, true)?;
    let words = "The conversation changed.";
    rig.app.view.say(words);
    let stopped = || run::Done::new(Err(run::Failure::Stopped));
    rig.app.finish(1, stopped())?;
    assert_eq!(rig.app.view.notice, words);
    rig.app.open_sheet(Over::Palette)?;
    rig.app.finish(2, stopped())?;
    assert_eq!(rig.app.view.notice, words);
    rig.app.view.sheet = None;
    rig.app.finish(2, stopped())?;
    assert_eq!(rig.app.view.notice, "Stopped");
    Ok(())
}
