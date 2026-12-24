use anyhow::{Context, Result, ensure};
use omarchycode::{AccountRequest as Op, AccountStatus as Status, Profile, Reach, Store, Target};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::Path,
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
};

fn sign_in(root: &Path, profile: &Profile) -> Result<()> {
    let cancel = AtomicBool::new(false);
    let account = |op| profile.account(op, &cancel, |_| {});
    assert_eq!(account(Op::Status)?, Status::SignedOut);
    for op in [Op::SignIn, Op::Device] {
        let mut seen = false;
        let result = profile.account(op, &cancel, |step| {
            seen = true;
            assert_eq!(step.url, "https://auth.openai.com/example");
            assert_eq!(step.code.is_some(), op == Op::Device);
        })?;
        assert!(seen && matches!(result, Status::Connected(_)));
        assert_eq!(account(Op::SignOut)?, Status::SignedOut);
    }
    fs::write(root.join("decline"), "")?;
    assert!(account(Op::SignIn).is_err());
    fs::write(root.join("redirect"), "")?;
    let mut opened = false;
    assert!(
        profile
            .account(Op::SignIn, &cancel, |_| {
                opened = true;
            })
            .is_err()
    );
    assert!(!opened);
    fs::remove_file(root.join("redirect"))?;
    fs::remove_file(root.join("cancelled"))?;
    fs::write(root.join("wait"), "")?;
    let result = profile.account(Op::Device, &cancel, |_| {
        cancel.store(true, Ordering::Release);
    });
    assert!(matches!(result, Err(omarchycode::Error::Stopped)));
    assert!(root.join("cancelled").is_file());
    Ok(())
}

fn inspect_actions(store: &Store, root: &Path) -> Result<()> {
    let path = root.join("registered");
    fs::create_dir(&path)?;
    let folder = path.display().to_string();
    let project = store.project("Test", std::slice::from_ref(&folder))?;
    let log = store.action_log(project, &folder)?;
    let current = log.actions.first().context("action missing")?;
    assert_eq!(log.history.first(), Some(current));
    assert_eq!(current.author.as_deref(), Some("test user"));
    assert_eq!(current.created, Some(1_797_000_000));
    let old = log.history.last().context("revision missing")?;
    assert_eq!(old.source.as_deref(), Some("Claude"));
    assert!(old.author.is_none());
    let detail = store.action_evidence(project, &folder, current)?;
    assert_eq!(detail.examples, 2);
    assert_eq!(detail.reads, ["lines"]);
    let mut other = current.clone();
    other.action = "count-words".into();
    assert!(store.action_evidence(project, &folder, &other).is_err());
    assert!(store.action_log(project, "/").is_err());
    fs::rename(&path, root.join("relocated"))?;
    fs::create_dir(&path)?;
    assert!(store.action_evidence(project, &folder, current).is_err());
    Ok(())
}

fn alternate_models(store: &Store) -> Result<()> {
    for (command, args) in [
        ("agy", vec!["--disable-slash-commands".into()]),
        ("grok", vec!["--prompt-file".into(), "/dev/stdin".into()]),
    ] {
        store.add_profile(Profile {
            name: command.into(),
            command: command.into(),
            args,
            home: None,
            usage_file: None,
            usage_account: None,
        })?;
        let id = store.configure_model(Target::blank(1), command, Some("test-id"), Some("low"))?;
        if command == "grok" {
            let mut decision = None;
            store.run_notified(
                id,
                "review tool",
                &AtomicBool::new(false),
                (
                    |_| {},
                    |output| {
                        if let omarchycode::Output::Permission(Some(p)) = output {
                            assert!(p.what.contains("sample.txt"));
                            decision = Some(store.decide(id, &p.ticket, true));
                        }
                    },
                ),
            )?;
            decision.context("missing Grok approval")??;
            let error = store
                .run(id, "end early", &AtomicBool::new(false), |_| {})
                .err()
                .context("empty turn")?;
            ensure!(error.to_string().contains("without a reply"));
        }
        store.run(id, "inspect --model fake", &AtomicBool::new(false), |_| {})?;
        assert!(
            store
                .messages(id)?
                .last()
                .is_some_and(|m| m.body.trim() == "received")
        );
    }
    Ok(())
}

