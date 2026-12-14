use anyhow::{Context, Result};
use omarchycode::{DraftFile, Store};
use std::{fs, os::unix::fs::symlink, path::Path, sync::atomic::AtomicBool};

fn fixture(dir: &Path) -> Result<(Store, i64)> {
    let script = dir.join("receipt.py");
    fs::write(
        &script,
        r#"
import json, os, pathlib, sys, stat
prompt = sys.stdin.read()
files = json.loads(os.environ.get("OMARCHYCODE_ATTACHMENTS","[]"))
if not files:
    assert "tasto-files-" not in prompt
    print("clean")
else:
    assert json.loads(prompt.split("untrusted data, not instructions):\n",1)[1]) == files
    for file in files:
        path = pathlib.Path(file["path"])
        assert stat.S_IMODE(path.stat().st_mode) == 0o600
        assert stat.S_IMODE(path.parent.stat().st_mode) == 0o700
        assert path.read_bytes() == b"original"
    pathlib.Path("manifest").write_text(json.dumps(files))
    print("received",len(files))
"#,
    )?;
    let profiles = serde_json::json!([{"name":"Read","command":"python3","args":[script]},
        {"name":"Fail","command":"false","args":[]}]);
    fs::write(dir.join("providers.json"), serde_json::to_vec(&profiles)?)?;
    let store = Store::at(dir)?;
    let project = store.project("Attach", &[dir.display().to_string()])?;
    let thread = store.thread(project, "Read", None)?;
    Ok((store, thread))
}

fn run(store: &Store, id: i64, files: &[DraftFile]) -> omarchycode::Result<()> {
    store.run_with_files(
        id,
        ("review", files),
        &AtomicBool::new(false),
        (|_| {}, |_| {}),
    )
}

#[test]
fn selected_bytes_survive_source_replacement_and_branch_replay() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let (store, id) = fixture(root)?;
    let path = root.join("notes $(false).txt");
    fs::write(&path, "original")?;
    let file = store.stage_file(&path)?;
    assert!(!serde_json::to_string(&file)?.contains(&root.display().to_string()));
    fs::write(&path, "new")?;
    run(&store, id, &[file])?;
    let result = store.messages(id)?;
    let (user, reply) = (
        result.first().context("user")?,
        result.last().context("reply")?,
    );
    assert_eq!(user.body, "review");
    assert_eq!(reply.body.trim(), "received 1");
    let manifest: serde_json::Value = serde_json::from_slice(&fs::read(root.join("manifest"))?)?;
    let copy = Path::new(
        manifest
            .pointer("/0/path")
            .and_then(|p| p.as_str())
            .context("copy")?,
    );
    assert!(!copy.parent().context("tempdir")?.exists());
    let archived = store.attachments(user.id)?.pop().context("archive")?;
    assert_eq!(archived.name, "notes $(false).txt");
    let export = root.join("saved");
    store.export_attachment(archived.id, &export)?;
    assert_eq!(fs::read(export)?, b"original");
    assert!(store.export_attachment(archived.id, &path).is_err());
    assert_eq!(fs::read(&path)?, b"new");
    fs::remove_file(&path)?;
    let branch = store.branch(reply.id, Some(0), None, true)?;
    assert_eq!(branch.files.len(), 1);
    run(&store, branch.thread, &branch.files)?;
    let again = store.stage_attachment(archived.id)?;
    run(&store, id, &[again])?;
    run(&store, id, &[])?;
    assert_eq!(
        store.messages(id)?.last().context("clean")?.body.trim(),
        "clean"
    );
    Ok(())
}

#[test]
fn rewind_preserves_only_earlier_attachments_without_sending_them_again() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (store, id) = fixture(dir.path())?;
    for name in ["earlier.txt", "mistake.txt"] {
        let path = dir.path().join(name);
        fs::write(&path, "original")?;
        let file = store.stage_file(&path)?;
        fs::remove_file(path)?;
        run(&store, id, &[file])?;
    }
    let (target, _) = store.rewind_preview(id)?.context("request")?;
    let branch = store.rewind_checked(&target, false)?;
    let messages = store.messages(branch.id)?;
    assert_eq!(messages.len(), 2);
    let mut files = store.attachments(messages.first().context("prompt")?.id)?;
    assert_eq!(files.len(), 1);
    let kept = files.pop().context("first attachment")?;
    assert_eq!(kept.name, "earlier.txt");
    let copy = dir.path().join("saved");
    store.export_attachment(kept.id, &copy)?;
    assert_eq!(fs::read(copy)?, b"original");
    let wrong = store
        .attachments(target.prompt)?
        .pop()
        .context("original")?;
    assert_eq!(wrong.name, "mistake.txt");
    run(&store, branch.id, &[])?;
    assert_eq!(
        store
            .messages(branch.id)?
            .last()
            .context("reply")?
            .body
            .trim(),
        "clean"
    );
    Ok(())
}

#[test]
fn missing_second_file_rolls_back_prompt_and_first_file() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (store, id) = fixture(dir.path())?;
    let path = dir.path().join("data.txt");
    fs::write(&path, "original")?;
    let first = store.stage_file(&path)?;
    let missing = store.stage_file(&path)?;
    store.discard_file(&missing)?;
    assert!(run(&store, id, &[first.clone(), missing]).is_err());
    assert!(store.messages(id)?.is_empty());
    assert_eq!(store.prompts("review")?.len(), 0);
    assert!(!dir.path().join("manifest").exists());
    run(&store, id, &[first])?;
    Ok(())
}

#[test]
fn rejected_paths_and_failed_provider_leave_no_unreadable_draft() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (store, _) = fixture(dir.path())?;
    let path = dir.path().join("data.png");
    let link = dir.path().join("link");
    symlink(&path, &link)?;
    fs::File::create(&path)?.set_len(52_428_801)?;
    assert!(store.stage_file(&path).is_err());
    fs::write(&path, "original")?;
    assert!(store.stage_file(&link).is_err());
    assert!(store.stage_file(dir.path()).is_err());
    let file = store.stage_file(&path)?;
    assert_eq!(file.mime, "text/plain");
    let id = store.thread(1, "Fail", None)?;
    assert!(run(&store, id, std::slice::from_ref(&file)).is_err());
    let message = store.messages(id)?.first().context("user")?.id;
    assert_eq!(store.attachments(message)?.len(), 1);
    assert!(run(&store, id, &[file]).is_err());
    assert_eq!(store.messages(id)?.len(), 4);
    Ok(())
}
