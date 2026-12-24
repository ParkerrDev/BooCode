//! What goes on beside the conversation: nothing typed is lost, agents have
//! their own chat, and extensions change the window.
use crate::{
    Action, Panel, Studio,
    check::click,
    extend, market, refine,
    samples::beside::{bundled, found, said},
    settings::Page,
    storage, talk,
    tests::{pump_until, workspace},
};
use anyhow::{Context, Result};
use omarchycode::{Store, leftovers::Room, typed::End};
use rune::{Runtime, TextEdit};

fn at_work(dir: &tempfile::TempDir) -> Result<(Runtime<Studio>, Store)> {
    let mut rt = workspace(dir, 1)?;
    let store = Store::at(dir.path())?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    Ok((rt, store))
}

fn type_in(rt: &mut Runtime<Studio>, body: &str) {
    rt.update(|s, tx| {
        s.active.draft = TextEdit::new(body);
        s.draft_changed(tx);
        s.poll(0., tx);
    });
    rt.frame(0.);
}

#[test]
fn a_deleted_prompt_comes_back_with_one_press() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (mut rt, store) = at_work(&dir)?;
    let words = "Add a storage page.\nShow what is safe to clear.";
    type_in(&mut rt, words);
    type_in(&mut rt, "");
    click(&mut rt, "pane-1/history")?;
    assert_eq!(rt.state.active.draft.text, words);
    assert_eq!(rt.state.panel, None);
    pump_until(&mut rt, |_| {
        store
            .typed(None, "")
            .is_ok_and(|all| all.iter().any(|v| v.body == words && v.end == End::Cleared))
    })?;
    Ok(())
}

#[test]
fn the_history_shows_itself_only_after_an_undo() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (mut rt, _store) = at_work(&dir)?;
    assert!(rt.find("pane-1/history").is_none(), "nothing to bring back");
    click(&mut rt, "pane-1/prompt")?;
    rt.paste("One idea");
    rt.frame(0.);
    assert!(rt.find("pane-1/history").is_none(), "only typed");
    let ctrl = rune::Mods {
        cmd: true,
        ..rune::Mods::NONE
    };
    rt.paste(" and more");
    rt.frame(0.);
    rt.key(rune::KeyEvent {
        key: rune::Key::Command('z'),
        mods: ctrl,
    });
    rt.frame(0.);
    assert!(rt.find("pane-1/history").is_some());
    Ok(())
}

#[test]
fn a_long_prompt_gets_the_whole_pane() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (mut rt, _store) = at_work(&dir)?;
    let height = |rt: &Runtime<Studio>| {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("pane-1/input"))
            .map_or(0., |e| e.target[3])
    };
    let small = height(&rt);
    click(&mut rt, "pane-1/expand")?;
    rt.frame(1.);
    assert!(height(&rt) > small * 4., "{} of {small}", height(&rt));
    rt.paste("1. First");
    rt.key(rune::KeyEvent::from(rune::Key::Enter));
    rt.paste("2. Second");
    rt.frame(0.);
    assert_eq!(rt.state.active.draft.text, "1. First\n2. Second");
    assert!(rt.state.jobs.is_empty(), "Enter sent it");
    rt.key(rune::KeyEvent::from(rune::Key::Escape));
    rt.frame(1.);
    assert!(!rt.state.is_tall(&rt.state.active));
    assert_eq!(rt.state.active.draft.text, "1. First\n2. Second");
    Ok(())
}

#[test]
fn versions_of_a_prompt_can_be_taken_back_and_joined() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (mut rt, store) = at_work(&dir)?;
    type_in(&mut rt, "First idea that was good.");
    type_in(&mut rt, "");
    type_in(&mut rt, "Second idea.");
    pump_until(&mut rt, |_| {
        store.typed(None, "").is_ok_and(|v| !v.is_empty())
    })?;
    rt.update(|s, tx| {
        s.act(Action::Show(Panel::Typed), tx);
        tx.settle();
    });
    pump_until(&mut rt, |s| s.typed.found() > 0)?;
    rt.settle_all();
    let at = rt.state.typed.position("First idea that was good.");
    let at = at.context("the first idea is kept")?;
    rt.update(|s, tx| {
        s.act(Action::Typed(crate::typed::Input::Pick(at)), tx);
        s.act(Action::Typed(crate::typed::Input::Add(0)), tx);
    });
    assert_eq!(
        rt.state.active.draft.text,
        "Second idea.\nFirst idea that was good."
    );
    click(&mut rt, "typed-restore")?;
    assert_eq!(rt.state.panel, None);
    assert_eq!(rt.state.active.draft.text, "First idea that was good.");
    Ok(())
}

#[test]
fn what_is_typed_survives_the_window_closing_at_once() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (mut rt, store) = at_work(&dir)?;
    type_in(&mut rt, "Half a thought");
    rt.update(|s, _| s.finish_typing());
    let kept = store.typed(None, "")?;
    assert!(kept.iter().any(|v| v.body == "Half a thought"));
    Ok(())
}

#[test]
fn the_person_reads_and_joins_the_agents_chat() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (mut rt, store) = at_work(&dir)?;
    let thread = rt.state.active.target.thread.context("a thread")?;
    store.say(
        omarchycode::around::Room::Everyone,
        Some(thread),
        "Building now.",
    )?;
    rt.update(|s, tx| {
        s.act(Action::Show(Panel::Talk), tx);
        s.act(
            Action::Talk(talk::Input::Room(omarchycode::around::Room::Everyone)),
            tx,
        );
        tx.settle();
    });
    pump_until(&mut rt, |s| s.talk.messages() == 1)?;
    click(&mut rt, "talk-field")?;
    rt.paste("Go ahead");
    rt.frame(0.);
    assert_eq!(rt.state.talk.field(), "Go ahead");
    rt.update(|s, tx| s.act(Action::Talk(talk::Input::Send), tx));
    pump_until(&mut rt, |s| s.talk.messages() == 2)?;
    let all = store.chat(omarchycode::around::Room::Everyone, None, 10)?;
    assert!(
        all.iter()
            .any(|m| m.thread.is_none() && m.body == "Go ahead")
    );
    // The person's own threads stay as they were.
    assert!(store.messages(thread)?.is_empty());
    Ok(())
}

