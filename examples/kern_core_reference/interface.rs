//! Only the old window and stored interface enter as JSON. The test stream
//! describes native settings by six flags and length-prefixed model fields.
use crate::{
    Cases,
    workspace::{Workspace, observe},
};
use anyhow::{Context, Result, ensure};
use omarchycode::{
    Error,
    interface::{Chat, Interface, Preset, Width},
};
use std::{fmt::Write, path::Path};

fn render(value: &Interface) -> Result<String> {
    let mut out = String::new();
    for flag in [
        value.chat.large,
        value.chat.command_send,
        value.chat.plain,
        value.wide == Width::Full,
        value.compact,
        value.recent,
    ] {
        out.push(if flag { '1' } else { '0' });
    }
    let models = &value.models;
    for (tag, items) in [
        ('f', &models.favorites),
        ('h', &models.hidden),
        ('c', &models.custom),
    ] {
        for (p, m) in items {
            write!(out, "{tag}{}:{p}{}:{m}", p.len(), m.len())?;
        }
    }
    for (p, m) in &models.order {
        write!(out, "o{}:{p}{}:{m}", p.len(), m.len())?;
    }
    for item in &models.presets {
        let (p, m) = (&item.provider, &item.model);
        write!(out, "p{}:{p}{}:{m}", p.len(), m.len())?;
        if let Some(e) = &item.effort {
            write!(out, "{}:{e}", e.len())?;
        } else {
            out.push('-');
        }
    }
    Ok(out)
}

fn import_result(w: &Workspace, kind: &str, body: &str) -> Result<String> {
    w.db.execute("DELETE FROM interface", [])?;
    if kind == "window" {
        std::fs::write(w.store.directory().join("desktop-1.json"), body)?;
    } else {
        w.db.execute(
            "INSERT INTO interface(id,revision,body) VALUES(1,7,?)",
            [body],
        )?;
    }
    match w.store.interface() {
        Ok(snapshot) => Ok(format!(
            "{} {}",
            snapshot.revision,
            render(&snapshot.value)?
        )),
        Err(Error::Data(_)) => Ok("Invalid JSON".to_owned()),
        Err(Error::Invalid(message)) => Ok(message),
        Err(other) => Err(other.into()),
    }
}

fn import(w: &Workspace, cases: &mut Cases, kind: &str, body: &str) -> Result<()> {
    let result = import_result(w, kind, body)?;
    cases.observed(
        [if kind == "window" { "window" } else { "7" }, body],
        &result,
    )
}

// Store the recipe and Rust result without committing a large ignored draft.
fn window_limits(w: &Workspace, dir: &Path) -> Result<()> {
    const TEMPLATE: &str = r#"{"v":2,"open":[{"draft":"*"}],"models":{"favorites":[["A","b"]]},"display":{"compact":true}}"#;
    let mut results = String::new();
    writeln!(results, "{TEMPLATE}")?;
    let overhead = TEMPLATE.len().checked_sub(1).context("missing marker")?;
    for size in [1_048_577_usize, 16_777_216, 16_777_217] {
        let count = size.checked_sub(overhead).context("template too long")?;
        let body = TEMPLATE.replace('*', &"x".repeat(count));
        ensure!(body.len() == size);
        let result = import_result(w, "window", &body)?;
        writeln!(results, "{size} {result}")?;
    }
    std::fs::write(dir.join("window-limits.txt"), results)?;
    Ok(())
}

