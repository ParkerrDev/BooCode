use super::*;

fn shop(dir: &Path) -> Result<(PathBuf, String)> {
    let repo = dir.join("repo");
    for (path, text) in [
        (
            "skills/one/SKILL.md",
            "---\nname: One\ndescription: >-\n  Does one\n  thing\n---\nGo",
        ),
        ("skills/one/more/notes.md", "notes"),
        ("skills/two/SKILL.md", "No head"),
        ("deep/actions.json", r#"[{"say":"Say hi","run":"echo hi"}]"#),
        ("one/extension.json", r#"{"name":"Uno","about":"First"}"#),
    ] {
        let at = repo.join(path);
        std::fs::create_dir_all(at.parent().unwrap_or(&repo))?;
        std::fs::write(at, text)?;
    }
    std::os::unix::fs::symlink("/etc/passwd", repo.join("skills/one/out"))?;
    let run = |args: &[&str]| crate::git::git(&repo, args);
    run(&["init", "-q"])?;
    run(&["config", "uploadpack.allowFilter", "true"])?;
    run(&["add", "-A"])?;
    run(&[
        "-c",
        "user.name=a",
        "-c",
        "user.email=a@b",
        "commit",
        "-qm",
        "x",
    ])?;
    let address = format!("file://{}", repo.display());
    Ok((dir.join("cache"), address))
}

#[test]
fn a_repository_is_listed_and_one_folder_taken_without_links() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let (cache, address) = shop(dir.path())?;
    let skills = fetch::from(&cache, Shop::Skills, &address, "me/kit")?;
    let shown: Vec<_> = skills
        .iter()
        .map(|o| (&*o.id, &*o.name, &*o.about))
        .collect();
    assert_eq!(
        shown,
        [("one", "One", "Does one thing"), ("two", "two", "")]
    );
    // The rest of the repository did not come along.
    let kept = cache.join("skills/me~kit");
    assert!(!kept.join("skills/one/more/notes.md").exists());
    let (folder, commit) = fetch::take(&kept, Shop::Skills, "skills/one")?;
    assert_eq!(commit.len(), 12);
    let names: Vec<String> = fetch::texts(folder.path())
        .into_iter()
        .map(|t| t.0)
        .collect();
    assert_eq!(names.first().map(String::as_str), Some("SKILL.md"));
    assert!(names.contains(&"more/notes.md".to_owned()));
    assert!(!std::fs::symlink_metadata(folder.path().join("out")).is_ok_and(|m| m.is_symlink()));
    assert!(fetch::take(&kept, Shop::Skills, "../..").is_err());

    let home = dir.path().join("home");
    std::fs::create_dir_all(home.join(".claude/skills"))?;
    add_skill(&home, folder.path(), "one")?;
    assert!(home.join(".claude/skills/one/SKILL.md").is_file());
    assert!(add_skill(&home, folder.path(), "one").is_err());

    let actions = fetch::from(&cache, Shop::Actions, &address, "me/kit")?;
    assert_eq!(actions.first().map(|a| &*a.name), Some("Say hi"));
    fetch::from(&cache, Shop::Extensions, &address, "me/kit")?;
    // The only one in the repository is found without its folder.
    let (folder, _) = fetch::take(&cache.join("extensions/me~kit"), Shop::Extensions, "")?;
    assert_eq!(Manifest::read(folder.path())?.name, "Uno");
    Ok(())
}

#[test]
fn servers_of_the_registry_become_commands() -> anyhow::Result<()> {
    let body = serde_json::json!({"servers": [
        {"server": {"name": "io.a/x", "description": "X", "version": "1", "packages": [
            {"registryType": "npm", "identifier": "@a/x", "version": "1.2.0",
             "transport": {"type": "stdio"},
             "environmentVariables": [{"name": "KEY", "isRequired": true}, {"name": "OPT"}]}]}},
        {"server": {"name": "io.a/y", "remotes": [{"type": "streamable-http", "url": "https://y.z/mcp"}]}},
        {"server": {"name": "io.a/plain", "remotes": [{"type": "streamable-http", "url": "http://y.z"}]}},
        {"server": {"name": "io.a/odd", "packages": [
            {"registryType": "npm", "identifier": "--evil", "transport": {"type": "stdio"}}]}},
    ]});
    let found = registry::read(&body.to_string())?;
    assert_eq!(found.len(), 2);
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    for offer in &found {
        store.add_offer(&store.look_at(offer)?)?;
    }
    let x = store.extension("x")?;
    assert!(!x.active && store.extension("y")?.active);
    assert_eq!(x.manifest.settings.first().map(|s| &*s.key), Some("key"));
    store.set_extension_setting("x", "key", "abc".into())?;
    store.set_extension("x", true)?;
    let cmd = store.extension_server("x", "x")?;
    assert_eq!(cmd.get_args().collect::<Vec<_>>(), ["-y", "@a/x@1.2.0"]);
    let env: Vec<_> = cmd.get_envs().filter_map(|(k, v)| Some((k, v?))).collect();
    assert_eq!(env, [("KEY".as_ref(), "abc".as_ref())]);
    Ok(())
}

#[test]
fn what_comes_with_the_app_is_sound() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    for offer in bundled::offers()? {
        let ready = store.look_at(&offer)?;
        assert!(!ready.does.is_empty(), "{}", offer.id);
        store.add_offer(&ready)?;
        assert_eq!(store.extension(&offer.id)?.problem, None);
    }
    let found = catalog()?;
    assert!(found.servers.len() > 5 && found.actions.len() > 3);
    assert_eq!(
        named_repo("https://github.com/a/b.git").as_deref(),
        Some("a/b")
    );
    assert_eq!(named_repo("a b/c"), None);
    assert_eq!(named_repo("-x/y"), None);
    Ok(())
}