#[test]
fn an_extension_changes_the_window_and_goes_again() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (mut rt, store) = at_work(&dir)?;
    let ready = store.look_at(&bundled("zen", ""))?;
    store.add_offer(&ready)?;
    rt.update(|s, tx| {
        s.read_extensions();
        s.act(Action::Section(Page::Extensions), tx);
        tx.settle();
    });
    assert_eq!(rt.state.panel, Some(Panel::Settings));
    pump_until(&mut rt, |s| s.extend.count() == 1)?;
    assert!(!rt.state.extend.hides("usage"), "it is off until turned on");
    let hidden = store.extension("zen")?.manifest.look.hide.clone();
    let part = hidden.first().context("zen hides something")?.clone();
    click(&mut rt, "extension-on-zen")?;
    pump_until(&mut rt, |s| s.extend.hides(&part))?;
    click(&mut rt, "extension-on-zen")?;
    pump_until(&mut rt, |s| !s.extend.hides(&part))?;
    Ok(())
}

#[test]
fn a_routine_is_made_and_removed_in_settings() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (mut rt, store) = at_work(&dir)?;
    rt.update(|s, tx| {
        s.act(Action::Section(Page::Routines), tx);
        tx.settle();
    });
    click(&mut rt, "new-routine")?;
    click(&mut rt, "when-every-2-hours")?;
    click(&mut rt, "routine-what")?;
    rt.paste("Sum up what changed");
    rt.frame(0.);
    click(&mut rt, "routine-add")?;
    pump_until(&mut rt, |s| s.extend.scheduled() == 1)?;
    let all = store.routines()?;
    let made = all.first().context("a routine")?;
    assert_eq!(made.when, "every 2 hours");
    assert_eq!(made.title, "Sum up what changed");
    click(&mut rt, &format!("remove-{}", made.key.replace(':', "-")))?;
    pump_until(&mut rt, |s| s.extend.scheduled() == 0)
}

/// Clearing always asks first, and only for what is on show.
#[test]
fn clearing_asks_before_anything_goes() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 1)?;
    rt.update(|s, tx| {
        s.act(Action::Page(Panel::Storage), tx);
        let room = Room {
            total: 952_000_000_000,
            free: 7_000_000_000,
        };
        s.storage = storage::State::sample(found(), room);
        tx.settle();
    });
    rt.frame(0.);
    assert!(rt.find("storage-yes").is_none());
    click(&mut rt, "storage-clear")?;
    assert!(rt.find("storage-yes").is_some());
    click(&mut rt, "storage-no")?;
    assert!(rt.find("storage-yes").is_none());
    Ok(())
}

#[test]
fn a_refined_prompt_is_put_in_or_kept_in_the_history() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (mut rt, store) = at_work(&dir)?;
    type_in(&mut rt, "um add a page");
    let open = |rt: &mut Runtime<Studio>| {
        rt.update(|s, tx| {
            s.show(Panel::Refine, tx);
            *s.refine = refine::State::sample("um add a page", "Add a page.");
            tx.settle();
        });
        rt.frame(0.);
    };
    open(&mut rt);
    click(&mut rt, "close-panel")?;
    assert_eq!(rt.state.active.draft.text, "um add a page");
    pump_until(&mut rt, |_| {
        store
            .typed(None, "")
            .is_ok_and(|all| all.iter().any(|v| v.body == "Add a page."))
    })?;
    open(&mut rt);
    click(&mut rt, "refine-use")?;
    assert_eq!(rt.state.panel, None);
    assert_eq!(rt.state.active.draft.text, "Add a page.");
    Ok(())
}

#[test]
fn the_menu_opens_the_pages_beside_the_threads() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 1)?;
    for (item, panel) in [
        ("talk", Panel::Talk),
        ("market", Panel::Market),
        ("storage", Panel::Storage),
        ("help", Panel::Help),
    ] {
        click(&mut rt, "more")?;
        click(&mut rt, item)?;
        assert_eq!(rt.state.panel, Some(panel), "{item}");
        rt.update(|s, tx| {
            s.act(Action::Dismiss, tx);
            tx.settle();
        });
        rt.frame(0.);
    }
    rt.update(|s, tx| {
        *s.market = market::State::sample(vec![bundled("zen", "Quiet")]);
        *s.talk = talk::State::sample(said());
        *s.extend = extend::State::default();
        s.act(Action::Page(Panel::Market), tx);
        tx.settle();
    });
    Ok(())
}

/// Every icon the skill names for agents is a real one.
#[test]
fn icons_the_skill_names_are_there() -> Result<()> {
    let skill = include_str!("../../integrations/boocode/skill/boocode-extensions/SKILL.md");
    let line = skill.lines().find_map(|l| l.strip_prefix("- `icon`: "));
    for name in line
        .context("a list of icons")?
        .trim_end_matches('.')
        .split(", ")
    {
        let puzzle = matches!(extend::icon(name), crate::controls::Icon::Puzzle);
        assert!(!puzzle, "{name}");
    }
    Ok(())
}
