use anyhow::{Context, Result, ensure};
use omarchycode::{Settings, Store};
use std::{
    fs,
    io::{BufRead, BufReader},
    os::unix::fs::PermissionsExt,
    path::Path,
    process::{Child, Command, Output, Stdio},
};

const REMOTE: &str = env!("CARGO_BIN_EXE_omarchycode-remote");

struct Host {
    process: Child,
    url: String,
}

impl Host {
    fn start(store: &Store, allow: bool) -> Result<Self> {
        let home = store.directory();
        let mut command = Command::new(REMOTE);
        command
            .env("TASTO_HOME", home)
            .arg(home.join("key"))
            .args(["--port", "0"]);
        if allow {
            command.arg("--sync");
        }
        let mut host = Self {
            process: command.stderr(Stdio::piped()).spawn()?,
            url: String::new(),
        };
        let stderr = host
            .process
            .stderr
            .take()
            .context("Missing gateway output")?;
        let mut line = String::new();
        BufReader::new(stderr).read_line(&mut line)?;
        let address = line
            .trim()
            .strip_prefix("Listening on ")
            .context("Failed to start gateway")?;
        host.url = format!("http://{address}");
        Ok(host)
    }

    fn run(&self, store: &Store, command: &str, flags: &[&str]) -> Result<Output> {
        let home = store.directory();
        Ok(Command::new(REMOTE)
            .env("TASTO_HOME", home)
            .arg(command)
            .arg(home.join("key"))
            .arg(&self.url)
            .args(flags)
            .output()?)
    }

    fn sync(&self, local: &Store, flags: &[&str]) -> Result<()> {
        let output = self.run(local, "sync", flags)?;
        ensure!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        Ok(())
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        let _stopped = self.process.kill();
        let _reaped = self.process.wait();
    }
}

fn workspace(dir: &Path) -> Result<Store> {
    let store = Store::at(dir)?;
    let key = dir.join("key");
    fs::write(&key, "a".repeat(64))?;
    fs::set_permissions(key, fs::Permissions::from_mode(0o600))?;
    fs::write(
        dir.join("providers.json"),
        r#"[{"name":"Echo","command":"cat","args":[]}]"#,
    )?;
    Ok(store)
}

fn settings(theme: &str, provider: Option<&str>) -> Settings {
    Settings {
        theme: theme.to_owned(),
        provider: provider.map(str::to_owned),
    }
}

#[test]
fn offline_edits_to_different_fields_merge_after_gateway_restart() -> Result<()> {
    let root = tempfile::tempdir()?;
    let local = workspace(&root.path().join("local"))?;
    let remote = workspace(&root.path().join("remote"))?;
    let host = Host::start(&remote, true)?;
    remote.save_settings(&settings("dark", None))?;
    host.sync(&local, &[])?;
    assert_eq!(local.settings()?, settings("dark", None));
    drop(host);

    local.save_settings(&settings("dark", Some("Echo")))?;
    remote.save_settings(&settings("light", None))?;
    local.import_prompts(&["from local".into(), "both".into()])?;
    remote.import_prompts(&["from remote".into(), "both".into()])?;
    let host = Host::start(&remote, true)?;
    host.sync(&local, &[])?;
    for store in [&local, &remote] {
        assert_eq!(store.settings()?, settings("light", Some("Echo")));
        let mut prompts = store.prompts("")?;
        prompts.sort();
        assert_eq!(prompts, ["both", "from local", "from remote"]);
    }
    host.sync(&local, &[])?;
    assert_eq!(remote.prompts("")?.len(), 3);
    Ok(())
}

#[test]
fn both_computers_learn_the_names_of_each_others_threads() -> Result<()> {
    let root = tempfile::tempdir()?;
    let local = workspace(&root.path().join("local"))?;
    let remote = workspace(&root.path().join("remote"))?;
    for (store, title) in [(&local, "Written here"), (&remote, "Written there")] {
        store.rename_thread(store.thread(1, "Echo", None)?, title)?;
        store.thread(1, "Echo", None)?;
    }
    let host = Host::start(&remote, true)?;
    host.sync(&local, &[])?;
    let found = omarchycode_remote::elsewhere(&local)?;
    let titles: Vec<_> = found.iter().flat_map(|e| &e.threads).collect();
    ensure!(titles.len() == 1 && titles.iter().all(|t| t.title == "Written there"));
    // The gateway's own key is no paired device, so nothing it sent stays.
    ensure!(omarchycode_remote::elsewhere(&remote)?.is_empty());
    assert_eq!(local.snapshot()?.threads.len(), 2);
    Ok(())
}

