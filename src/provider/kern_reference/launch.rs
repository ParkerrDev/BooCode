//! Capture launch arguments, environment and protocol requests from the real runner.
use super::{Request, Store, Watch, run};
use crate::{Error, Target, files::TurnFiles};
use anyhow::{Result, ensure};
use std::{env, fs, io::Write, path::Path};

pub(super) const FIXTURE: &[u8] = include_bytes!("../../../kern/provider/launch_fixture.py");
const PROMPT: &str = "Test \"π\" \\path\r\nnext\t🦀";
const MODEL: &str = "team/v1.2:abc_3-4#x@y+z";
const SECOND: &str = "other \"π\" \\dir";
const FILES: [(&str, &[u8]); 7] = [
    ("note \"π\".txt", b"draft"),
    ("example.png", b"\x89PNG\r\n\x1a\n"),
    ("frame.avif", b"0000ftypavif"),
    ("photo.jpg", &[255, 216, 255]),
    ("raw.bin", b"\x00"),
    ("icon.gif", b"GIF89a"),
    ("last.webp", b"RIFF0000WEBP"),
];

fn staged(store: &Store, thread: i64) -> crate::Result<Option<TurnFiles>> {
    let db = store.writer()?;
    db.execute(
        "INSERT INTO messages(thread,role,body) VALUES(?,'user',?)",
        rusqlite::params![thread, PROMPT],
    )?;
    let message = db.last_insert_rowid();
    let drafts = FILES
        .iter()
        .map(|(name, data)| Store::stage_in(&db, name, data))
        .collect::<crate::Result<Vec<_>>>()?;
    TurnFiles::save(&db, message, &drafts)
}

fn options(case: &str) -> (Option<&'static str>, Option<&'static str>) {
    match case {
        "files" | "multi" | "plain" | "fast" | "lean" | "missinghome" | "blank" => (None, None),
        "effortconflict" => (Some("x/model_reasoning_effort-v"), Some("high")),
        "tierconflict" => (Some("x/service_tier-v"), None),
        "space" => (Some("one two"), None),
        "persistent" => (Some(MODEL), Some("persistent")),
        "nomodel" => (None, Some("high")),
        "invalid" => (Some("--bad"), None),
        "traversal" => (Some("m..v"), None),
        "unsupported" => (Some(MODEL), Some("unknown")),
        "override" => (Some("override"), None),
        "model" | "combined" => (Some(MODEL), None),
        "full" => (Some(MODEL), Some("xhigh")),
        _ => (Some(MODEL), Some("minimal")),
    }
}

pub(super) fn request(
    store: &Store,
    root: &Path,
    provider: &str,
    case: &str,
) -> crate::Result<Request> {
    let (model, effort) = options(case);
    let text = if case == "blank" { " \t" } else { PROMPT };
    crate::validate_body(text)?;
    let target = Target::blank(1);
    let thread = store.configure_model(target, provider, model, effort)?;
    if matches!(case, "fast" | "tierconflict") || (provider == "Codex" && case == "full") {
        store.set_speed(
            Target {
                thread: Some(thread),
                ..target
            },
            provider,
            true,
        )?;
    }
    let mut profile = store.turn_profile(&store.db()?, thread, provider)?;
    if case == "full" || case == "missinghome" {
        profile.home = Some(root.join(if case == "full" { "home π" } else { "absent" }));
    }
    let mut roots = vec![root.join("work area").display().to_string()];
    if matches!(case, "full" | "multi" | "combined") {
        roots.push(root.join(SECOND).display().to_string());
        roots.push(root.join("third").display().to_string());
    }
    let files = if matches!(case, "full" | "files" | "combined") {
        staged(store, thread)?
    } else {
        None
    };
    Ok(Request {
        profile,
        roots,
        text: text.into(),
        files,
        thread: 17,
        delegated: false,
        link_pulls: false,
        session: crate::run::Session::Resume,
        control: None,
        without: crate::tools::Withheld::default(),
        lean: matches!(case, "lean" | "full"),
        reach: crate::harness::Reach::Project,
        command: None,
        watch: Some(Watch::new(store, thread, "fixture", text, None)?),
        patience: None,
        gate: crate::keep::Gate::default(),
    })
}

pub(super) fn record(dest: &Path) -> Result<()> {
    let root = env::current_dir()?;
    ensure!(env::var_os("PATH").as_deref() == Some(root.as_os_str()));
    ensure!(env::var_os("TMPDIR").as_deref() == Some(root.as_os_str()));
    let store = super::fixture_store(&root)?;
    let folder = dest.join("launch");
    fs::create_dir(&folder)?;
    for name in ["work area", SECOND, "third", "home π"] {
        fs::create_dir(root.join(name))?;
    }
    for provider in ["Claude", "Codex", "Grok"] {
        let command = provider.to_ascii_lowercase();
        ensure!(fs::read(root.join(&command))? == FIXTURE);
        for case in [
            "plain",
            "model",
            "multi",
            "lean",
            "fast",
            "full",
            "files",
            "effortconflict",
            "tierconflict",
            "space",
            "persistent",
            "minimal",
            "override",
            "nomodel",
            "invalid",
            "traversal",
            "unsupported",
            "missinghome",
            "blank",
        ] {
            let mut trace = fs::File::create_new(folder.join(format!("{command}-{case}.out")))?;
            match request(&store, &root, provider, case) {
                Ok(req) => run(&req, &mut trace, false)?,
                Err(Error::Invalid(reason)) => writeln!(trace, "failed {reason}")?,
                Err(other) => return Err(other.into()),
            }
        }
    }
    Ok(())
}
