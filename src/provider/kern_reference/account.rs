//! Freezes what `Profile::account` reports for a provider account: the
//! sign-in challenge it passes on, then the account status or the error.
//! Each case under `transcripts/account` runs in a fresh folder BASE, in a
//! child test process whose environment is exactly `environment`, with
//! `fake/launch` as every provider command on BASE/bin. The fake plays the
//! case's `account` scripts and appends how it was started, and each line
//! it read, to BASE/report.jsonl. The reference holds the challenge, the
//! outcome, then the report lines, with BASE written as `@BASE@`. A case
//! whose `cancel` is `before` is cancelled before it starts, and `hung`
//! once the fake waits. A case under `transcripts/models`, whose `op` is
//! `models`, lists the models of a profile whose command is `opencode`
//! through `Profile::opencode_models` and any other profile's through
//! `Profile::codex_catalog`, with the profile's `args`: one line for each
//! model, then `done`, or the error. A case under `transcripts/usage`,
//! whose `op` is `usage`, links its profile to a store in BASE/store and
//! reads the account's quota through `Store::refresh_codex_usage`: one line
//! for each window the store saves, then the plan and the reset credits,
//! or the error.
use super::{Field, cancel_when_hung, named, object, settle, transcripts, writing};
use crate::{
    AccountRequest, AccountStatus, AvailableModel, Challenge, OpenCodeModel, Profile, Store,
};
use serde_json::Value;
use std::{
    path::{Path, PathBuf},
    process::Stdio,
    sync::atomic::AtomicBool,
};
use tokio::process::Command;

/// The ignored test that runs one case.
const CHILD: &str = "provider::kern_reference::account::account_case";
/// The commands the fake answers to.
const NAMES: [&str; 4] = ["claude", "codex", "opencode", "grok"];
/// The interpreter `fake/launch` names through `env`.
const PYTHON: &str = "/usr/bin/python3";

/// The folders, link and programs every case starts from.
fn layout(root: &Path, base: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::symlink;
    for dir in ["home", "bin"] {
        std::fs::create_dir_all(base.join(dir))?;
    }
    symlink("home", base.join("link"))?;
    std::fs::write(base.join("file"), "not a folder\n")?;
    for name in NAMES {
        symlink(root.join("fake/launch"), base.join("bin").join(name))?;
    }
    // The fake's interpreter, so that the path holds nothing else and no
    // real provider is ever found on it.
    symlink(PYTHON, base.join("bin/python3"))
}

/// The whole environment a case starts with. Stale values and
/// placeholders show which variables `configure_home` replaces or removes.
fn environment(base: &Path) -> Vec<(String, String)> {
    let at = |rest: &str| format!("{}{rest}", base.display());
    let mut env = vec![
        (String::from("PATH"), at("/bin")),
        (String::from("HOME"), at("")),
    ];
    for (key, value) in [
        ("LANG", "C.UTF-8"),
        ("USER", "tester"),
        ("FAKE_CANARY", "kept"),
        ("CODEX_HOME", "stale"),
        ("CLAUDE_CONFIG_DIR", "stale"),
        ("GROK_HOME", "stale"),
        ("OPENAI_API_KEY", "placeholder"),
        ("ANTHROPIC_API_KEY", "placeholder"),
        ("ANTHROPIC_AUTH_TOKEN", "placeholder"),
        ("CLAUDE_CODE_OAUTH_TOKEN", "placeholder"),
        ("XAI_API_KEY", "placeholder"),
        ("CODEX_API_KEY", "placeholder"),
    ] {
        env.push((String::from(key), String::from(value)));
    }
    env
}

/// The case's profile, with `@BASE@` in its strings replaced by BASE.
fn profile(spec: &Value, base: &Path) -> Profile {
    let text = |key: &str| {
        spec.get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .replace("@BASE@", &base.display().to_string())
    };
    let args = spec
        .get("args")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(Value::as_str)
                .map(String::from)
                .collect()
        })
        .unwrap_or_default();
    Profile {
        name: String::from("Tester"),
        command: text("command"),
        args,
        home: spec.get("home").map(|_| PathBuf::from(text("home"))),
        usage_file: None,
        usage_account: None,
    }
}

fn request(spec: &Value) -> AccountRequest {
    match spec.get("op").and_then(Value::as_str) {
        Some("signin") => AccountRequest::SignIn,
        Some("device") => AccountRequest::Device,
        Some("signout") => AccountRequest::SignOut,
        _ => AccountRequest::Status,
    }
}

