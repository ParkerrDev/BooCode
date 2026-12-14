use anyhow::{Context, Result};
use omarchycode::{MAX_PROMPT_BYTES, Store};

#[test]
fn unsent_text_is_project_local_and_durable() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    let other = store.project(
        "Another project",
        &[dir.path().to_string_lossy().into_owned()],
    )?;
    for invalid in ["", " ", "nul\0", &"x".repeat(MAX_PROMPT_BYTES + 1)] {
        assert!(store.save_draft(1, invalid).is_err());
    }
    assert!(store.save_draft(1123, "missing").is_err());
    store.save_draft(1, "  untouched\n")?;
    store.save_draft(1, "  untouched\n")?;
    assert_eq!(store.prompts("")?, Vec::<String>::new());
    assert_eq!(
        store.project_drafts(other, 0)?,
        Vec::<omarchycode::drafts::Draft>::new()
    );
    let rows = Store::at(dir.path())?.project_drafts(1, 0)?;
    assert_eq!(rows.len(), 1);
    let draft = rows.first().context("saved draft")?;
    assert_eq!(draft.body, "  untouched\n");
    assert!(store.remove_draft(other, &draft.id).is_err());
    assert_eq!(store.project_drafts(1, 0)?, rows);
    store.remove_draft(1, &draft.id)?;
    assert_eq!(
        store.project_drafts(1, 0)?,
        Vec::<omarchycode::drafts::Draft>::new()
    );
    Ok(())
}

#[test]
fn late_peer_cannot_revive_a_removed_draft() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let a = Store::at(dir.path().join("a"))?;
    let b = Store::at(dir.path().join("b"))?;
    let common = a.draft_projects()?;
    a.save_draft(1, "offline")?;
    let original = a.draft_changes(&common, 0)?;
    let cursor = b.import_drafts(&common, 0, &original)?;
    let row = a.project_drafts(1, 0)?.pop().context("missing save")?;
    a.remove_draft(1, &row.id)?;
    b.import_drafts(&common, cursor, &a.draft_changes(&common, cursor)?)?;
    b.import_drafts(&common, 0, &original)?;
    assert_eq!(
        b.project_drafts(1, 0)?,
        Vec::<omarchycode::drafts::Draft>::new()
    );
    assert!(b.import_drafts(&common, cursor, &original).is_err());
    assert!(b.import_drafts(&[], 0, &original).is_err());
    assert!(!serde_json::to_string(&b.draft_changes(&common, 0)?)?.contains("offline"));
    Ok(())
}

#[test]
fn a_rejected_page_is_atomic_and_large_drafts_resume_at_the_last_accepted_row() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let a = Store::at(dir.path().join("a"))?;
    let b = Store::at(dir.path().join("b"))?;
    let common = a.draft_projects()?;
    for letter in ['a', 'b', 'c', 'd'] {
        a.save_draft(1, &letter.to_string().repeat(MAX_PROMPT_BYTES))?;
    }
    let first = a.draft_changes(&common, 0)?;
    assert_eq!(first.len(), 3);
    let mut malformed = first.clone();
    malformed.last_mut().context("third row")?.seq = 1;
    assert!(b.import_drafts(&common, 0, &malformed).is_err());
    assert_eq!(
        b.project_drafts(1, 0)?,
        Vec::<omarchycode::drafts::Draft>::new()
    );
    let cursor = b.import_drafts(&common, 0, &first)?;
    let next = a.draft_changes(&common, cursor)?;
    assert_eq!(next.len(), 1);
    b.import_drafts(&common, cursor, &next)?;
    assert_eq!(b.project_drafts(1, 0)?, a.project_drafts(1, 0)?);
    Ok(())
}

use omarchycode::drafts::{Draft, DraftOp};

fn first(store: &Store) -> Result<Draft> {
    store
        .project_drafts(1, 0)?
        .into_iter()
        .next()
        .context("empty project")
}

fn edit(store: &Store, id: &str, body: &str) -> Result<()> {
    store.manage_drafts(
        1,
        DraftOp::Edit {
            id: id.into(),
            body: body.into(),
        },
    )?;
    Ok(())
}

fn sync(a: &Store, b: &Store) -> Result<()> {
    let projects = a.draft_projects()?;
    let page = a.draft_changes(&projects, 0)?;
    b.import_drafts(&projects, 0, &page)?;
    Ok(())
}

#[test]
fn parallel_offline_edits_survive_replay_resolution_and_undo() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let a = Store::at(dir.path().join("a"))?;
    let b = Store::at(dir.path().join("b"))?;
    a.save_draft(1, "original")?;
    sync(&a, &b)?;
    let original = first(&a)?.id;
    edit(&a, &original, "Linux")?;
    edit(&b, &original, "Mac")?;
    sync(&a, &b)?;
    sync(&b, &a)?;
    for store in [&a, &b] {
        let rows = store.project_drafts(1, 0)?;
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|r| r.parallel));
        assert!(edit(store, &original, "stale").is_err());
        assert_eq!(store.prompts("")?, Vec::<String>::new());
    }
    let before = a.project_drafts(1, 0)?;
    sync(&b, &a)?;
    assert_eq!(a.project_drafts(1, 0)?, before);
    let id = first(&a)?.id;
    a.manage_drafts(1, DraftOp::Remove { id: id.clone() })?;
    sync(&a, &b)?;
    assert!(!first(&b)?.parallel);
    assert_eq!(b.project_drafts(1, 0)?.len(), 1);
    a.manage_drafts(1, DraftOp::Undo { id })?;
    sync(&a, &b)?;
    assert_eq!(b.project_drafts(1, 0)?.len(), 2);
    assert!(first(&b)?.parallel);
    Ok(())
}

