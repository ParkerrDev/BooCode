use super::*;
use crate::upload::{self, Header, Part};
use omarchycode::DeliveryTarget;

fn packet(target: &DeliveryTarget, parts: &[(&str, &[u8])]) -> Result<Vec<u8>> {
    let mut files = Vec::new();
    for (name, bytes) in parts.iter().take(17) {
        files.push(Part {
            name: (*name).to_string(),
            bytes: u64::try_from(bytes.len())?,
            digest: blake3::hash(bytes).to_hex().to_string(),
        });
    }
    let head = serde_json::to_vec(&Header {
        id: 1,
        body: "Attached".into(),
        delivery: target,
        files,
    })?;
    let mut data = u32::try_from(head.len())?.to_be_bytes().to_vec();
    data.extend(head);
    for (_, bytes) in parts.iter().take(17) {
        data.extend_from_slice(bytes);
    }
    Ok(data)
}

async fn send(app: &Router, key: &str, bytes: Vec<u8>) -> Result<Response> {
    let request = Request::builder()
        .method("POST")
        .uri(upload::PATH)
        .header(header::AUTHORIZATION, format!("Bearer {key}"))
        .header(header::CONTENT_TYPE, upload::TYPE)
        .body(Body::from(bytes))?;
    Ok(app.clone().oneshot(request).await?)
}

fn check_storage(dir: &Path, files: i64) -> Result<()> {
    let db = rusqlite::Connection::open(dir.join("state.db"))?;
    let totals: (i64, i64) = db.query_row(
        "SELECT (SELECT count(*) FROM attachments),(SELECT count(*) FROM draft_files)",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    assert_eq!(totals, (files, 0));
    Ok(())
}

#[tokio::test]
async fn phone_file_turn_commits_once_and_rejects_viewers_and_stale_delivery() -> Result<()> {
    let (dir, app) = fixture(true)?;
    let store = Store::at(dir.path())?;
    let id = store.thread(1, "Echo", None)?;
    let issuer = Access::from_file(&dir.path().join("key"))?.issuer();
    let view = claim(&app, &store, &issuer, Scope::View).await?;
    let control = claim(&app, &store, &issuer, Scope::Control).await?;
    let target = store.delivery_target(id, "Echo")?;
    let input = packet(&target, &[("notes.txt", b"remember"), ("empty", b"")])?;
    assert_eq!(
        send(&app, &view, input.clone()).await?.status(),
        StatusCode::UNAUTHORIZED
    );
    assert!(store.messages(id)?.is_empty());
    let response = send(&app, &control, input.clone()).await?;
    assert_eq!(response.status(), StatusCode::ACCEPTED);
    let next = json(response).await?;
    wait_until_idle(&app, id).await?;
    let page = json(call(&app, "history/1/0", None).await?).await?;
    assert_eq!(page.get("delivery"), Some(&next));
    assert_eq!(
        page.pointer("/messages/0/files/0/name")
            .and_then(Value::as_str),
        Some("notes.txt")
    );
    assert_eq!(
        page.pointer("/messages/0/files/1/bytes")
            .and_then(Value::as_i64),
        Some(0)
    );
    let messages = store.messages(id)?;
    let first = messages.first().context("prompt")?;
    let file = store
        .attachments(first.id)?
        .into_iter()
        .find(|f| f.name == "notes.txt")
        .context("file")?;
    let dest = dir.path().join("saved");
    store.export_attachment(file.id, &dest)?;
    assert_eq!(fs::read(dest)?, b"remember");
    assert_eq!(
        send(&app, &control, input).await?.status(),
        StatusCode::CONFLICT
    );
    assert_eq!(store.messages(id)?.len(), 2);
    check_storage(dir.path(), 2)
}

#[tokio::test]
async fn corrupt_or_incomplete_upload_leaves_no_files_and_no_message() -> Result<()> {
    let (dir, app) = fixture(true)?;
    let store = Store::at(dir.path())?;
    let id = store.thread(1, "Echo", None)?;
    let target = store.delivery_target(id, "Echo")?;
    let mut truncated = packet(&target, &[("a", b"ok"), ("b", b"abc")])?;
    truncated.pop();
    let mut corrupt = truncated.clone();
    corrupt.push(b'd');
    let mut extra = packet(&target, &[("a", b"ok"), ("b", b"abc")])?;
    extra.extend_from_slice(b"e");
    let many = [("file", b"".as_slice()); 17];
    for data in [
        vec![],
        vec![255; 4],
        truncated,
        corrupt,
        extra,
        packet(&target, &[])?,
        packet(&target, &[("a", b"ok"), ("../path", b"x")])?,
        packet(&target, &many)?,
    ] {
        assert_eq!(
            send(&app, &"a".repeat(64), data).await?.status(),
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }
    let files = vec![
        ("first".into(), b"good".to_vec()),
        ("../bad".into(), vec![]),
    ];
    assert!(
        store
            .run_uploaded(
                (id, &target),
                ("invalid", files),
                &std::sync::atomic::AtomicBool::new(false),
                (|_| {}, |_| {})
            )
            .is_err()
    );
    assert!(store.messages(id)?.is_empty());
    check_storage(dir.path(), 0)?;
    check_upload_limits(dir.path(), &app, &target).await
}

async fn check_upload_limits(dir: &Path, app: &Router, target: &DeliveryTarget) -> Result<()> {
    let key = "a".repeat(64);
    let mut photo = vec![255; usize::try_from(upload::MAX_IMAGES)?.saturating_add(1)];
    if let Some(byte) = photo.get_mut(1) {
        *byte = 216;
    }
    let image = packet(target, &[("big.jpg", &photo)])?;
    assert_eq!(
        send(app, &key, image).await?.status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let bytes = vec![0; usize::try_from(upload::MAX_BYTES)?];
    let over = packet(target, &[("full.bin", &bytes), ("one", b"x")])?;
    assert_eq!(
        send(app, &key, over).await?.status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    check_storage(dir, 0)?;
    let full = packet(target, &[("full.bin", &bytes)])?;
    assert_eq!(send(app, &key, full).await?.status(), StatusCode::ACCEPTED);
    wait_until_idle(app, 1).await?;
    let db = rusqlite::Connection::open(dir.join("state.db"))?;
    let count: i64 = db.query_row("SELECT length(content) FROM attachments", [], |r| r.get(0))?;
    assert_eq!(u64::try_from(count)?, upload::MAX_BYTES);
    check_storage(dir, 1)
}