#[test]
fn conflicting_settings_require_an_explicit_choice_and_preserve_other_changes() -> Result<()> {
    let root = tempfile::tempdir()?;
    let local = workspace(&root.path().join("local"))?;
    let remote = workspace(&root.path().join("remote"))?;
    let host = Host::start(&remote, true)?;
    host.sync(&local, &[])?;
    local.save_settings(&settings("dark", None))?;
    remote.save_settings(&settings("light", Some("Echo")))?;
    local.import_prompts(&["saved offline".to_owned()])?;
    let conflict = host.run(&local, "sync", &[])?;
    assert!(!conflict.status.success());
    assert!(String::from_utf8(conflict.stderr)?.contains("theme"));
    assert_eq!(local.settings()?, settings("dark", None));
    assert_eq!(remote.settings()?, settings("light", Some("Echo")));
    assert_eq!(remote.prompts("")?, Vec::<String>::new());
    host.sync(&local, &["--prefer-local"])?;
    assert_eq!(remote.settings()?, settings("dark", Some("Echo")));
    assert_eq!(local.settings()?, remote.settings()?);
    assert_eq!(remote.prompts("")?, ["saved offline"]);
    local.save_settings(&settings("light", None))?;
    remote.save_settings(&settings("system", Some("Echo")))?;
    host.sync(&local, &["--prefer-remote"])?;
    assert_eq!(local.settings()?, settings("system", None));
    assert_eq!(local.settings()?, remote.settings()?);
    Ok(())
}

#[test]
fn paging_exchanges_more_than_the_search_limit_without_leaking_profiles() -> Result<()> {
    let root = tempfile::tempdir()?;
    let local = workspace(&root.path().join("local"))?;
    let remote = workspace(&root.path().join("remote"))?;
    let config = fs::read(local.directory().join("providers.json"))?;
    fs::write(
        remote.directory().join("providers.json"),
        r#"[{"name":"Unavailable","command":"/private/path","args":["private credential"]}]"#,
    )?;
    remote.save_settings(&settings("light", Some("Unavailable")))?;
    for batch in 0..2 {
        let prompts: Vec<_> = (0..300)
            .map(|id| format!("Batch {batch} item {id}"))
            .collect();
        remote.import_prompts(&prompts)?;
    }
    let long: Vec<_> = (0..36)
        .map(|id| format!("Long entry {id} {}", "x".repeat(120_000)))
        .collect();
    remote.import_prompts(&long)?;
    let escaped = "\u{0001}".repeat(120_000);
    local.import_prompts(std::slice::from_ref(&escaped))?;
    let host = Host::start(&remote, true)?;
    host.sync(&local, &[])?;
    for batch in ["Batch 0 ", "Batch 1 "] {
        // The search is fuzzy, so close ones follow the 300 that start with it.
        let found = local.prompts(batch)?;
        assert!(found.iter().take(300).all(|p| p.starts_with(batch)));
        assert_eq!(found.iter().filter(|p| p.starts_with(batch)).count(), 300);
    }
    assert_eq!(local.prompts("Long entry")?.len(), long.len());
    assert_eq!(remote.prompts("\u{0001}")?, [escaped]);
    assert_eq!(local.settings()?, settings("light", None));
    assert_eq!(remote.settings()?, settings("light", Some("Unavailable")));
    assert_eq!(fs::read(local.directory().join("providers.json"))?, config);
    let mut checkpoint_found = false;
    for file in fs::read_dir(local.directory())?.take(30) {
        let file = file?;
        if file.file_name().to_string_lossy().starts_with("sync-") {
            checkpoint_found |= file.path().extension().is_some_and(|ext| ext == "json");
            assert_eq!(file.metadata()?.permissions().mode() & 0o077, 0);
            let data = String::from_utf8_lossy(&fs::read(file.path())?).to_string();
            for private in [
                "private credential",
                "/private/path",
                &"a".repeat(64),
                "Batch 0",
            ] {
                assert!(!data.contains(private));
            }
        }
    }
    assert!(checkpoint_found);
    Ok(())
}

#[test]
fn legacy_pull_is_one_way_and_does_not_require_a_sync_grant() -> Result<()> {
    let root = tempfile::tempdir()?;
    let local = workspace(&root.path().join("local"))?;
    let remote = workspace(&root.path().join("remote"))?;
    remote.thread(1, "Echo", None)?;
    local.import_prompts(&["local only".into()])?;
    remote.import_prompts(&["new".into(), "prior".into()])?;
    remote.save_settings(&settings("light", Some("Echo")))?;
    let host = Host::start(&remote, false)?;
    assert!(!host.run(&local, "sync", &[])?.status.success());
    assert_eq!(local.settings()?, Settings::default());
    for _ in 0..2 {
        assert!(host.run(&local, "pull", &[])?.status.success());
    }
    assert_eq!(local.settings()?, remote.settings()?);
    assert_eq!(remote.prompts("")?, ["new", "prior"]);
    assert_eq!(local.prompts("")?, ["new", "prior", "local only"]);
    assert!(local.snapshot()?.threads.is_empty());
    Ok(())
}