fn account_output_limits(root: &Path, profile: &Profile) -> Result<()> {
    let case = root.join("account-output");
    let status = || profile.account(Op::Status, &AtomicBool::new(false), |_| {});
    fs::write(&case, "exact")?;
    assert_eq!(status()?, Status::SignedOut);
    for stream in ["stdout", "stderr"] {
        fs::write(&case, stream)?;
        let error = status().err().context("oversized response accepted")?;
        assert_eq!(
            error.to_string(),
            "Provider exceeded the sign-in response limit",
            "{stream}"
        );
    }
    fs::remove_file(case)?;
    Ok(())
}

fn exercise(root: &Path) -> Result<()> {
    let store = Store::at(root)?;
    // The fixture's agents ask before they act.
    store.set_reach(Reach::Project)?;
    inspect_actions(&store, root)?;
    let mut codex = store
        .configured()?
        .into_iter()
        .find(|p| p.command == "codex")
        .context("codex profile")?;
    codex.home = Some(root.into());
    let mut claude = codex.clone();
    claude.command = "claude".into();
    account_output_limits(root, &claude)?;
    for op in [Op::SignIn, Op::SignOut] {
        let value = claude.account(op, &AtomicBool::new(false), |_| {})?;
        assert_eq!(matches!(value, Status::Connected(_)), op == Op::SignIn);
    }
    sign_in(root, &codex)?;
    let original = store
        .configured()?
        .into_iter()
        .find(|p| p.name == codex.name)
        .context("original")?;
    store.save_profile(Some(&original), codex.clone())?;
    let id = store.configure_model(
        Target::blank(1),
        &codex.name,
        Some("test-one"),
        Some("high"),
    )?;
    let target = Target {
        thread: Some(id),
        ..Target::blank(1)
    };
    assert_eq!(store.set_speed(target, &codex.name, true)?, id);
    store.run(id, "fixture", &AtomicBool::new(false), |_| {})?;
    assert!(
        store
            .messages(id)?
            .last()
            .is_some_and(|m| m.body.trim() == "verified")
    );
    assert!(
        store
            .configure_model(target, "Claude", Some("opus"), None)
            .is_err()
    );
    assert_eq!(store.thread_by_id(id)?.provider, codex.name);
    let models = codex.codex_catalog()?;
    assert_eq!(
        models.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(),
        ["test-one", "test-two"]
    );
    assert!(models.first().is_some_and(|m| m.levels == ["high"]));
    alternate_models(&store)
}

#[test]
fn provider_session_protocol() -> Result<()> {
    if std::env::var_os("TASTO_FIXTURE").is_some() {
        let root = std::env::current_dir()?;
        ensure!(fs::read(root.join("codex"))? == include_bytes!("provider-fixture.py"));
        ensure!(std::env::var_os("PATH").as_deref() == Some(root.as_os_str()));
        return exercise(&root);
    }
    let temp = tempfile::tempdir()?;
    let root = temp.path().canonicalize()?;
    for name in ["codex", "claude", "pbrain", "grok", "agy"] {
        let path = root.join(name);
        fs::write(&path, include_bytes!("provider-fixture.py"))?;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    }
    std::os::unix::fs::symlink("/usr/bin/python3", root.join("python3"))?;
    let result = Command::new(std::env::current_exe()?)
        .args(["--exact", "provider_session_protocol", "--nocapture"])
        .env_clear()
        .current_dir(&root)
        .env("PATH", &root)
        .env("HOME", &root)
        .env("TASTO_FIXTURE", "1")
        .env("ANTHROPIC_API_KEY", "fixture")
        .env("OPENAI_API_KEY", "fixture")
        .output()?;
    ensure!(
        result.status.success(),
        "{} {}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    Ok(())
}

#[test]
fn model_and_effort_are_atomic_and_reset_together() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let store = Store::at(temp.path())?;
    let t = Target::blank(1);
    assert!(
        store
            .configure_model(t, "Codex", Some("test"), Some("--bad"))
            .is_err()
    );
    assert!(store.snapshot()?.threads.is_empty());
    let id = store.configure_model(t, "Codex", Some("test"), Some("high"))?;
    let existing = Target {
        thread: Some(id),
        ..t
    };
    assert!(
        store
            .configure_model(existing, "Claude", Some("test"), Some("invalid"))
            .is_err()
    );
    assert_eq!(store.thread_by_id(id)?.effort.as_deref(), Some("high"));
    assert_eq!(
        store.configure_model(existing, "Claude", Some("opus"), None)?,
        id
    );
    assert_eq!(store.thread_by_id(id)?.provider, "Claude");
    assert!(store.thread_by_id(id)?.effort.is_none());
    store.configure_model(existing, "Claude", Some("sonnet"), Some("high"))?;
    store.set_model(id, Some("another"))?;
    assert!(store.thread_by_id(id)?.effort.is_none());
    Ok(())
}

