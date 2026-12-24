//! Exercise only profile metadata in a disposable Rust store.
use omarchycode::{Error, Profile, Result, Store};
use std::{io::Write, path::Path};

fn snapshot(out: &mut Vec<u8>, store: &Store, stage: &str) -> Result<()> {
    let enabled = store.profiles()?;
    writeln!(out, "@{stage}")?;
    for (id, p) in (1..=64).zip(store.configured()?) {
        if p.command == "codex" {
            let visible = u8::from(enabled.contains(&p));
            write!(out, "{id} {:?} {visible} ", p.name)?;
            match p.home {
                Some(home) => writeln!(out, "{home:?}")?,
                None => writeln!(out, "~")?,
            }
        }
    }
    Ok(())
}

fn changed(store: &Store, before: &Profile, home: Option<&str>) -> Result<Profile> {
    let mut next = before.clone();
    next.home = home.map(Into::into);
    store.save_profile(Some(before), next.clone())?;
    Ok(next)
}

fn capture(store: &Store) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    snapshot(&mut out, store, "defaults")?;
    let base = store
        .configured()?
        .into_iter()
        .find(|p| p.command == "codex")
        .ok_or_else(|| Error::Invalid("Missing Codex preset".into()))?;
    let mut work = base.clone();
    work.name = "Café 工作".into();
    work.args = vec!["exec".into(), "a b".into(), String::new()];
    store.add_profile(work.clone())?;
    store.set_enabled(&work.name, false)?;
    snapshot(&mut out, store, "hidden")?;
    let linked = changed(store, &work, Some("/synthetic/雪 \"one\"\\two"))?;
    snapshot(&mut out, store, "linked")?;
    let stale = changed(store, &work, None)
        .err()
        .ok_or_else(|| Error::Invalid("Accepted stale profile".into()))?;
    writeln!(out, "!{stale}")?;
    let moved = changed(store, &linked, Some("/synthetic/two"))?;
    snapshot(&mut out, store, "moved")?;
    // The Rust importer searches configured profiles, including hidden ones.
    let path = Path::new("/synthetic//./two/");
    if !store
        .configured()?
        .iter()
        .take(64)
        .any(|p| p.command == "codex" && p.home.as_deref() == Some(path))
    {
        return Err(Error::Invalid("Missing duplicate binding".into()));
    }
    changed(store, &moved, None)?;
    snapshot(&mut out, store, "unlinked")?;
    changed(store, &base, Some("/synthetic/two"))?;
    snapshot(&mut out, store, "reused")?;
    Ok(out)
}

fn main() -> Result<()> {
    let store = Store::at("links")?;
    std::io::stdout().lock().write_all(&capture(&store)?)?;
    Ok(())
}