#[test]
fn failure_receipts_cross_both_ways_and_survive_restart_and_redelivery() -> Result<()> {
    let root = tempfile::tempdir()?;
    let local = workspace(&root.path().join("local"))?;
    let remote = workspace(&root.path().join("remote"))?;
    let keys: Vec<_> = (0..600).map(|n| format!("{n:064x}")).collect();
    for page in keys.chunks(200) {
        local.import_alert_receipts(page)?;
    }
    let external = "b".repeat(64);
    remote.import_alert_receipts(std::slice::from_ref(&external))?;
    let host = Host::start(&remote, true)?;
    host.sync(&local, &[])?;
    drop(host);
    let host = Host::start(&remote, true)?;
    host.sync(&local, &[])?;
    host.sync(&local, &[])?;
    for side in [&local, &remote] {
        let mut records = Vec::new();
        let mut cursor = 0;
        for _ in 0..4 {
            for (id, key) in side.alert_receipts(cursor)? {
                records.push(key);
                cursor = id;
            }
        }
        assert_eq!(records.len(), 601);
        assert!(records.contains(&external) && keys.iter().all(|k| records.contains(k)));
        assert!(
            side.import_alert_receipts(&["not a hash".to_owned()])
                .is_err()
        );
    }
    Ok(())
}

fn key(id: &str) -> omarchycode::interface::ModelKey {
    ("Work".into(), id.into())
}

#[test]
fn peers_share_individual_model_edits_and_reading_preferences_after_restart() -> Result<()> {
    let root = tempfile::tempdir()?;
    let local = workspace(&root.path().join("local"))?;
    let remote = workspace(&root.path().join("remote"))?;
    let host = Host::start(&remote, true)?;
    let mut start = local.interface()?;
    start.value.models.favorites.insert(key("old"));
    start.value.chat.large = true;
    local.save_interface(start.revision, &start.value)?;
    host.sync(&local, &[])?;
    assert_eq!(remote.interface()?.value, start.value);
    drop(host);
    let mut a = local.interface()?;
    let mut b = remote.interface()?;
    a.value.models.favorites.remove(&key("old"));
    a.value.models.favorites.insert(key("first"));
    a.value.models.custom.insert(key("vendor/first"));
    a.value.chat.command_send = true;
    a.value.wide = omarchycode::interface::Width::Full;
    b.value.models.favorites.insert(key("second"));
    b.value.models.hidden.insert(key("old"));
    b.value.compact = true;
    b.value.chat.large = false;
    b.value.recent = true;
    local.save_interface(a.revision, &a.value)?;
    remote.save_interface(b.revision, &b.value)?;
    let host = Host::start(&remote, true)?;
    host.sync(&local, &[])?;
    let snap = local.interface()?;
    let result = &snap.value;
    assert_eq!(remote.interface()?.value, *result);
    assert_eq!(
        result.models.favorites,
        [key("first"), key("second")].into()
    );
    assert_eq!(result.models.custom, [key("vendor/first")].into());
    assert_eq!(result.models.hidden, [key("old")].into());
    assert!(result.chat.command_send && !result.chat.large && result.compact && result.recent);
    assert_eq!(result.wide, omarchycode::interface::Width::Full);
    host.sync(&local, &[])?;
    assert_eq!(snap, local.interface()?);
    assert_eq!(remote.profiles()?.len(), 1);
    Ok(())
}

#[test]
fn conflicting_model_order_stops_before_publishing_theme_or_favorites() -> Result<()> {
    let root = tempfile::tempdir()?;
    let local = workspace(&root.path().join("local"))?;
    let remote = workspace(&root.path().join("remote"))?;
    let host = Host::start(&remote, true)?;
    let mut a = local.interface()?;
    let mut b = remote.interface()?;
    a.value.models.order = vec![key("third"), key("first")];
    b.value.models.order = vec![key("first"), key("third")];
    b.value.models.favorites.insert(key("first"));
    local.save_interface(a.revision, &a.value)?;
    remote.save_interface(b.revision, &b.value)?;
    local.save_settings(&settings("dark", None))?;
    let result = host.run(&local, "sync", &[])?;
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("model order"));
    assert_eq!(remote.settings()?, Settings::default());
    assert_eq!(local.interface()?.value, a.value);
    assert_eq!(remote.interface()?.value, b.value);
    host.sync(&local, &["--prefer-local"])?;
    assert_eq!(remote.settings()?, local.settings()?);
    let merged = local.interface()?.value;
    assert_eq!(merged.models.order, a.value.models.order);
    assert_eq!(merged.models.favorites, b.value.models.favorites);
    assert_eq!(remote.interface()?.value, merged);
    Ok(())
}

