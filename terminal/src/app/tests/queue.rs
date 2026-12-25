//! Messages that wait.
use super::*;

#[test]
fn a_queue_goes_in_order_while_the_person_types_on() -> Result<()> {
    let dir = folder()?;
    let mut rig = Rig::open(dir.path(), "")?;
    rig.write("hold one")?;
    rig.sees("holding hold one")?;
    rig.write("late")?;
    rig.write("soon")?;
    rig.app.act(Act::Queued {
        at: 1,
        what: Waiting::Earlier,
    })?;
    assert_eq!(rig.waiting(), ["soon", "late"]);
    rig.letters("still typing")?;
    std::fs::write(dir.path().join("go"), "")?;
    rig.sees("finished late")?;
    rig.idle()?;
    assert_eq!(calls(dir.path()), ["hold one", "soon", "late"]);
    assert_eq!(rig.draft(), "still typing");
    rig.quit()
}

#[test]
fn a_failure_holds_the_queue_and_a_restart_keeps_it() -> Result<()> {
    let dir = folder()?;
    let mut rig = Rig::open(dir.path(), "")?;
    // Fails once it is let go.
    rig.write("hold one")?;
    rig.sees("holding hold one")?;
    rig.write("fail now")?;
    rig.write("survives")?;
    std::fs::write(dir.path().join("go"), "")?;
    rig.until("the second one failed", |_| calls(dir.path()).len() == 2)?;
    rig.idle()?;
    for _ in 0..20 {
        rig.turn();
    }
    assert_eq!(rig.waiting(), ["survives"]);
    assert_eq!(calls(dir.path()), ["hold one", "fail now"]);
    rig.quit()?;
    let mut rig = Rig::open(dir.path(), "")?;
    assert_eq!(rig.waiting(), ["survives"]);
    for _ in 0..20 {
        rig.turn();
    }
    assert_eq!(calls(dir.path()).len(), 2, "nothing goes by itself");
    rig.press(KeyCode::Char('h'), ALT)?;
    rig.sees("finished survives")?;
    rig.quit()
}

#[test]
fn send_now_stops_the_agent_and_goes_first() -> Result<()> {
    let dir = folder()?;
    let mut rig = Rig::open(dir.path(), "")?;
    rig.write("hold one")?;
    rig.sees("holding hold one")?;
    rig.write("later")?;
    rig.letters("urgent")?;
    rig.press(KeyCode::Char('g'), ALT)?;
    rig.sees("finished later")?;
    rig.idle()?;
    assert_eq!(calls(dir.path()), ["hold one", "urgent", "later"]);
    rig.letters("alone")?;
    rig.press(KeyCode::Char('g'), ALT)?;
    rig.sees("finished alone")?;
    rig.quit()
}

#[test]
fn a_waiting_message_can_be_written_again() -> Result<()> {
    let dir = folder()?;
    let mut rig = Rig::open(dir.path(), "")?;
    rig.write("hold one")?;
    rig.sees("holding hold one")?;
    rig.write("accident")?;
    rig.app.act(Act::Queued {
        at: 0,
        what: Waiting::Edit,
    })?;
    assert_eq!((rig.draft().as_str(), rig.waiting().len()), ("accident", 0));
    rig.press(KeyCode::Char('u'), CTRL)?;
    rig.letters("/brain help")?;
    rig.press(KeyCode::Enter, NONE)
        .err()
        .context("Queued a local command")?;
    std::fs::write(dir.path().join("go"), "")?;
    rig.idle()?;
    assert_eq!(calls(dir.path()), ["hold one"]);
    rig.quit()
}

#[test]
fn another_account_holds_what_waits() -> Result<()> {
    let dir = folder()?;
    let mut rig = Rig::open(dir.path(), "")?;
    rig.write("hold one")?;
    rig.sees("holding hold one")?;
    rig.write("private")?;
    let file = dir.path().join("providers.json");
    let text = std::fs::read_to_string(&file)?;
    std::fs::write(&file, text.replacen("\"args\":[", "\"args\":[\"-e\",", 1))?;
    std::fs::write(dir.path().join("go"), "")?;
    rig.sees("Queue paused. Destination changed")?;
    assert_eq!(rig.waiting(), ["private"]);
    assert_eq!(calls(dir.path()), ["hold one"]);
    rig.quit()
}

#[test]
fn a_turn_sent_elsewhere_holds_what_waits() -> Result<()> {
    let dir = folder()?;
    let mut rig = Rig::open(dir.path(), "")?;
    rig.write("hold one")?;
    rig.sees("holding hold one")?;
    rig.write("private")?;
    rig.press(KeyCode::Char('h'), ALT)?;
    std::fs::write(dir.path().join("go"), "")?;
    rig.idle()?;
    elsewhere(dir.path(), 1, "from elsewhere")??;
    rig.sees("finished from elsewhere")?;
    rig.press(KeyCode::Char('h'), ALT)?;
    rig.sees("Queue paused. Another turn was sent.")?;
    assert_eq!(rig.waiting(), ["private"]);
    assert_eq!(calls(dir.path()), ["hold one", "from elsewhere"]);
    rig.quit()
}

#[test]
fn other_words_for_one_that_waits_leave_the_draft_alone() -> Result<()> {
    let dir = folder()?;
    let mut rig = Rig::open(dir.path(), "")?;
    rig.write("hold one")?;
    rig.sees("holding hold one")?;
    rig.write("first")?;
    rig.write("second")?;
    rig.letters("draft")?;
    let edit = |rig: &mut Rig| {
        let what = Waiting::Edit;
        rig.app.act(Act::Queued { at: 1, what })
    };
    edit(&mut rig)?;
    assert_eq!(rig.draft(), "second");
    // A crash now finds the draft and both messages as they were.
    rig.app.save()?;
    let kept = rig.app.store.unsent(1)?.context("Nothing was saved")?;
    assert_eq!((kept.draft.as_str(), kept.queue.len()), ("draft", 2));
    rig.letters(" thoughts")?;
    rig.press(KeyCode::Esc, NONE)?;
    assert_eq!(rig.draft(), "draft");
    assert_eq!(rig.waiting(), ["first", "second"]);
    edit(&mut rig)?;
    rig.letters(" thoughts")?;
    rig.press(KeyCode::Enter, NONE)?;
    assert_eq!(rig.draft(), "draft");
    assert_eq!(rig.waiting(), ["first", "second thoughts"]);
    std::fs::write(dir.path().join("go"), "")?;
    rig.idle()?;
    // It went on holding, and says so, until the person lets it go.
    assert!(rig.app.view.screen.panes.iter().all(|pane| pane.held));
    assert_eq!(calls(dir.path()), ["hold one"]);
    rig.press(KeyCode::Char('h'), ALT)?;
    rig.sees("finished second thoughts")?;
    rig.idle()?;
    assert_eq!(calls(dir.path()), ["hold one", "first", "second thoughts"]);
    assert!(rig.app.view.screen.panes.iter().all(|pane| !pane.held));
    assert_eq!(rig.draft(), "draft");
    rig.quit()
}
