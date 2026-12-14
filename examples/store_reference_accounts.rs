//! Exercise configuration and picker metadata in a fresh, offline store.
use anyhow::{Context, Result, ensure};
use omarchycode::{Profile, Store};
use std::{fmt::Write, io::Write as _, path::Path};

fn piece(value: &str) -> String {
    format!("{}:{value}", value.len())
}

fn optional(value: Option<&str>) -> String {
    value.map_or_else(|| "-".to_owned(), piece)
}

fn snapshot(out: &mut String, path: &Path, label: &str) -> Result<()> {
    let store = Store::at(path)?;
    let enabled = store.profiles()?;
    writeln!(out, "@{label}")?;
    for p in store.configured()?.iter().take(64) {
        let args = p.args.iter().take(64).map(|s| piece(s)).collect::<Vec<_>>();
        writeln!(
            out,
            "{} {} {} [{}] {} {} {}",
            u8::from(enabled.contains(p)),
            piece(&p.name),
            piece(&p.command),
            args.join(" "),
            optional(p.home.as_deref().and_then(Path::to_str)),
            optional(p.usage_file.as_deref().and_then(Path::to_str)),
            optional(p.usage_account.as_deref())
        )?;
    }
    Ok(())
}

fn rejected(out: &mut String, result: omarchycode::Result<()>) -> Result<()> {
    writeln!(out, "!{}", result.err().context("unexpected success")?)?;
    Ok(())
}

fn invalid(out: &mut String, store: &Store, template: &Profile) -> Result<()> {
    let initial = store.configured()?;
    for name in [
        "cOdEx",
        "CAFÉ",
        "bad/name",
        " ",
        "ééééééééééééééééééééééééé",
    ] {
        let mut bad = template.clone();
        name.clone_into(&mut bad.name);
        rejected(out, store.add_profile(bad))?;
    }
    let mut bad = template.clone();
    "New".clone_into(&mut bad.name);
    " ".clone_into(&mut bad.command);
    rejected(out, store.add_profile(bad.clone()))?;
    "opencode".clone_into(&mut bad.command);
    rejected(out, store.add_profile(bad.clone()))?;
    bad.home = None;
    bad.usage_file = Some("relative".into());
    rejected(out, store.add_profile(bad.clone()))?;
    bad.usage_file = None;
    bad.usage_account = Some(" ".into());
    rejected(out, store.add_profile(bad))?;
    rejected(out, store.set_enabled("missing", false))?;
    ensure!(initial == store.configured()?);
    Ok(())
}

fn main() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path();
    let store = Store::at(path)?;
    let mut out = String::new();
    snapshot(&mut out, path, "defaults")?;
    let profile = Profile {
        name: "Café".into(),
        command: "codex".into(),
        args: vec!["exec".into(), "two words".into(), String::new()],
        home: Some("/synthetic/a".into()),
        usage_file: Some("/synthetic/count".into()),
        usage_account: Some("sample label".into()),
    };
    store.add_profile(profile.clone())?;
    snapshot(&mut out, path, "added")?;
    invalid(&mut out, &store, &profile)?;
    store.set_enabled(&profile.name, false)?;
    store.set_enabled(&profile.name, false)?;
    snapshot(&mut out, path, "hidden")?;
    let mut changed = profile.clone();
    changed.command = "claude".into();
    changed.args = vec!["-p".into()];
    changed.usage_file = None;
    changed.usage_account = None;
    store.save_profile(Some(&profile), changed.clone())?;
    snapshot(&mut out, path, "updated")?;
    rejected(
        &mut out,
        store.save_profile(Some(&profile), profile.clone()),
    )?;
    rejected(
        &mut out,
        store.save_profile(
            Some(&changed),
            Profile {
                name: "Renamed".into(),
                ..profile.clone()
            },
        ),
    )?;
    store.set_enabled(&profile.name, true)?;
    snapshot(&mut out, path, "shown")?;
    for p in store.profiles()?.iter().take(5) {
        store.set_enabled(&p.name, false)?;
    }
    rejected(&mut out, store.set_enabled(&profile.name, false))?;
    snapshot(&mut out, path, "last")?;
    std::io::stdout().lock().write_all(out.as_bytes())?;
    Ok(())
}