fn imports(w: &Workspace, dir: &Path) -> Result<()> {
    let mut cases = Cases::default();
    for models in [
        r"{}",
        r#"{"favorites":[["日","z"],["A","b"],["A","a"],["A","b"]]}"#,
        r#"{"order":[["A","z"],["A","a"],["A","z"]],"hidden":[["B","b"]],"custom":[["A","c"]]}"#,
        r#"{"presets":[{"model":"b","provider":"X","effort":"high"},{"provider":"A","model":"a","effort":null}]}"#,
        r#"{"custom":[["\u00c9","a/b"]]}"#,
        r#"{"favorites":[["A","x","y"]]}"#,
        r#"{"favorites":[["A"]]}"#,
        r#"{"favorites":["A","b"]}"#,
        r#"{"custom":[[false,"x"]]}"#,
        r#"{"order":[["A","a:/b"]]}"#,
        r#"{"order":null}"#,
        r#"{"presets":[{}]}"#,
        r#"{"presets":[{"provider":"A","model":"a","effort":""}]}"#,
        r#"{"presets":[{"provider":"A","model":"a","unknown":0}]}"#,
        r#"{"hidden":[],"hidden":[]}"#,
        r#"{"unknown":1}"#,
        r#"{"imported_t3":true}"#,
        r#"{"imported_t3":null}"#,
        "null",
        "true",
    ] {
        import(
            w,
            &mut cases,
            "window",
            &format!(
                r#"{{"models":{models},"display":{{"chat":{{"plain":true}},"recent":true}}}}"#
            ),
        )?;
        import(
            w,
            &mut cases,
            "stored",
            &format!(
                r#"{{"compact":true,"models":{models},"wide":"Full","chat":{{"large":true}},"recent":false}}"#
            ),
        )?;
    }
    extra_imports(w, &mut cases)?;
    cases.invalid(["window", "{}"])?;
    cases.save(dir, "interface_import")?;
    Ok(())
}

fn extra_imports(w: &Workspace, cases: &mut Cases) -> Result<()> {
    for body in [
        "",
        "{",
        "{}",
        "[]",
        "null",
        r#"{"open":[{"draft":"ignored"}],"display":{"inspector":1}}"#,
        r#"{"display":{"wide":"Reading","compact":true,"chat":{"command_send":true}}}"#,
        r#"{"display":{"chat":{"extra":true}}}"#,
        r#"{"display":{"compact":0}}"#,
        r#"{"display":{"wide":"full"}}"#,
        r#"{"display":{"recent":true,"recent":false}}"#,
        r#"{"models":{},"chat":{},"wide":"Full","compact":true,"recent":false,"unknown":4}"#,
        r#"{"models":{},"chat":{},"wide":"Reading","compact":false}"#,
    ] {
        for kind in ["window", "stored"] {
            import(w, cases, kind, body)?;
        }
    }
    Ok(())
}

fn save(
    w: &Workspace,
    cases: &mut Cases,
    (revision, expected): (i64, i64),
    old: &Interface,
    next: &Interface,
) -> Result<()> {
    w.db.execute("DELETE FROM interface", [])?;
    if revision > 0 {
        w.db.execute(
            "INSERT INTO interface(id,revision,body) VALUES(1,?,?)",
            rusqlite::params![revision, serde_json::to_string(old)?],
        )?;
    }
    let result = observe(
        w.store.save_interface(expected, next),
        |n| Ok(n.to_string()),
    )?;
    if revision > 0 {
        let saved = w.store.interface()?;
        ensure!(
            &saved.value
                == if result.parse::<i64>().is_ok() {
                    next
                } else {
                    old
                }
        );
    }
    cases.observed(
        [
            &revision.to_string(),
            &expected.to_string(),
            &render(old)?,
            &render(next)?,
        ],
        &result,
    )
}

fn display(bits: u8) -> Interface {
    Interface {
        chat: Chat {
            large: bits & 1 != 0,
            command_send: bits & 2 != 0,
            plain: bits & 4 != 0,
        },
        wide: if bits & 8 != 0 {
            Width::Full
        } else {
            Width::Reading
        },
        compact: bits & 16 != 0,
        recent: bits & 32 != 0,
        ..Interface::default()
    }
}

