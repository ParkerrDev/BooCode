use super::*;
use crate::{Output, Store, Tool, ToolState};
use std::os::unix::fs::PermissionsExt;

const VALUE: &str = "hunter-2-hunter";

/// A stand-in for keep: it knows one password and writes down what it is asked.
const SCRIPT: &str = r#"#!/usr/bin/env python3
import json, os, sys
here = os.path.dirname(os.path.abspath(__file__))
asked = json.load(sys.stdin)
with open(here + "/asked", "a") as log:
    log.write(json.dumps(asked) + "\n")
if os.path.exists(here + "/locked"):
    print(json.dumps({"error": "the keyring is locked"}))
    sys.exit()
value = "hunter-2-hunter"
said = {}
if asked["op"] == "hello":
    said = {"protocol": 1}
if asked["op"] == "scrub":
    held = any(value in t for t in asked["texts"])
    said = {"found": [{"name": "wifi", "label": "Wi-Fi"}] if held else [],
            "texts": [t.replace(value, "[saved secret: wifi]") for t in asked["texts"]] if held else []}
if asked["op"] == "list":
    said = {"items": [{"name": "wifi", "label": "", "asks_each_use": True, "expires": 9}], "exposures": []}
if asked["op"] == "requests":
    said = {"requests": [{"id": "1f", "reason": "to join", "state": "waiting", "kind": "use",
            "item": {"name": "wifi", "label": "Wi-Fi", "confirm": True}}]}
print(json.dumps({"ok": said}))
"#;

pub(crate) fn stand_in(dir: &Path) -> anyhow::Result<Keep> {
    let program = dir.join("keep");
    std::fs::write(&program, SCRIPT)?;
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o700))?;
    Ok(Keep::stand_in(program))
}

fn asked(dir: &Path) -> anyhow::Result<Vec<Value>> {
    let text = std::fs::read_to_string(dir.join("asked"))?;
    Ok(text
        .lines()
        .map(serde_json::from_str)
        .collect::<std::result::Result<_, _>>()?)
}

#[test]
fn keep_is_asked_and_understood() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let keep = stand_in(dir.path())?;
    let found = Keep::at(keep.program.clone());
    assert!(found.is_some_and(|k| k == keep && !k.has_files()));
    let saved = keep.saved()?;
    let item = saved.items.first().ok_or_else(|| anyhow::anyhow!("none"))?;
    assert_eq!((item.title(), item.asks_each_use), ("wifi", true));
    let waiting = keep.waiting()?;
    let one = waiting.first().ok_or_else(|| anyhow::anyhow!("none"))?;
    assert_eq!((one.kind, one.item.title()), (Asks::Use, "Wi-Fi"));
    assert!(one.item.asks_each_use);
    let entry = Entry {
        label: "Home Wi-Fi (5 GHz)".into(),
        hours: 2,
        ..Entry::default()
    };
    let value = Zeroizing::new("a \"quoted\" one".to_owned());
    assert_eq!(keep.save(&entry, Some(&value))?, "home-wi-fi-5-ghz");
    let all = asked(dir.path())?;
    let last = all.last().ok_or_else(|| anyhow::anyhow!("none"))?;
    assert_eq!(last["value"], "a \"quoted\" one");
    assert_eq!((&last["op"], &last["hours"]), (&json!("save"), &json!(2)));
    assert!(
        keep.save(&entry, Some(&Zeroizing::new(String::new())))
            .is_err()
    );
    std::fs::write(dir.path().join("locked"), "")?;
    let refused = keep.saved().err().map(|e| e.to_string());
    assert_eq!(refused.as_deref(), Some("keep: the keyring is locked"));
    Ok(())
}

#[test]
fn a_password_never_leaves_or_comes_back_as_itself() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let gate = Gate::new(Some(stand_in(dir.path())?));
    let (text, names) = gate.outgoing(&format!("join with {VALUE}"), "a message")?;
    assert_eq!(text, "join with [saved secret: wifi]");
    assert!(Gate::told(&names).is_some_and(|t| t.contains("Wi-Fi")));
    assert_eq!(gate.outgoing("hello", "a message")?.0, "hello");
    assert!(gate.attached("notes.txt", VALUE).is_err());
    assert!(gate.attached("notes.txt", "fine").is_ok());
    let mut said = 0;
    let mut emit = |_: Output<'_>| said += 1;
    let mut tool = Tool::new("Bash", ToolState::Completed).describe("cat wifi.txt");
    tool.body.output = format!("key={VALUE}\n");
    let clean = gate.tool(&tool, &mut emit);
    let clean = clean.ok_or_else(|| anyhow::anyhow!("not cleaned"))?;
    assert_eq!(clean.body.output, "key=[saved secret: wifi]\n");
    assert_eq!(clean.detail, "cat wifi.txt");
    let noted = |all: &[Value]| -> Vec<Value> {
        let placed = all.iter().filter(|a| a["place"] == "Bash output");
        placed.map(|a| a["reached"].clone()).collect()
    };
    assert_eq!(noted(&asked(dir.path())?), [json!(true)]);
    gate.cover();
    assert!(gate.tool(&tool, &mut emit).is_some());
    assert_eq!(noted(&asked(dir.path())?).len(), 1);
    assert!(gate.reply("fine", "a reply", &mut emit).is_none());
    assert!(gate.reply(VALUE, "a reply", &mut emit).is_some());
    assert_eq!(said, 0);
    Ok(())
}

#[test]
fn nothing_is_sent_while_keep_cannot_look() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let gate = Gate::new(Some(stand_in(dir.path())?));
    std::fs::write(dir.path().join("locked"), "")?;
    let why = gate.outgoing("hello", "a message").err();
    assert!(why.is_some_and(|e| e.to_string().contains("Nothing was sent")));
    let mut said = 0;
    for _ in 0..3 {
        assert!(gate.reply("text", "", &mut |_| said += 1).is_none());
    }
    assert_eq!(said, 1);
    let open = Gate::default();
    assert_eq!(open.outgoing("hello", "a message")?.0, "hello");
    Ok(())
}

#[test]
fn an_exposure_is_told_once() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path().join("app"))?;
    assert!(store.password_check()?);
    store.set_password_check(false)?;
    assert!(!store.password_check()? && store.gate()?.keep().is_none());
    let row = |place: &str, reached| Exposure {
        at: "2026-12-23T10:00:00Z".into(),
        name: "wifi".into(),
        label: "Wi-Fi".into(),
        place: place.into(),
        reached,
    };
    let rows = [row("Bash output", true), row("a message", false)];
    assert_eq!(store.note_exposures(&rows)?.len(), 2);
    assert_eq!(store.note_exposures(&rows)?.len(), 0);
    let titles: Vec<_> = store.notices()?.into_iter().map(|n| n.title).collect();
    assert_eq!(
        titles,
        ["Wi-Fi was kept from a model", "A model has read Wi-Fi"]
    );
    Ok(())
}
