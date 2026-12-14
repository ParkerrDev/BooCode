use anyhow::{Context, Result};
use omarchycode::{
    Store,
    recovery::{Page, Side},
};
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::Path,
    process::Command,
    sync::atomic::AtomicBool,
};

fn workspace(dir: &Path, script: &str) -> Result<(Store, i64, i64)> {
    let store = Store::at(dir.join("state"))?;
    let config = serde_json::json!([{"name":"Write","command":"sh","args":["-c",format!("cat >/dev/null; {script}")]}]);
    fs::write(
        store.directory().join("providers.json"),
        serde_json::to_vec(&config)?,
    )?;
    let project = store.project("Changes", &[dir.join("work").display().to_string()])?;
    let thread = store.thread(project, "Write", None)?;
    Ok((store, project, thread))
}

fn git(root: &Path, args: &[&str]) -> Result<Vec<u8>> {
    let out = Command::new("git").current_dir(root).args(args).output()?;
    anyhow::ensure!(out.status.success(), "git {args:?} failed");
    Ok(out.stdout)
}

fn id(page: &Page, path: &str) -> Result<i64> {
    page.entries
        .iter()
        .find(|e| e.path == path)
        .map(|e| e.id)
        .with_context(|| format!("Missing {path} in {page:?}"))
}

#[test]
fn restore_keeps_dirty_content_the_index_and_unrelated_files() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path().join("work");
    fs::create_dir(&root)?;
    git(&root, &["init", "-q", "-b", "master"])?;
    let tracked = root.join("tracked");
    fs::write(&tracked, "staged")?;
    git(&root, &["add", "--", "tracked"])?;
    fs::write(&tracked, "dirty")?;
    fs::write(root.join("old"), [0, 255])?;
    fs::set_permissions(root.join("old"), fs::Permissions::from_mode(0o750))?;
    fs::write(root.join(".gitignore"), "ignored\n")?;
    let (s, project, thread) = workspace(
        dir.path(),
        "printf new >tracked; printf created >new; rm old; echo secret >.env; echo skip >ignored; echo done",
    )?;
    assert_eq!(s.recovery(thread, None)?.roots, Vec::<String>::new());
    s.enable_recovery(project, true)?;
    s.run(thread, "edit", &AtomicBool::new(false), |_| {})?;
    let store = Store::at(s.directory())?;
    let page = store.recovery(thread, None)?;
    let file = id(&page, "tracked")?;
    assert_eq!(page.entries.len(), 3);
    let preview = store.recovery_preview(file)?;
    assert_eq!(preview.current, Some(Side::After));
    assert_eq!(
        preview.before.context("dirty file")?.text.as_deref(),
        Some("dirty")
    );
    store.edit(preview.entry.prompt, "different")?;
    store.undo(preview.entry.prompt)?;
    assert_eq!(fs::read(&tracked)?, b"new");
    fs::write(root.join("another"), "mine")?;
    store.restore_file(file, Side::Before)?;
    assert_eq!(fs::read(&tracked)?, b"dirty");
    assert!(store.restore_file(file, Side::Before).is_err());
    store.restore_file(file, Side::After)?;
    assert_eq!(fs::read(&tracked)?, b"new");
    assert_eq!(git(&root, &["show", ":tracked"])?, b"staged");
    let new = id(&page, "new")?;
    store.restore_file(new, Side::Before)?;
    assert!(!root.join("new").try_exists()?);
    store.restore_file(new, Side::After)?;
    assert_eq!(fs::read(root.join("new"))?, b"created");
    let old = id(&page, "old")?;
    store.restore_file(old, Side::Before)?;
    assert_eq!(fs::read(root.join("old"))?, [0, 255]);
    assert_eq!(
        fs::metadata(root.join("old"))?.permissions().mode() & 0o777,
        0o750
    );
    store.restore_file(old, Side::After)?;
    assert!(!root.join("old").try_exists()?);
    store.clear_recovery(project)?;
    assert!(store.recovery_preview(file).is_err());
    assert_eq!(fs::read(root.join("another"))?, b"mine");
    Ok(())
}