#[test]
fn desktop_profile_review_pins_the_peer_until_explicit_exchange() -> Result<()> {
    use omarchycode_remote::{Conflict, Resolve, SyncProfile};
    let root = tempfile::tempdir()?;
    let local = workspace(&root.path().join("local"))?;
    let remote = workspace(&root.path().join("remote"))?;
    fs::write(remote.directory().join("sync-id"), [0u8; 16])?;
    remote.save_settings(&settings("dark", None))?;
    local.save_settings(&settings("light", None))?;
    let host = Host::start(&remote, true)?;
    let file = root.path().join("profile");
    let mut data = serde_json::json!({"scope":"sync","local":host.url, "workspace":"0".repeat(32), "secret":"a".repeat(64)});
    fs::write(&file, serde_json::to_vec(&data)?)?;
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600))?;
    let preview = SyncProfile::inspect(&file)?;
    assert_eq!(preview.routes(), (host.url.as_str(), None));
    assert!(!local.directory().join("sync-id").exists());
    data.as_object_mut().context("profile")?.insert(
        "fallback".into(),
        serde_json::json!("https://second.example"),
    );
    fs::write(&file, serde_json::to_vec(&data)?)?;
    let changed = preview
        .exchange(&local, Resolve::Stop)
        .err()
        .context("accepted changed file")?;
    assert!(changed.to_string().contains("profile changed"));
    assert!(!local.directory().join("sync-id").exists());
    let reviewed = SyncProfile::inspect(&file)?;
    let conflict = reviewed
        .exchange(&local, Resolve::Stop)
        .err()
        .context("silently resolved")?;
    assert_eq!(
        conflict.downcast_ref::<Conflict>().map(|c| c.0),
        Some("theme")
    );
    assert_eq!(local.settings()?.theme, "light");
    let report = reviewed.exchange(&local, Resolve::Remote)?;
    assert!(!report.legacy);
    assert_eq!(local.settings()?.theme, "dark");
    Ok(())
}

#[test]
fn explicit_drafts_sync_by_project_even_with_distinct_ids_and_offline_deletion() -> Result<()> {
    let root = tempfile::tempdir()?;
    let local = workspace(&root.path().join("local"))?;
    let remote = workspace(&root.path().join("remote"))?;
    let host = Host::start(&remote, true)?;
    let n = root.path().to_string_lossy().into_owned();
    let local_id = local.project("Shared", std::slice::from_ref(&n))?;
    let other = remote.project("Different", std::slice::from_ref(&n))?;
    local.save_draft(local_id, "From this computer")?;
    host.sync(&local, &[])?;
    assert_eq!(
        remote.project_drafts(other, 0)?,
        Vec::<omarchycode::drafts::Draft>::new()
    );
    let peer_id = remote.project("Shared", std::slice::from_ref(&n))?;
    remote.save_draft(peer_id, "Remote text")?;
    host.sync(&local, &[])?;
    let rows = local.project_drafts(local_id, 0)?;
    assert_eq!(rows.len(), 2);
    assert_eq!(rows.first().context("incoming draft")?.body, "Remote text");
    let all = remote.project_drafts(peer_id, 0)?;
    assert_eq!(all.len(), 2);
    assert_eq!(
        all.first().context("outgoing draft")?.body,
        "From this computer"
    );
    local.remove_draft(local_id, &rows.first().context("remote")?.id)?;
    remote.remove_draft(peer_id, &all.first().context("local")?.id)?;
    for _ in 0..2 {
        host.sync(&local, &[])?;
    }
    assert_eq!(
        local.project_drafts(local_id, 0)?,
        Vec::<omarchycode::drafts::Draft>::new()
    );
    assert_eq!(
        remote.project_drafts(peer_id, 0)?,
        Vec::<omarchycode::drafts::Draft>::new()
    );
    assert_eq!(remote.prompts("")?, Vec::<String>::new());
    local.project("Shared", std::slice::from_ref(&n))?;
    local.save_draft(local_id, "Ambiguous")?;
    host.sync(&local, &[])?;
    assert_eq!(
        remote.project_drafts(peer_id, 0)?,
        Vec::<omarchycode::drafts::Draft>::new()
    );
    Ok(())
}