pub fn freeze(dir: &Path) -> Result<()> {
    let w = Workspace::new()?;
    window_limits(&w, dir)?;
    imports(&w, dir)?;
    migration(&w, dir)?;
    let mut cases = Cases::default();
    let old = display(0);
    for bits in 0..64 {
        save(&w, &mut cases, (5, 5), &old, &display(bits))?;
    }
    let mut next = display(0);
    next.models.favorites.insert(("日".into(), "a".into()));
    next.models.order = vec![("A".into(), "m".into()), ("A".into(), "n".into())];
    next.models.presets.push(Preset {
        provider: "A".into(),
        model: "m".into(),
        effort: Some("low".into()),
    });
    for revision in [0, 1, 9, i64::MAX] {
        for expected in [revision, 0, 7] {
            save(&w, &mut cases, (revision, expected), &old, &next)?;
            save(&w, &mut cases, (revision, expected), &next, &next)?;
        }
    }
    let mut changed = next.clone();
    changed.models.order.reverse();
    save(&w, &mut cases, (1, 1), &next, &changed)?;
    for n in [8, 9] {
        changed.models.presets.resize(
            n,
            Preset {
                provider: "A".into(),
                model: "m".into(),
                effort: None,
            },
        );
        save(&w, &mut cases, (1, 1), &next, &changed)?;
    }
    for n in [256, 257, 1024, 1025] {
        changed.models.presets.clear();
        changed.models.favorites = (0..n).map(|k| ("A".into(), format!("m{k}"))).collect();
        save(&w, &mut cases, (1, 1), &next, &changed)?;
        changed.models.custom.clone_from(&changed.models.favorites);
        save(&w, &mut cases, (1, 1), &next, &changed)?;
        changed.models.custom.clear();
    }
    for expected in [1, 2] {
        changed.models.favorites.clear();
        changed.models.order.push(("A".into(), "../bad".into()));
        save(&w, &mut cases, (1, expected), &next, &changed)?;
    }
    cases.invalid(["1", "1", "000000", "000000"])?;
    cases.save(dir, "interface_save")?;
    Ok(())
}

fn pairs(keys: &[(String, String)]) -> Result<String> {
    let mut text = String::new();
    for (p, m) in keys {
        write!(text, "{}:{p}{}:{m}", p.len(), m.len())?;
    }
    Ok(text)
}

fn imported(
    w: &Workspace,
    cases: &mut Cases,
    body: &str,
    source: &omarchycode::T3Preferences,
) -> Result<()> {
    w.db.execute_batch("DELETE FROM interface; DELETE FROM t3_configuration;")?;
    w.db.execute(
        "INSERT INTO t3_configuration VALUES(1,?,'{}')",
        [serde_json::to_string(source)?],
    )?;
    std::fs::write(w.store.directory().join("desktop-1.json"), body)?;
    let flags: String = [source.large, source.command_send, source.wide]
        .into_iter()
        .map(|v| match v {
            Some(true) => '1',
            Some(false) => '0',
            None => '-',
        })
        .collect();
    let result = observe(w.store.interface(), |saved| render(&saved.value))?;
    cases.observed(
        [
            body,
            &flags,
            &pairs(&source.hidden)?,
            &pairs(&source.favorites)?,
            &pairs(&source.custom)?,
            &pairs(&source.order)?,
        ],
        &result,
    )
}

fn migration(w: &Workspace, dir: &Path) -> Result<()> {
    let mut cases = Cases::default();
    let a = ("A".to_owned(), "a".to_owned());
    let b = ("B".to_owned(), "b".to_owned());
    let bad = ("bad!".to_owned(), "x".to_owned());
    let mut source = omarchycode::T3Preferences {
        hidden: vec![a.clone(), bad.clone()],
        favorites: vec![a.clone(), b.clone()],
        custom: vec![b.clone(), bad.clone()],
        order: vec![bad.clone(), b.clone(), b.clone(), a.clone()],
        ..Default::default()
    };
    for flags in [
        (None, None, None),
        (Some(true), Some(false), Some(true)),
        (Some(false), Some(true), Some(false)),
    ] {
        (source.large, source.command_send, source.wide) = flags;
        for body in [
            "{}",
            r#"{"models":{"imported_t3":true}}"#,
            r#"{"models":{"favorites":[["A","a"]],"hidden":[["B","b"]],"order":[["A","old"]]}}"#,
            r#"{"display":{"wide":"Full","chat":{"large":true,"plain":true}}}"#,
        ] {
            imported(w, &mut cases, body, &source)?;
        }
    }
    for n in [255, 256, 257] {
        source.order = vec![bad.clone(); n];
        source.order.extend([a.clone(), b.clone()]);
        source.custom.clone_from(&source.order);
        source.hidden.clone_from(&source.order);
        source.favorites.clone_from(&source.order);
        imported(w, &mut cases, "{}", &source)?;
        source.order = vec![b.clone(); n];
        imported(w, &mut cases, "{}", &source)?;
    }
    cases.invalid(["{}", "---", "", "", "", ""])?;
    cases.save(dir, "interface_seed")?;
    Ok(())
}
