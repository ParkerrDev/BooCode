use super::{Input, Item, Part, State};
use crate::{
    Panel,
    check::{click, open},
    tests::pump_until,
};
use anyhow::{Context, Result};
use omarchycode::{Source, setup::After, tools::Kind};

fn state() -> State {
    let (found, tools) = crate::samples::welcome::everything();
    let mut state = State::default();
    state.sample(found, tools, None);
    state
}

#[test]
fn everything_comes_unless_it_is_left_out() -> Result<()> {
    let mut ui = state();
    let all = ui.choice();
    assert!(all.threads && all.without.is_empty() && all.accounts.is_none());
    assert_eq!(all.chats, [Source::Claude, Source::OpenCode]);
    assert_eq!(
        (all.servers.as_slice(), all.tools.len()),
        (["linear".to_owned()].as_slice(), 0)
    );

    ui.turn(&Item::Agent("Cursor".into()));
    ui.turn(&Item::Chats(Source::Claude));
    ui.turn(&Item::Account("true:Codex work".into()));
    ui.turn_all(Part::Servers, Some("codex"));
    let some = ui.choice();
    assert_eq!(some.without, ["cursor"]);
    assert_eq!(some.chats, [Source::OpenCode]);
    assert_eq!(some.accounts.context("accounts")?.len(), 4);
    assert_eq!(some.tools.len(), 2);
    let codex = |t: &omarchycode::tools::Tool| t.agent == "codex" && t.kind == Kind::Server;
    assert!(some.tools.iter().all(|(t, on)| codex(t) && !on));

    ui.turn_all(Part::Threads, None);
    assert!(!ui.choice().threads);
    ui.turn_all(Part::Threads, None);
    assert!(ui.choice().threads && ui.choice().without.is_empty());
    Ok(())
}

#[test]
fn a_move_takes_every_thread_and_one_account_always_stays() {
    let mut ui = state();
    ui.turn(&Item::Agent("Cursor".into()));
    ui.choose_after(After::Move);
    assert_eq!(ui.choice().without, [""; 0]);
    ui.turn(&Item::Agent("Cursor".into()));
    assert_eq!(ui.choice().after, After::Both);
    for account in ui.items(Part::Accounts, None) {
        ui.turn(&account);
    }
    assert_eq!(ui.choice().accounts.map(|a| a.len()), Some(1));
}

/// A conversation from the terminal is found, chosen and brought over.
#[test]
fn one_press_brings_what_was_chosen() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let folder = dir.path().join(".claude/projects/site");
    std::fs::create_dir_all(&folder)?;
    let line = |kind: &str, id: &str, words: &str| {
        serde_json::json!({
            "type": kind, "uuid": id, "sessionId": "one", "cwd": dir.path(),
            "entrypoint": "cli", "timestamp": "2026-12-01T08:00:00Z",
            "message": {"role": kind, "content": words},
        })
        .to_string()
    };
    let lines = [
        line("user", "a", "Fix the header"),
        line("assistant", "b", "Done"),
    ];
    std::fs::write(folder.join("one.jsonl"), lines.join("\n"))?;
    let mut rt = open(&dir, (900., 760.))?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    rt.update(|s, tx| {
        s.welcome.place = Some(dir.path().to_owned());
        s.show(Panel::Welcome, tx);
    });
    pump_until(&mut rt, |s| s.welcome.moving())?;
    rt.frame(0.);
    assert!(
        rt.find("welcome-after").is_none(),
        "there is no T3 Code here"
    );
    click(&mut rt, "welcome-threads")?;
    click(&mut rt, "welcome-one-own-Claude")?;
    assert_eq!(rt.state.welcome.choice().chats, []);
    click(&mut rt, "welcome-one-own-Claude")?;
    click(&mut rt, "welcome-start")?;
    pump_until(&mut rt, |s| {
        s.welcome.done.is_some() && !s.data.overview.threads.is_empty()
    })?;
    rt.frame(0.);
    assert!(rt.find("welcome-waiting").is_none());
    click(&mut rt, "welcome-open")?;
    assert!(rt.state.panel.is_none());
    assert_eq!(rt.state.data.overview.threads.len(), 1);
    rt.update(|s, tx| s.welcome_input(Input::Part(Part::Accounts), tx));
    Ok(())
}
