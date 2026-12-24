use super::{MAX_WAITING, Place, Unsent, Waiting};
use crate::{Client, Session, Store};
use anyhow::{Context, Result, ensure};
use std::process::{Command, Stdio};

const THREAD: Place = Place::Thread(1);

fn store(dir: &tempfile::TempDir) -> Result<Store> {
    let echo = r#"[{"name":"Echo","command":"cat","args":[]}]"#;
    std::fs::write(dir.path().join("providers.json"), echo)?;
    Ok(Store::at(dir.path())?)
}

fn words(draft: &str) -> Unsent {
    Unsent {
        draft: draft.into(),
        queue: vec![Waiting {
            prompt: "Then this".into(),
            ..Waiting::default()
        }],
        running: true,
        ..Unsent::default()
    }
}

#[test]
fn one_terminal_at_a_time_and_the_next_finds_what_was_left() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (one, two) = (store(&dir)?, Store::at(dir.path())?);
    let seat = one.sit(THREAD)?.context("free")?;
    ensure!(two.sit(THREAD)?.is_none() && two.seated()?.contains(&THREAD));
    ensure!(two.sit(Place::Usage)?.is_some(), "other places are free");
    seat.save(&words("Half a thought"))?;
    ensure!(two.left_unsent()?.is_empty() && two.pick_up(1)?.is_none());
    drop(seat);
    ensure!(two.seated()?.is_empty() && two.left_unsent()? == [1]);
    let (seat, found) = two.pick_up(1)?.context("left")?;
    ensure!(found == words("Half a thought"));
    seat.save(&Unsent::default())?;
    drop(seat);
    ensure!(one.unsent(1)?.is_none() && one.left_unsent()?.is_empty());
    ensure!(std::fs::read_dir(one.seats()?)?.next().is_none(), "litter");
    Ok(())
}

#[test]
fn a_hand_over_waits_for_its_terminal_and_can_be_taken_back() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = store(&dir)?;
    store.hand_over(1, &words("Mine"))?;
    ensure!(store.left_unsent()?.is_empty() && store.pick_up(1)?.is_none());
    ensure!(store.take_back(1)? && store.unsent(1)?.is_none());
    store.hand_over(1, &words("Mine"))?;
    let seat = store.sit(THREAD)?.context("free")?;
    ensure!(!store.take_back(1)?, "it was taken from a terminal");
    ensure!(store.hand_over(1, &words("Other")).is_err());
    ensure!(store.unsent(1)? == Some(words("Mine")));
    drop(seat);
    ensure!(
        store.left_unsent()? == [1],
        "it arrived, so it is not awaited"
    );
    Ok(())
}

#[test]
fn a_click_reaches_the_terminal_and_an_old_one_does_not() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = store(&dir)?;
    store.want(1)?;
    let seat = store.sit(THREAD)?.context("free")?;
    ensure!(!seat.wanted(), "asked of the one before");
    store.want(1)?;
    ensure!(seat.wanted());
    seat.refuse()?;
    ensure!(!seat.wanted() && store.refused(1)? && !store.refused(1)?);
    ensure!(!seat.to_desktop()? && store.sent_here()?.is_empty());
    let _window = Session::reserve(&store, Client::Desktop)?;
    ensure!(store.sit(THREAD)?.context("free")?.to_desktop()?);
    ensure!(store.seated()?.is_empty());
    ensure!(store.sent_here()? == [1] && store.sent_here()?.is_empty());
    Ok(())
}

#[test]
fn only_what_can_be_opened_again_is_kept() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = store(&dir)?;
    let seat = store.sit(THREAD)?.context("free")?;
    seat.save(&words("Good"))?;
    let path = store.seats()?.join("thread-1.json");
    let before = std::fs::metadata(&path)?.modified()?;
    seat.save(&words("Good"))?;
    ensure!(std::fs::metadata(&path)?.modified()? == before, "no change");
    let mut many = words("Bad");
    many.queue = vec![many.queue.first().cloned().context("one")?; MAX_WAITING + 1];
    ensure!(seat.save(&many).is_err());
    ensure!(
        seat.save(&words(&"x".repeat(super::MAX_DRAFT + 1)))
            .is_err()
    );
    ensure!(store.unsent(1)? == Some(words("Good")));
    let usage = store.sit(Place::Usage)?.context("free")?;
    ensure!(usage.save(&words("No")).is_err());
    std::fs::write(&path, "{")?;
    ensure!(store.unsent(1).is_err());
    drop(seat);
    ensure!(store.pick_up(1).is_err() && path.exists(), "it was removed");
    Ok(())
}

#[test]
fn a_blank_thread_stays_while_a_terminal_has_it() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = store(&dir)?;
    let id = store.thread(1, "Echo", None)?;
    let seat = store.sit(Place::Thread(id))?.context("free")?;
    ensure!(!store.discard_blank(id)?);
    seat.save(&words("Soon"))?;
    drop(seat);
    ensure!(!store.discard_blank(id)?);
    ensure!(store.take_back(id)? && store.discard_blank(id)?);
    Ok(())
}

/// Not a test of its own: it sits in another process until it is killed.
#[test]
fn sits_for_another_process() -> Result<()> {
    let Some(home) = std::env::var_os("BOOCODE_SEAT_TEST") else {
        return Ok(());
    };
    let store = Store::at(std::path::Path::new(&home))?;
    let seat = store.sit(THREAD)?.context("free")?;
    seat.save(&words("Before the crash"))?;
    std::thread::sleep(std::time::Duration::from_secs(60));
    Ok(())
}

#[test]
fn a_killed_terminal_lets_go_and_leaves_its_draft() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = store(&dir)?;
    let mut other = Command::new(std::env::current_exe()?)
        .args(["--exact", "seat::tests::sits_for_another_process"])
        .env("BOOCODE_SEAT_TEST", dir.path())
        .stdout(Stdio::null())
        .spawn()?;
    let mut ready = false;
    for _ in 0..400 {
        ready = store.unsent(1)?.is_some();
        if ready {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    let held = store.seated()?.contains(&THREAD);
    other.kill()?;
    other.wait()?;
    ensure!(ready && held, "the other process did not sit down");
    ensure!(store.seated()?.is_empty(), "a dead terminal still sits");
    let (_, found) = store.pick_up(1)?.context("left")?;
    ensure!(found == words("Before the crash"));
    Ok(())
}