#[test]
fn removal_is_local_recoverable_once_and_never_syncs_the_undo_text() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let a = Store::at(dir.path())?;
    a.save_draft(1, "  recover me\n")?;
    let id = first(&a)?.id;
    let removed = a.manage_drafts(1, DraftOp::Remove { id: id.clone() })?;
    assert_eq!(removed.rows, Vec::<Draft>::new());
    assert!(!serde_json::to_string(&removed)?.contains("recover me"));
    let changes = a.draft_changes(&a.draft_projects()?, 0)?;
    assert!(!serde_json::to_string(&changes)?.contains("recover me"));
    let a = Store::at(dir.path())?;
    let page = a.manage_drafts(1, DraftOp::List { before: 0 })?;
    let restore = page.undo.context("no recovery after restart")?;
    assert!(!restore.edit);
    assert_eq!(restore.id, id);
    assert!(
        a.manage_drafts(2, DraftOp::Undo { id: id.clone() })
            .is_err()
    );
    let restored = a.manage_drafts(1, DraftOp::Undo { id: id.clone() })?;
    assert!(restored.undo.is_none());
    assert_ne!(first(&a)?.id, id);
    assert!(a.manage_drafts(1, DraftOp::Undo { id }).is_err());
    a.import_drafts(&a.draft_projects()?, 0, &changes)?;
    assert_eq!(first(&a)?.body, "  recover me\n");
    Ok(())
}

#[test]
fn edit_removal_and_stale_undo_never_replace_a_newer_peer_edit() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let a = Store::at(dir.path().join("a"))?;
    let b = Store::at(dir.path().join("b"))?;
    a.save_draft(1, "one")?;
    sync(&a, &b)?;
    let id = first(&a)?.id;
    a.manage_drafts(1, DraftOp::Remove { id: id.clone() })?;
    edit(&b, &id, "two")?;
    sync(&a, &b)?;
    sync(&b, &a)?;
    assert_eq!(first(&a)?.body, "two");
    let newer = first(&a)?.id;
    edit(&a, &newer, "three")?;
    assert!(a.manage_drafts(1, DraftOp::Undo { id }).is_err());
    sync(&a, &b)?;
    edit(&b, &first(&b)?.id, "four")?;
    sync(&b, &a)?;
    assert!(a.manage_drafts(1, DraftOp::Undo { id: newer }).is_err());
    assert_eq!(first(&a)?.body, "four");
    assert!(
        a.manage_drafts(1, DraftOp::List { before: 0 })?
            .undo
            .is_none()
    );
    Ok(())
}

#[test]
fn invalid_edit_rolls_back_and_expired_or_forgotten_edits_cannot_be_restored() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let a = Store::at(dir.path())?;
    a.save_draft(1, "start")?;
    let initial = first(&a)?;
    assert!(edit(&a, &initial.id, " ").is_err());
    assert_eq!(first(&a)?, initial);
    edit(&a, &initial.id, "after")?;
    a.manage_drafts(
        1,
        DraftOp::Forget {
            id: initial.id.clone(),
        },
    )?;
    assert!(
        a.manage_drafts(1, DraftOp::Undo { id: initial.id })
            .is_err()
    );
    let id = first(&a)?.id;
    edit(&a, &id, "final")?;
    let db = rusqlite::Connection::open(dir.path().join("state.db"))?;
    db.execute("UPDATE draft_undo SET expires=unixepoch()", [])?;
    let a = Store::at(dir.path())?;
    assert_eq!(
        db.query_row("SELECT count(*) FROM draft_undo", [], |r| r
            .get::<_, i64>(0))?,
        0
    );
    assert!(a.manage_drafts(1, DraftOp::Undo { id }).is_err());
    assert_eq!(first(&a)?.body, "final");
    Ok(())
}

#[test]
fn old_peer_can_learn_siblings_once_and_reject_forged_reparenting() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let a = Store::at(dir.path().join("a"))?;
    let b = Store::at(dir.path().join("b"))?;
    let common = a.draft_projects()?;
    a.save_draft(1, "original")?;
    edit(&a, &first(&a)?.id, "edited")?;
    let mut changes = a.draft_changes(&common, 0)?;
    for row in &mut changes {
        row.family = None;
    }
    b.import_drafts(&common, 0, &changes)?;
    let legacy = first(&b)?;
    sync(&a, &b)?;
    let updated = first(&b)?;
    assert!(updated.seq > legacy.seq);
    sync(&a, &b)?;
    assert_eq!(first(&b)?, updated);
    changes.last_mut().context("edit")?.family = Some("A".repeat(32));
    assert!(b.import_drafts(&common, 0, &changes).is_err());
    assert_eq!(first(&b)?, updated);
    Ok(())
}
