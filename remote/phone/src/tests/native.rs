//! The controls the iPhone draws, checked by what the pages tell it.
use super::*;
use crate::view::samples;
use anyhow::{Context, Result, ensure};
use rune::{Env, Runtime};
use serde_json::Value;

const SIZE: (f32, f32) = (402., 874.);

fn open(scene: &str) -> Result<Runtime<State>> {
    let mut state = State::initial();
    state.native.try_out();
    samples::set(&mut state, scene)?;
    let mut rt = Runtime::new(state, view::screen, SIZE, Env::new(false, 3.));
    rt.set_safe_area([62., 0., 34., 0.]);
    rt.frame(0.1);
    Ok(rt)
}

fn hear(rt: &mut Runtime<State>, key: &str, value: &str) {
    rt.update(|s, tx| s.heard(key, value, tx));
    rt.frame(0.1);
}

fn described(rt: &Runtime<State>, place: &str) -> Result<Value> {
    let all = rt.state.native.described();
    let found = all.into_iter().find(|(name, _)| name == place);
    Ok(found.with_context(|| format!("no {place}"))?.1)
}

fn at<'a>(spec: &'a Value, path: &str) -> &'a Value {
    spec.pointer(path).unwrap_or(&Value::Null)
}

/// Every key in a description that a finger can press.
fn pressed(spec: &Value, into: &mut Vec<String>) {
    match spec {
        Value::Array(all) => all.iter().for_each(|one| pressed(one, into)),
        Value::Object(facts) => {
            let words = |name| facts.get(name).and_then(Value::as_str);
            let quiet = ["still", "off", "menu", "items", "kind", "sections"];
            if let (Some(key), Some(_)) = (words("key"), words("label"))
                && !quiet.iter().any(|name| facts.contains_key(*name))
            {
                into.push(key.to_owned());
            }
            facts.values().for_each(|one| pressed(one, into));
        }
        _ => (),
    }
}

#[test]
fn every_control_on_every_page_does_something() -> Result<()> {
    for (scene, _) in samples::SCENES {
        let rt = open(scene)?;
        let mut keys = Vec::new();
        for (_, spec) in rt.state.native.described() {
            pressed(&spec, &mut keys);
        }
        ensure!(!keys.is_empty(), "{scene} has no controls");
        for key in keys {
            ensure!(rt.state.native.does(&key), "{scene}: {key} does nothing");
        }
    }
    Ok(())
}

#[test]
fn a_control_stands_where_the_page_says_and_is_read_by_its_name() -> Result<()> {
    let rt = open("chat")?;
    // The place has the name UIKit knows it by, or VoiceOver would miss it.
    for (name, _) in rt.state.native.described() {
        ensure!(rt.find(&name).is_some(), "{name} is not on the page");
    }
    let shown: Vec<_> = rt.native_views().iter().map(|v| v.points(3.).0).collect();
    ensure!(shown.len() == 3, "{} controls", shown.len());
    ensure!(shown.iter().all(|[_, y, w, _]| *y >= 0. && *w > 300.));
    Ok(())
}

#[test]
fn the_lens_changes_the_page_and_leaves_with_the_keyboard() -> Result<()> {
    let mut rt = open("threads")?;
    hear(&mut rt, "tab-usage", "");
    ensure!(rt.state.aside.tab == aside::Tab::Usage);
    let tabs = described(&rt, "home/tabs")?;
    let on: Vec<_> = at(&tabs, "/items")
        .as_array()
        .context("no tabs")?
        .iter()
        .collect();
    let ticked = on.iter().filter(|t| at(t, "/ticked") == true);
    let ticked: Vec<_> = ticked.map(|t| at(t, "/key")).collect();
    ensure!(ticked == ["tab-usage"], "{ticked:?}");
    ensure!(
        on.last()
            .is_some_and(|t| at(t, "/key") == "compose" && at(t, "/apart") == true)
    );
    let bars = rt.native_views().len();
    rt.set_keyboard_inset(310.);
    rt.frame(0.1);
    ensure!(rt.native_views().len() == bars - 1);
    Ok(())
}

#[test]
fn typed_words_arrive_and_older_ones_are_not_put_back() -> Result<()> {
    let mut rt = open("chat")?;
    hear(&mut rt, "chat/draft", "3\nTwo\nlines");
    ensure!(rt.state.draft.text == "Two\nlines");
    let card = described(&rt, "chat/draft")?;
    ensure!(at(&card, "/field/seen") == 3 && at(&card, "/field/text") == "Two\nlines");
    ensure!(at(&card, "/field/name") == "draft");
    hear(&mut rt, "tall-chat/draft", "140");
    // It glides to its new height.
    for _ in 0..10 {
        rt.frame(0.1);
    }
    let mut tall = rt.native_views().iter().map(|v| v.points(3.).0);
    ensure!(tall.any(|[_, _, _, h]| h > 160.), "the card did not grow");
    Ok(())
}

#[test]
fn a_busy_phone_only_hears_what_cannot_wait() -> Result<()> {
    let mut rt = open("chat")?;
    rt.state.busy = true;
    hear(&mut rt, "back", "");
    ensure!(rt.state.page == Page::Chat);
    hear(&mut rt, "chat/draft", "1\nStill typing");
    ensure!(rt.state.draft.text == "Still typing");
    Ok(())
}

#[test]
fn a_name_and_a_choice_come_back_from_what_is_over_the_page() -> Result<()> {
    let mut rt = open("threads")?;
    rt.update(|s, tx| s.show_sheet(Sheet::Rename(11), tx));
    rt.frame(0.1);
    let alert = described(&rt, "over")?;
    ensure!(at(&alert, "/kind") == "alert" && at(&alert, "/field/key") == "rename");
    hear(&mut rt, "rename-save", "A better name");
    ensure!(rt.state.aside.sheet.is_none());
    let mut threads = rt.state.ws.threads.iter();
    ensure!(threads.any(|t| t.id == 11 && t.title == "A better name"));
    ensure!(described(&rt, "over").is_err(), "the alert stayed");
    hear(&mut rt, "show-settled", "");
    ensure!(rt.state.aside.shown == aside::Shown::Settled);
    Ok(())
}

#[test]
fn the_keyboard_leaves_the_end_of_a_conversation_in_sight() -> Result<()> {
    let mut rt = open("chat")?;
    rt.set_keyboard_inset(336.);
    for _ in 0..60 {
        rt.frame(0.05);
    }
    let (_, y) = rt.find("copy-4").context("no last message")?;
    ensure!(y < SIZE.1 - 336. - 140., "the last message is at {y}");
    Ok(())
}