#[test]
fn failed_turn_keeps_recovery_but_replaced_files_and_roots_are_blocked() -> Result<()> {
    let dir = tempfile::tempdir()?;
    // macOS temp paths resolve from /var to /private/var.
    let base = dir.path().canonicalize()?;
    let root = base.join("work");
    let folder = root.join("src");
    fs::create_dir_all(&folder)?;
    let file = folder.join("x");
    fs::write(&file, "before")?;
    let (store, project, thread) = workspace(&base, "printf after >src/x; exit 1")?;
    store.enable_recovery(project, true)?;
    assert!(
        store
            .run(thread, "change", &AtomicBool::new(false), |_| {})
            .is_err()
    );
    let entry = id(&store.recovery(thread, None)?, "src/x")?;
    store.enable_recovery(project, false)?;
    fs::write(&file, "other")?;
    assert!(store.restore_file(entry, Side::Before).is_err());
    assert_eq!(fs::read(&file)?, b"other");
    fs::write(&file, "after")?;
    let outside = base.join("outside");
    fs::rename(&folder, &outside)?;
    symlink(&outside, &folder)?;
    assert!(store.restore_file(entry, Side::Before).is_err());
    assert_eq!(fs::read(outside.join("x"))?, b"after");
    fs::remove_file(&folder)?;
    fs::create_dir(&folder)?;
    fs::hard_link(outside.join("x"), &file)?;
    assert!(store.restore_file(entry, Side::Before).is_err());
    fs::rename(&root, base.join("prior"))?;
    fs::create_dir_all(&folder)?;
    fs::write(&file, "after")?;
    store.reconnect(project, &root.display().to_string())?;
    assert!(store.restore_file(entry, Side::Before).is_err());
    assert_eq!(fs::read(file)?, b"after");
    Ok(())
}

#[test]
fn pagination_preserves_thread_and_folder_scope() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let first = dir.path().join("work");
    let second = dir.path().join("second");
    fs::create_dir(&first)?;
    fs::create_dir(&second)?;
    let (store, project, thread) = workspace(
        dir.path(),
        "i=1; while [ $i -le 51 ]; do echo test >f$i; i=$((i+1)); done; echo done",
    )?;
    let path = second.canonicalize()?.display().to_string();
    store.add_root(project, &path)?;
    store.set_folder(thread, Some(&path))?;
    store.enable_recovery(project, true)?;
    store.run(thread, "second", &AtomicBool::new(false), |_| {})?;
    let other = store.thread_in_folder(
        project,
        "Write",
        None,
        Some(&first.canonicalize()?.display().to_string()),
    )?;
    store.run(other, "first", &AtomicBool::new(false), |_| {})?;
    let page = store.recovery(thread, None)?;
    assert_eq!(page.roots.len(), 2);
    assert_eq!(page.entries.len(), 50);
    assert!(
        page.entries
            .iter()
            .all(|e| e.thread == thread && e.root == path)
    );
    let previous = store.recovery(thread, page.next)?;
    assert_eq!(previous.entries.len(), 1);
    assert!(previous.next.is_none());
    assert!(previous.entries.iter().all(|e| e.thread == thread
        && e.root == path
        && !page.entries.iter().any(|p| p.id == e.id)));
    let all = store.project_recovery(project, None)?;
    assert!(
        all.entries
            .iter()
            .all(|e| e.thread == other && e.root != path)
    );
    let earlier = store.project_recovery(project, all.next)?;
    assert_eq!(
        earlier
            .entries
            .iter()
            .filter(|e| e.thread == thread)
            .count(),
        49
    );
    let last = store.project_recovery(project, earlier.next)?;
    assert_eq!(last.entries.len(), 2);
    assert!(last.next.is_none());
    Ok(())
}

#[test]
fn preview_reveals_late_unicode_changes_without_emitting_terminal_controls() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let folder = dir.path().join("work");
    fs::create_dir(&folder)?;
    let prefix = "東京".repeat(600);
    let old = format!("same\n{prefix}東\x1b[31m\u{202e}");
    fs::write(folder.join("long"), old)?;
    let replacement = format!("same\n{prefix}京\x1b[31m\u{202e}");
    fs::write(folder.join("replacement"), replacement)?;
    let (store, project, thread) = workspace(dir.path(), "cp replacement long; echo saved")?;
    store.enable_recovery(project, true)?;
    store.run(thread, "update", &AtomicBool::new(false), |_| {})?;
    let review = store.review_file(id(&store.recovery(thread, None)?, "long")?)?;
    let rows = review
        .rows
        .iter()
        .map(|(_, s)| s.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    assert!(rows.contains("line 2") && !rows.contains("same"));
    assert!(rows.contains("東�[31m�") && rows.contains("京�[31m�"));
    assert!(rows.contains("no final newline"));
    assert!(!rows.contains(['\x1b', '\u{202e}']));
    assert!(rows.chars().count() < 600);
    Ok(())
}
