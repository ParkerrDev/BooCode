use super::*;
use std::os::unix::fs::PermissionsExt;

/// A stand-in for twofa that writes down what it is told.
const SCRIPT: &str = r#"#!/usr/bin/env python3
import json, os, sys
here = os.path.dirname(os.path.abspath(__file__))
given = json.load(sys.stdin)
with open(here + "/log", "a") as log:
    log.write(json.dumps(given) + "\n")
op = given["op"]
said = {"ok": True}
if op == "hello":
    said["protocol"] = 1
if op == "state":
    said.update({"state": "unlocked", "remember": True, "texts": True, "autofill": False,
        "accounts": [{"id": "a1", "issuer": "GitHub", "label": "mira", "domains": ["github.com"], "agent": False}],
        "sources": {"phone": True, "mac": False, "relay": False, "mail": True}})
if op == "unlock" and given["password"] != "open \"sesame\"":
    said = {"ok": False, "error": "that is not the master password", "code": "password"}
elif op == "unlock":
    said["keyring"] = "the keyring is locked"
if op == "add":
    said["account"] = {"id": "b2", "issuer": given.get("issuer", "Link"), "label": "", "domains": [], "agent": True}
if op == "copy":
    said["seconds"] = 45
if op == "activity":
    said["uses"] = [{"at": 7, "account": "GitHub (mira)", "what": "code", "by": "codex"}]
if op == "import":
    said.update({"locked": "password" not in given, "entries": [], "added": 0, "skipped": []})
print(json.dumps(said))
sys.exit(0 if said["ok"] else 1)
"#;

fn stand_in(dir: &Path) -> anyhow::Result<Twofa> {
    let program = dir.join("twofa");
    std::fs::write(&program, SCRIPT)?;
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o700))?;
    Ok(Twofa { program })
}

fn told(dir: &Path) -> anyhow::Result<Vec<Value>> {
    let text = std::fs::read_to_string(dir.join("log"))?;
    let lines = text.lines().map(serde_json::from_str);
    Ok(lines.collect::<std::result::Result<_, _>>()?)
}

fn secret(text: &str) -> Zeroizing<String> {
    Zeroizing::new(text.to_owned())
}

#[test]
fn the_vault_is_read_opened_and_refused() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let twofa = stand_in(dir.path())?;
    let vault = twofa.vault()?;
    assert_eq!(vault.state, Lock::Unlocked);
    assert_eq!((vault.texts, vault.autofill), (Some(true), Some(false)));
    assert!(vault.sources.phone && !vault.sources.mac);
    let account = vault
        .accounts
        .first()
        .ok_or_else(|| anyhow::anyhow!("none"))?;
    assert_eq!((account.title(), account.agent), ("GitHub", false));
    let kept = twofa.open(false, &secret("open \"sesame\""))?;
    assert_eq!(kept.as_deref(), Some("the keyring is locked"));
    let wrong = twofa.open(false, &secret("no")).err();
    let wrong = wrong.map(|e| e.to_string());
    assert_eq!(
        wrong.as_deref(),
        Some("twofa: that is not the master password")
    );
    assert!(twofa.open(false, &secret("")).is_err());
    assert_eq!(twofa.copy("a1")?, 45);
    let uses = twofa.uses()?;
    assert_eq!(uses.first().map(|u| u.by.as_str()), Some("codex"));
    Ok(())
}

#[test]
fn an_account_comes_from_a_key_or_a_link_and_changes_only_what_differs() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let twofa = stand_in(dir.path())?;
    let entry = Entry::new(" GitHub ", "mira", "github.com, gist.github.com", true);
    assert_eq!(entry.domains, ["github.com", "gist.github.com"]);
    twofa.add(&entry, &secret("JBSWY3DP"))?;
    twofa.add(&entry, &secret("otpauth://totp/x?secret=JBSWY3DP"))?;
    let account = Account {
        id: "a1".into(),
        issuer: "GitHub".into(),
        label: "mira".into(),
        domains: vec!["github.com".into()],
        agent: true,
    };
    twofa.change(&account, &entry)?;
    twofa.turn(Switch::Remember, true, &secret("pw"))?;
    twofa.turn(Switch::Texts, false, &secret(""))?;
    let all = told(dir.path())?;
    let seen: Vec<_> = all.iter().filter_map(|a| a["op"].as_str()).collect();
    assert_eq!(seen, ["add", "add", "site", "remember", "texts"]);
    let first = all.first().ok_or_else(|| anyhow::anyhow!("none"))?;
    let key = (&first["secret"], &first["issuer"]);
    assert_eq!(key, (&json!("JBSWY3DP"), &json!("GitHub")));
    let link = all.get(1).ok_or_else(|| anyhow::anyhow!("none"))?;
    assert!(link["uri"].is_string() && link.get("issuer").is_none());
    assert!(twofa.import(Path::new("/x"), &secret(""), true)?.locked);
    assert!(!twofa.import(Path::new("/x"), &secret("p"), true)?.locked);
    Ok(())
}