#[test]
fn fast_tier_is_kept_per_thread_and_only_where_the_provider_has_one() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let store = Store::at(temp.path())?;
    let blank = Target::blank(1);
    assert!(store.set_speed(blank, "Claude", true).is_err());
    assert!(store.snapshot()?.threads.is_empty());
    let id = store.set_speed(blank, "Codex", true)?;
    let existing = Target {
        thread: Some(id),
        ..blank
    };
    assert!(store.thread_by_id(id)?.fast);
    store.configure_model(existing, "Codex", Some("test"), Some("high"))?;
    assert!(store.thread_by_id(id)?.fast);
    assert!(
        store
            .snapshot()?
            .threads
            .iter()
            .any(|t| t.id == id && t.fast)
    );
    assert_eq!(store.set_speed(existing, "Codex", false)?, id);
    assert!(!store.thread_by_id(id)?.fast);
    let codex = store
        .configured()?
        .into_iter()
        .find(|p| p.name == "Codex")
        .context("codex profile")?;
    assert!(codex.accepts_speed());
    let mut pinned = codex;
    pinned.args.insert(0, "service_tier=flex".into());
    assert!(!pinned.accepts_speed());
    Ok(())
}

#[test]
fn a_refused_tool_call_fails_the_turn_instead_of_looking_finished() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let store = Store::at(temp.path())?;
    let script = "cat >/dev/null; echo 'I will look.'; \
        echo 'permission required: Execute `ls` was not run, as a headless run cannot ask for approval' >&2";
    store.add_profile(Profile {
        name: "Quiet".into(),
        command: "sh".into(),
        args: vec!["-c".into(), script.into()],
        home: None,
        usage_file: None,
        usage_account: None,
    })?;
    let id = store.thread(1, "Quiet", None)?;
    let error = store
        .run(id, "look", &AtomicBool::new(false), |_| {})
        .err()
        .context("the turn should fail")?;
    assert!(error.to_string().contains("stopped early"), "{error}");
    assert!(error.to_string().contains("Execute `ls`"), "{error}");
    Ok(())
}

#[test]
fn add_account_uses_private_separate_homes_and_preserves_existing_profiles() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    let before = store.configured()?;
    let personal = store.create_account("codex", "Personal")?;
    let work = store.create_account("codex", "Work")?;
    let claude = store.create_account("claude", "Research")?;
    assert_eq!(claude.args, ["-p"]);
    assert_eq!(personal.command, "codex");
    assert_ne!(work.home, personal.home);
    let home = work.home.as_ref().context("missing private home")?;
    assert_eq!(fs::metadata(home)?.permissions().mode() & 0o777, 0o700);
    fs::write(home.join("marker"), "keep")?;
    let saved = store.configured()?;
    assert!(saved.starts_with(&before));
    assert!(saved.ends_with(&[personal, work.clone(), claude]));
    let folders = || fs::read_dir(dir.path()).map(Iterator::count);
    let count = folders()?;
    assert!(store.create_account("codex", "work").is_err());
    assert!(store.create_account("custom", "Other").is_err());
    assert_eq!(folders()?, count);
    assert_eq!(store.configured()?, saved);
    assert_eq!(fs::read_to_string(home.join("marker"))?, "keep");
    Ok(())
}