/// The challenge line, then the outcome's.
fn lines(
    challenge: Option<&Challenge>,
    outcome: &crate::Result<AccountStatus>,
) -> anyhow::Result<Vec<String>> {
    let mut lines = Vec::new();
    if let Some(c) = challenge {
        let mut fields = vec![
            ("event", Field::Text("challenge")),
            ("url", Field::Text(&c.url)),
        ];
        if let Some(code) = &c.code {
            fields.push(("code", Field::Text(code)));
        }
        lines.push(object(&fields)?);
    }
    lines.push(match outcome {
        Ok(AccountStatus::Connected(label)) => object(&[
            ("event", Field::Text("connected")),
            ("label", Field::Text(label)),
        ])?,
        Ok(AccountStatus::SignedOut) => object(&[("event", Field::Text("signed_out"))])?,
        Err(e) => object(&[
            ("event", Field::Text("error")),
            ("message", Field::Text(&e.to_string())),
        ])?,
    });
    Ok(lines)
}

/// A Codex model's line.
fn codex_model(m: &AvailableModel) -> anyhow::Result<String> {
    let levels = serde_json::to_string(&m.levels)?;
    object(&[
        ("event", Field::Text("model")),
        ("id", Field::Text(&m.id)),
        ("label", Field::Text(&m.label)),
        ("default", Field::Text(&m.default)),
        ("levels", Field::Raw(&levels)),
        (
            "preferred",
            Field::Raw(if m.preferred { "true" } else { "false" }),
        ),
    ])
}

/// The line for a model `opencode` lists.
fn opencode_model(m: &OpenCodeModel) -> anyhow::Result<String> {
    let context = m
        .context
        .map_or_else(|| String::from("null"), |n| n.to_string());
    let variants = serde_json::to_string(&m.variants)?;
    object(&[
        ("event", Field::Text("model")),
        ("id", Field::Text(&m.id)),
        ("label", Field::Text(&m.label)),
        ("context", Field::Raw(&context)),
        ("variants", Field::Raw(&variants)),
    ])
}

/// The model list's lines, then `done`, or the error.
fn models(p: &Profile) -> anyhow::Result<Vec<String>> {
    let listed = if p.command == "opencode" {
        p.opencode_models()
            .map(|list| list.iter().map(opencode_model).collect::<Vec<_>>())
    } else {
        p.codex_catalog()
            .map(|list| list.iter().map(codex_model).collect::<Vec<_>>())
    };
    match listed {
        Ok(lines) => {
            let mut lines = lines.into_iter().collect::<anyhow::Result<Vec<_>>>()?;
            lines.push(object(&[("event", Field::Text("done"))])?);
            Ok(lines)
        }
        Err(e) => Ok(vec![object(&[
            ("event", Field::Text("error")),
            ("message", Field::Text(&e.to_string())),
        ])?]),
    }
}

/// A string member of `value`, or null.
fn text_or_null<'a>(value: &'a Value, key: &str) -> Field<'a> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map_or(Field::Raw("null"), Field::Text)
}

/// The quota the store saved: a line for each window, with its percentage
/// as the bits of the binary64 value `serde_json` wrote, read back from the
/// file's text by Rust's exact parser, then the plan and the reset credits.
fn saved(text: &str) -> anyhow::Result<Vec<String>> {
    let data: Value = serde_json::from_str(text)?;
    let mut percents = text.split("\"percent\":").skip(1).map(|rest| {
        let end = rest.find([',', '}']).unwrap_or(rest.len());
        rest.get(..end).unwrap_or_default()
    });
    let mut lines = Vec::new();
    let windows = data.get("limits").and_then(Value::as_array);
    for w in windows.into_iter().flatten() {
        let percent = percents
            .next()
            .ok_or_else(|| anyhow::anyhow!("a window without its percentage"))?;
        // The number as serde_json wrote it, which the port must spell alike.
        percent.parse::<f64>()?;
        let minutes = w.get("minutes").and_then(Value::as_u64);
        lines.push(object(&[
            ("event", Field::Text("window")),
            ("label", text_or_null(w, "label")),
            ("percent", Field::Raw(percent)),
            ("resetsAt", text_or_null(w, "resetsAt")),
            ("minutes", minutes.map_or(Field::Raw("null"), Field::Number)),
        ])?);
    }
    let credits = data.get("resetCredits").unwrap_or(&Value::Null);
    let available = credits.get("available").and_then(Value::as_u64);
    lines.push(object(&[
        ("event", Field::Text("usage")),
        ("tier", text_or_null(&data, "tierLabel")),
        (
            "available",
            available.map_or(Field::Raw("null"), Field::Number),
        ),
        ("expires", text_or_null(credits, "nextExpiresAt")),
    ])?);
    Ok(lines)
}

/// The case's profile linked to a store in BASE/store, its quota refreshed
/// as P3 refreshes it, then the saved quota's lines or the error.
fn usage(spec: &Value, base: &Path) -> anyhow::Result<Vec<String>> {
    let store = Store::at(base.join("store"))?;
    let mut p = profile(spec, base);
    p.usage_file = store.codex_cache(&p);
    let file = p.usage_file.clone();
    std::fs::write(
        store.directory().join("providers.json"),
        serde_json::to_vec(&[&p])?,
    )?;
    match (store.refresh_codex_usage(&p.name), file) {
        (Ok(_), Some(file)) => saved(&std::fs::read_to_string(file)?),
        (Ok(_), None) => Err(anyhow::anyhow!("a refresh without a usage file")),
        (Err(e), _) => Ok(vec![object(&[
            ("event", Field::Text("error")),
            ("message", Field::Text(&e.to_string())),
        ])?]),
    }
}

