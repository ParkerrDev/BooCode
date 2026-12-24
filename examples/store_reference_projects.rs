//! Freeze local project behavior using only temporary directories.
use anyhow::{Context, Result, ensure};
use omarchycode::Store;
use std::{env, fmt::Write, fs, io::Write as _, os::unix::fs::symlink, path::Path};

fn record(store: &Store, root: &Path, title: &str, folders: &[String]) -> Result<String> {
    let before = store.snapshot()?.projects.len();
    let paths: Vec<_> = folders
        .iter()
        .take(33)
        .map(|s| root.join(s).into_os_string().into_string())
        .collect::<Result<_, _>>()
        .map_err(|_| anyhow::anyhow!("temporary path needs UTF-8"))?;
    let result = store.project(title, &paths);
    let after = store.snapshot()?;
    match result {
        Ok(id) => {
            ensure!(after.projects.len() == before.saturating_add(1));
            let p = after
                .projects
                .iter()
                .find(|p| p.id == id)
                .context("project")?;
            let mut names = Vec::new();
            for path in p.roots.iter().take(32) {
                store.verify_directory(id, path)?;
                names.push(
                    Path::new(path)
                        .strip_prefix(root)?
                        .to_str()
                        .context("path")?,
                );
            }
            Ok(format!("{}|{}", p.name, names.join("|")))
        }
        Err(err) => {
            ensure!(after.projects.len() == before);
            Ok(format!("!{err}"))
        }
    }
}

fn capture(root: &Path) -> Result<String> {
    let store = Store::at(root.join("workspace"))?;
    let mut folders = Vec::new();
    for i in 0..33 {
        let name = format!("folder {i}");
        fs::create_dir(root.join(&name))?;
        folders.push(name);
    }
    fs::create_dir(root.join("雪"))?;
    symlink("雪", root.join("alias"))?;
    fs::write(root.join("file"), b"fixture")?;
    let mut out = String::from("table projects {\n  title folders result\n");
    let cases = [
        ("  One\u{a0}".into(), vec!["folder 1".into()]),
        (
            "多".into(),
            vec!["alias".into(), "folder 2/.".into(), "folder 1".into()],
        ),
        ("Duplicate".into(), vec!["雪".into(), "alias".into()]),
        ("Repeated".into(), vec!["folder 1".into(); 2]),
        ("File".into(), vec!["file".into()]),
        ("Missing".into(), vec!["absent".into()]),
        ("\u{2003}".into(), vec!["雪".into()]),
        ("Empty".into(), vec![]),
        ("é".repeat(64), vec!["雪".into()]),
        ("é".repeat(65), vec!["雪".into()]),
        ("Max".into(), folders.iter().take(32).cloned().collect()),
        ("Overflow".into(), folders),
    ];
    for (name, paths) in cases {
        let result = record(&store, root, &name, &paths)?;
        writeln!(
            out,
            "  {} {} {}",
            serde_json::to_string(&name)?,
            serde_json::to_string(&paths.join("|"))?,
            serde_json::to_string(&result)?
        )?;
    }
    out.push_str("}\n");
    Ok(out)
}

fn main() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().canonicalize()?;
    let old = env::current_dir()?;
    env::set_current_dir(&root)?;
    let result = capture(&root);
    env::set_current_dir(old)?;
    std::io::stdout().lock().write_all(result?.as_bytes())?;
    Ok(())
}
