use super::*;
use std::os::unix::fs::PermissionsExt;

/// A stand-in for the password manager's file requests that logs each one.
const SCRIPT: &str = r#"#!/usr/bin/env python3
import json, os, sys
here = os.path.dirname(os.path.abspath(__file__))
given = json.load(sys.stdin)
with open(here + "/log", "a") as log:
    log.write(json.dumps(given) + "\n")
op, said = given["op"], {}
if op == "hello":
    said = {"protocol": 1, "features": ["import", "export", "settings"]}
if op == "import" and given.get("check"):
    locked = "password" not in given
    entries = [{"id": 0, "name": "wifi", "title": "Wi-Fi", "kind": "password", "username": "", "sites": [],
        "group": "Home", "state": "taken", "totp": True}]
    said = {"source": "Bitwarden", "locked": locked, "wrong": False, "entries": [] if locked else entries,
        "skipped": [] if locked else [{"title": "Passport", "reason": "a file"}]}
elif op == "import":
    said = {"added": 0, "replaced": 1, "kept": 0, "totp": 1, "failed": []}
if op == "export":
    said = {"written": 12, "path": given["path"]}
if op == "settings":
    said = {"settings": {"ask_each_use": False, "clipboard_seconds": 90}}
if op == "configure":
    said = {"settings": given["settings"]}
print(json.dumps({"ok": said}))
"#;

fn stand_in(dir: &Path) -> anyhow::Result<Keep> {
    let program = dir.join("fake");
    std::fs::write(&program, SCRIPT)?;
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o700))?;
    Keep::at(program).ok_or_else(|| anyhow::anyhow!("no answer"))
}

fn last(dir: &Path) -> anyhow::Result<Value> {
    let text = std::fs::read_to_string(dir.join("log"))?;
    Ok(serde_json::from_str(
        text.lines().last().unwrap_or_default(),
    )?)
}

#[test]
fn a_file_is_opened_chosen_from_and_brought_in() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let keep = stand_in(dir.path())?;
    assert!(keep.has_files());
    let path = Path::new("/tmp/export.json");
    let none = Zeroizing::new(String::new());
    let pass = Zeroizing::new("the \"file\"".to_owned());
    assert!(keep.look(path, &none)?.locked);
    let found = keep.look(path, &pass)?;
    assert!(!found.own());
    let one = found
        .entries
        .first()
        .ok_or_else(|| anyhow::anyhow!("none"))?;
    assert_eq!((one.state, one.totp), (Standing::Taken, true));
    assert!(keep.bring_in(path, &pass, &Job::default()).is_err());
    let job = Job {
        ids: vec![0],
        taken: Taken::Replace,
        ask: true,
        twofa: true,
    };
    assert_eq!(keep.bring_in(path, &pass, &job)?.replaced, 1);
    let whole = json!({"op": "import", "path": path, "password": "the \"file\"",
        "ids": [0], "taken": "replace", "ask": true, "twofa": true});
    assert_eq!(last(dir.path())?, whole);
    Ok(())
}

#[test]
fn passwords_go_out_and_settings_stay_set() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let keep = stand_in(dir.path())?;
    let path = Path::new("/tmp/out.csv");
    assert_eq!(keep.export(path, &Zeroizing::new(String::new()))?, 12);
    let format = last(dir.path())?.get("format").cloned();
    assert_eq!(format, Some("csv".into()));
    let options = keep.options()?;
    let shown = (options.ask_each_use, options.clipboard_seconds);
    assert_eq!(shown, (false, 90));
    assert!(options.agents_generate);
    assert_eq!(keep.configure(&options)?, options);
    Ok(())
}