/// One case through `Profile::account`, run by
/// `accounts_match_the_kern_reference` with BASE/bin as its path. It writes
/// the lines to BASE/events.
#[test]
#[ignore = "the account reference test runs it for each case"]
fn account_case() -> anyhow::Result<()> {
    let Some(base) = std::env::var_os("PATH")
        .map(PathBuf::from)
        .and_then(|bin| bin.parent().map(Path::to_path_buf))
    else {
        return Ok(());
    };
    let Ok(spec) = std::fs::read(base.join("case.json")) else {
        return Ok(());
    };
    let spec: Value = serde_json::from_slice(&spec)?;
    let listed = match spec.get("op").and_then(Value::as_str) {
        Some("models") => Some(models(&profile(&spec, &base))?),
        Some("usage") => Some(usage(&spec, &base)?),
        _ => None,
    };
    if let Some(lines) = listed {
        let mut text = lines.join("\n");
        text.push('\n');
        std::fs::write(base.join("events"), text)?;
        return Ok(());
    }
    let when = spec.get("cancel").and_then(Value::as_str);
    let cancel = AtomicBool::new(when == Some("before"));
    let done = AtomicBool::new(false);
    let mut challenge = None;
    let outcome = std::thread::scope(|scope| {
        if when == Some("hung") {
            scope.spawn(|| cancel_when_hung(&base.join("hung"), &cancel, &done));
        }
        let outcome = profile(&spec, &base).account(request(&spec), &cancel, |c| {
            challenge = Some(c);
        });
        done.store(true, std::sync::atomic::Ordering::Release);
        outcome
    });
    let mut text = lines(challenge.as_ref(), &outcome)?.join("\n");
    text.push('\n');
    std::fs::write(base.join("events"), text)?;
    Ok(())
}

/// Lay out a fresh BASE for one case, run it and return its lines.
async fn account(root: &Path, case: &Path) -> anyhow::Result<Vec<String>> {
    let dir = tempfile::tempdir()?;
    let base = dir.path().canonicalize()?;
    layout(root, &base)?;
    std::fs::copy(case, base.join("case.json"))?;
    let spec: Value = serde_json::from_slice(&std::fs::read(case)?)?;
    let unlink: Vec<String> = match spec.get("unlink") {
        Some(names) => serde_json::from_value(names.clone())?,
        None => Vec::new(),
    };
    for name in unlink {
        std::fs::remove_file(base.join("bin").join(name))?;
    }
    let status = Command::new(std::env::current_exe()?)
        .args(["--exact", CHILD, "--ignored", "--quiet", "--test-threads=1"])
        .env_clear()
        .envs(environment(&base))
        .stdout(Stdio::null())
        .status()
        .await?;
    anyhow::ensure!(status.success(), "{CHILD} failed for {}", case.display());
    let mut text = std::fs::read_to_string(base.join("events"))?;
    match std::fs::read_to_string(base.join("report.jsonl")) {
        Ok(report) => text.push_str(&report),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
        Err(e) => return Err(e.into()),
    }
    let text = text.replace(&base.display().to_string(), "@BASE@");
    Ok(text.lines().map(String::from).collect())
}

/// The cases under `transcripts/KIND`, side by side, against
/// `reference/KIND`.
async fn compare(kind: &str) -> anyhow::Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("kern/provider")
        .canonicalize()?;
    let mut runs = tokio::task::JoinSet::new();
    for case in transcripts(&root.join("transcripts").join(kind), "case")? {
        let root = root.clone();
        runs.spawn(async move {
            let lines = account(&root, &case).await;
            (case, lines)
        });
    }
    let mut mismatched = Vec::new();
    while let Some(joined) = runs.join_next().await {
        let (case, lines) = joined?;
        let name = case.with_extension("jsonl");
        let reference = named(&root.join("reference").join(kind), &name)?;
        settle(&lines?, &reference, writing(), &mut mismatched)?;
    }
    anyhow::ensure!(mismatched.is_empty(), "reference differs: {mismatched:?}");
    Ok(())
}

/// The account requests under `transcripts/account`.
#[tokio::test]
async fn accounts_match_the_kern_reference() -> anyhow::Result<()> {
    compare("account").await
}

/// The model lists under `transcripts/models`.
#[tokio::test]
async fn models_match_the_kern_reference() -> anyhow::Result<()> {
    compare("models").await
}

/// The quota readings under `transcripts/usage`.
#[tokio::test]
async fn usage_matches_the_kern_reference() -> anyhow::Result<()> {
    compare("usage").await
}
