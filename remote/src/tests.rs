use anyhow::{Context, Result};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode, header},
    response::Response,
};
use serde_json::Value;
use std::{fs, os::unix::fs::PermissionsExt, path::Path, time::Duration};
use tempfile::TempDir;
use tower::ServiceExt;

use super::{
    Access, Store, grants,
    link::{PAIR, Scope, UNPAIR},
    router,
};

fn write_fixture(dir: &Path) -> Result<()> {
    let key = dir.join("key");
    fs::write(&key, "a".repeat(64))?;
    fs::set_permissions(&key, fs::Permissions::from_mode(0o600))?;
    fs::write(
        dir.join("providers.json"),
        r#"[{"name":"Echo","command":"cat","args":[]}]"#,
    )?;
    Ok(())
}

fn fixture(control: bool) -> Result<(TempDir, Router)> {
    let dir = tempfile::tempdir()?;
    write_fixture(dir.path())?;
    let mut access = Access::from_file(&dir.path().join("key"))?;
    access.control = control;
    let store = Store::at(dir.path())?;
    Ok((dir, router(store, access, std::sync::Arc::default())))
}

async fn call(app: &Router, action: &str, data: Option<&str>) -> Result<Response> {
    authenticated(app, &"a".repeat(64), &format!("/v1/{action}"), data).await
}

async fn authenticated(
    app: &Router,
    key: &str,
    path: &str,
    data: Option<&str>,
) -> Result<Response> {
    let mut builder = Request::builder()
        .uri(path)
        .header(header::AUTHORIZATION, format!("Bearer {key}"));
    if data.is_some() {
        builder = builder
            .method("POST")
            .header(header::CONTENT_TYPE, "application/json");
    }
    let req = builder.body(Body::from(data.unwrap_or_default().to_owned()))?;
    Ok(app.clone().oneshot(req).await?)
}

async fn claim(app: &Router, store: &Store, issuer: &str, scope: Scope) -> Result<String> {
    let ticket = grants::random()?;
    grants::issue(store, issuer, scope, &ticket)?;
    let body =
        serde_json::json!({"workspace": grants::workspace(store)?, "scope": scope}).to_string();
    let response = authenticated(app, &ticket, PAIR, Some(&body)).await?;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        authenticated(app, &ticket, PAIR, Some(&body))
            .await?
            .status(),
        StatusCode::UNAUTHORIZED
    );
    let reply = json(response).await?;
    Ok(reply
        .get("key")
        .and_then(Value::as_str)
        .context("Missing grant")?
        .to_owned())
}

#[tokio::test]
async fn qr_new_pairing_reclaims_slots_from_abandoned_phones() -> Result<()> {
    let (dir, app) = fixture(false)?;
    let store = Store::at(dir.path())?;
    let issuer = Access::from_file(&dir.path().join("key"))?.issuer();
    claim(&app, &store, &issuer, Scope::View).await?;
    let mut db = rusqlite::Connection::open(dir.path().join("pairing.db"))?;
    let tx = db.transaction()?;
    for n in 1..64 {
        tx.execute(
            "INSERT INTO devices(issuer,digest,scope,workspace)
             SELECT issuer,?,scope,workspace FROM devices WHERE id=1",
            [format!("expired-{n}")],
        )?;
    }
    assert_eq!(tx.execute("UPDATE devices SET created=0", [])?, 64);
    tx.commit()?;
    claim(&app, &store, &issuer, Scope::View).await?;
    assert_eq!(grants::devices(&store)?.len(), 1);
    Ok(())
}

#[tokio::test]
async fn qr_logout_releases_only_the_current_device_and_expiry_spares_sync() -> Result<()> {
    let dir = tempfile::tempdir()?;
    write_fixture(dir.path())?;
    let store = Store::at(dir.path())?;
    let mut access = Access::from_file(&dir.path().join("key"))?;
    access.sync = true;
    access.control = true;
    let issuer = access.issuer();
    let app = router(store.clone(), access, std::sync::Arc::default());
    let first = claim(&app, &store, &issuer, Scope::View).await?;
    let second = claim(&app, &store, &issuer, Scope::Control).await?;
    let sync = claim(&app, &store, &issuer, Scope::Sync).await?;
    assert_eq!(
        authenticated(&app, &"a".repeat(64), UNPAIR, Some("null"))
            .await?
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        authenticated(&app, &first, UNPAIR, Some(r#"{"id":2}"#))
            .await?
            .status(),
        StatusCode::OK
    );
    for (token, expected) in [
        (&first, StatusCode::UNAUTHORIZED),
        (&second, StatusCode::OK),
    ] {
        assert_eq!(
            authenticated(&app, token, "/v1/workspace", None)
                .await?
                .status(),
            expected
        );
    }
    assert_eq!(grants::devices(&store)?.len(), 2);
    let db = rusqlite::Connection::open(dir.path().join("pairing.db"))?;
    db.execute("UPDATE devices SET created=unixepoch()-86400", [])?;
    assert_eq!(
        authenticated(&app, &second, "/v1/workspace", None)
            .await?
            .status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        authenticated(&app, &sync, "/v2/sync", None).await?.status(),
        StatusCode::OK
    );
    assert_eq!(grants::devices(&store)?.len(), 1);
    Ok(())
}

async fn json(response: Response) -> Result<Value> {
    let bytes = to_bytes(response.into_body(), 16 * 1024 * 1024).await?;
    Ok(serde_json::from_slice(&bytes)?)
}

#[test]
fn rejects_loose_and_malformed_key_files() -> Result<()> {
    let dir = tempfile::tempdir()?;
    write_fixture(dir.path())?;
    let file = dir.path().join("key");
    fs::set_permissions(&file, fs::Permissions::from_mode(0o644))?;
    assert!(Access::from_file(&file).is_err());
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600))?;
    fs::write(&file, "z".repeat(64))?;
    assert!(Access::from_file(&file).is_err());
    Ok(())
}

#[tokio::test]
async fn requires_one_header_and_explicit_control() -> Result<()> {
    let (_dir, app) = fixture(false)?;
    let read = call(&app, "workspace", None).await?;
    assert_eq!(read.status(), StatusCode::OK);
    assert_eq!(
        read.headers()
            .get(header::CACHE_CONTROL)
            .context("missing cache policy")?,
        "no-store"
    );
    assert_eq!(json(read).await?.get("control"), Some(&Value::Bool(false)));
    let wrong = format!("Bearer {}", "b".repeat(64));
    let right = format!("Bearer {}", "a".repeat(64));
    for headers in [vec![], vec![wrong.clone()], vec![right, wrong]] {
        let mut request = Request::builder().uri("/v1/workspace");
        for value in headers {
            request = request.header(header::AUTHORIZATION, value);
        }
        assert_eq!(
            app.clone()
                .oneshot(request.body(Body::empty())?)
                .await?
                .status(),
            StatusCode::UNAUTHORIZED
        );
    }
    for route in [
        "thread", "edit", "revision", "prompts", "undo", "redo", "branch", "branches", "run",
        "stop",
    ] {
        assert_eq!(
            call(&app, route, Some("{}")).await?.status(),
            StatusCode::FORBIDDEN
        );
    }
    Ok(())
}

#[tokio::test]
async fn denies_extra_fields_missing_targets_and_excess_input() -> Result<()> {
    let (_dir, app) = fixture(true)?;
    for (route, body, status) in [
        (
            "thread",
            r#"{"project":1,"provider":"Echo","command":"extra"}"#,
            422,
        ),
        ("thread", r#"{"project":1,"provider":"Disabled"}"#, 409),
        ("run", r#"{"id":1,"body":"   "}"#, 422),
        ("run", r#"{"id":9,"body":"missing"}"#, 404),
        ("stop", r#"{"id":101}"#, 422),
        ("stop", r#"{"id":101,"turn":"old"}"#, 409),
    ] {
        assert_eq!(
            call(&app, route, Some(body)).await?.status().as_u16(),
            status
        );
    }
    for (route, size) in [
        ("edit", 13 * 1024 * 1024),
        ("run", 800 * 1024),
        ("undo", 262_145),
    ] {
        let oversized = "a".repeat(size);
        assert_eq!(
            call(&app, route, Some(&oversized)).await?.status(),
            StatusCode::PAYLOAD_TOO_LARGE
        );
    }
    Ok(())
}

async fn wait_until_idle(app: &Router, id: i64) -> Result<()> {
    let route = format!("messages/{id}");
    let mut tick = tokio::time::interval(Duration::from_millis(25));
    tokio::time::timeout(Duration::from_secs(10), async {
        for _ in 0..401 {
            tick.tick().await;
            let response = call(app, &route, None).await?;
            assert_eq!(response.status(), StatusCode::OK);
            if json(response).await?.get("running") == Some(&Value::Bool(false)) {
                return Ok(());
            }
        }
        anyhow::bail!("Provider remained active")
    })
    .await?
}

#[tokio::test]
async fn runs_edits_and_undo_share_the_real_store() -> Result<()> {
    let (dir, app) = fixture(true)?;
    let created = call(&app, "thread", Some(r#"{"project":1,"provider":"Echo"}"#)).await?;
    let id = json(created).await?.as_i64().context("thread id")?;
    let payload = format!(r#"{{"id":{id},"body":"Check the build"}}"#);
    assert_eq!(
        call(&app, "run", Some(&payload)).await?.status(),
        StatusCode::ACCEPTED
    );
    assert_eq!(
        Store::at(dir.path())?.prompts("Check")?,
        ["Check the build"]
    );
    wait_until_idle(&app, id).await?;
    let store = Store::at(dir.path())?;
    let messages = store.messages(id)?;
    assert_eq!(messages.len(), 2);
    assert_eq!(store.prompts("Check")?, ["Check the build"]);
    for message in messages {
        check_revision(&app, &store, id, &message).await?;
    }
    Ok(())
}

#[tokio::test]
async fn escaped_messages_fit_their_route_without_raising_the_prompt_limit() -> Result<()> {
    let (dir, app) = fixture(true)?;
    let store = Store::at(dir.path())?;
    let id = store.thread(1, "Echo", None)?;
    let prompt = "\u{1}".repeat(omarchycode::MAX_PROMPT_BYTES);
    let payload = serde_json::json!({"id":id, "body":prompt}).to_string();
    assert_eq!(
        call(&app, "run", Some(&payload)).await?.status(),
        StatusCode::ACCEPTED
    );
    wait_until_idle(&app, id).await?;
    let messages = store.messages(id)?;
    let text = "\u{1}".repeat(omarchycode::MAX_REPLY_BYTES);
    for message in &messages {
        let edit = serde_json::json!({"id":message.id, "version":0, "body":text}).to_string();
        let status = call(&app, "edit", Some(&edit)).await?.status();
        if message.role == "user" {
            assert_eq!(status, StatusCode::CONFLICT);
        } else {
            assert_eq!(status, StatusCode::OK);
        }
    }
    let edited = store.messages(id)?;
    assert_eq!(edited.len(), 2);
    assert_eq!(edited.first().context("request")?.body, prompt);
    assert_eq!(edited.last().context("reply")?.body, text);
    Ok(())
}

async fn check_revision(
    app: &Router,
    store: &Store,
    id: i64,
    message: &omarchycode::Message,
) -> Result<()> {
    assert_eq!(message.body, "Check the build");
    let payload = format!(r#"{{"id":{},"version":0,"body":"Edited"}}"#, message.id);
    assert_eq!(
        call(app, "edit", Some(&payload)).await?.status(),
        StatusCode::OK
    );
    assert!(
        store
            .messages(id)?
            .iter()
            .any(|m| m.id == message.id && m.body == "Edited" && m.edited)
    );
    let earlier = format!(r#"{{"id":{},"version":1,"depth":1}}"#, message.id);
    let reply = json(call(app, "revision", Some(&earlier)).await?).await?;
    assert_eq!(
        reply.get("body").and_then(Value::as_str),
        Some(message.body.as_str())
    );
    let stale = format!(r#"{{"id":{},"version":0}}"#, message.id);
    assert_eq!(
        call(app, "undo", Some(&stale)).await?.status(),
        StatusCode::CONFLICT
    );
    let undo = format!(r#"{{"id":{},"version":1}}"#, message.id);
    assert_eq!(
        call(app, "undo", Some(&undo)).await?.status(),
        StatusCode::OK
    );
    assert_eq!(
        call(app, "revision", Some(&earlier)).await?.status(),
        StatusCode::CONFLICT
    );
    assert_eq!(
        call(app, "edit", Some(&payload)).await?.status(),
        StatusCode::CONFLICT
    );
    assert!(
        store
            .messages(id)?
            .iter()
            .any(|m| m.id == message.id && m.body == message.body && !m.edited && m.version == 2)
    );
    Ok(())
}

#[tokio::test]
async fn rejects_duplicate_runs_and_allows_cancellation() -> Result<()> {
    let (dir, app) = fixture(true)?;
    fs::write(
        dir.path().join("providers.json"),
        r#"[{"name":"Busy","command":"sleep","args":["15"]}]"#,
    )?;
    let store = Store::at(dir.path())?;
    let id = store.thread(1, "Busy", None)?;
    let data = format!(r#"{{"id":{id},"body":"Wait"}}"#);
    assert_eq!(
        call(&app, "run", Some(&data)).await?.status(),
        StatusCode::ACCEPTED
    );
    assert_eq!(
        call(&app, "run", Some(&data)).await?.status(),
        StatusCode::CONFLICT
    );
    let stop = stop_request(&app, id).await?;
    assert_eq!(
        call(&app, "stop", Some(&stop)).await?.status(),
        StatusCode::OK
    );
    wait_until_idle(&app, id).await?;
    assert_eq!(store.inspect(id)?.status, "stopped");
    assert_eq!(
        call(&app, "run", Some(&data)).await?.status(),
        StatusCode::ACCEPTED
    );
    assert_eq!(
        call(&app, "stop", Some(&stop)).await?.status(),
        StatusCode::CONFLICT
    );
    let current = stop_request(&app, id).await?;
    assert_ne!(current, stop);
    assert_eq!(
        call(&app, "stop", Some(&current)).await?.status(),
        StatusCode::OK
    );
    wait_until_idle(&app, id).await?;
    assert_eq!(store.inspect(id)?.status, "stopped");
    Ok(())
}

async fn stop_request(app: &Router, id: i64) -> Result<String> {
    let response = json(call(app, &format!("history/{id}/0"), None).await?).await?;
    let turn = response
        .get("turn")
        .and_then(Value::as_str)
        .context("No active turn")?;
    Ok(serde_json::json!({"id":id, "turn":turn}).to_string())
}

#[tokio::test]
async fn stopping_a_different_clients_turn_requires_a_separate_grant() -> Result<()> {
    let (dir, owner) = fixture(true)?;
    fs::write(
        dir.path().join("providers.json"),
        r#"[{"name":"Busy","command":"sleep","args":["15"]}]"#,
    )?;
    let store = Store::at(dir.path())?;
    let id = store.thread(1, "Busy", None)?;
    let key = dir.path().join("key");
    let args = [key.into_os_string(), "--stop-local".into()];
    assert!(super::cli::Command::parse(args.clone().into_iter()).is_err());
    let data = format!(r#"{{"id":{id},"body":"Wait"}}"#);
    assert_eq!(
        call(&owner, "run", Some(&data)).await?.status(),
        StatusCode::ACCEPTED
    );
    let stop = stop_request(&owner, id).await?;
    let super::cli::Command::Serve(access) =
        super::cli::Command::parse(args.into_iter().chain(["--control".into()]))?
    else {
        anyhow::bail!("Expected a server")
    };
    let allowed = router(store.clone(), access, std::sync::Arc::default());
    let mut access = Access::from_file(&dir.path().join("key"))?;
    access.control = true;
    let denied = router(store.clone(), access, std::sync::Arc::default());
    let view = json(call(&denied, &format!("history/{id}/0"), None).await?).await?;
    assert_eq!(view.get("running"), Some(&Value::Bool(true)));
    assert_eq!(view.get("turn"), Some(&Value::Null));
    assert_eq!(
        call(&denied, "stop", Some(&stop)).await?.status(),
        StatusCode::CONFLICT
    );
    assert_eq!(stop_request(&allowed, id).await?, stop);
    assert_eq!(
        call(&allowed, "stop", Some(&stop)).await?.status(),
        StatusCode::OK
    );
    wait_until_idle(&owner, id).await?;
    assert_eq!(store.inspect(id)?.status, "stopped");
    Ok(())
}

#[tokio::test]
async fn a_connected_phone_gets_the_active_host_palette() -> Result<()> {
    let (dir, app) = fixture(false)?;
    Store::at(dir.path())?.save_settings(&omarchycode::Settings {
        theme: "black".into(),
        provider: None,
    })?;
    let workspace = json(call(&app, "workspace", None).await?).await?;
    assert!(workspace.pointer("/projects/0/roots").is_none());
    assert!(workspace.pointer("/projects/0/name").is_some());
    assert_eq!(
        workspace
            .pointer("/palette/background")
            .and_then(Value::as_u64),
        Some(0)
    );
    assert_eq!(
        workspace.pointer("/palette/accent").and_then(Value::as_u64),
        Some(0x00ff_ffff)
    );
    Ok(())
}

#[test]
fn refuses_insecure_hosts_and_credentials_in_urls() {
    for server in [
        "http://computer.example",
        "file:///tmp",
        "https://user@example.org",
        "https://computer.example?token=1",
        "https://computer.example/path",
    ] {
        assert!(super::sync::Peer::new(server, "key").is_err());
    }
    assert!(super::sync::Peer::new("https://computer.example", "key").is_ok());
}

#[tokio::test]
async fn sync_and_control_are_separate_grants() -> Result<()> {
    for control in [true, false] {
        let (_dir, app) = fixture(control)?;
        for (route, method) in [("/v2/sync", "GET"), ("/v2/sync/prompts", "POST")] {
            let req = Request::builder()
                .uri(route)
                .method(method)
                .header(header::AUTHORIZATION, format!("Bearer {}", "a".repeat(64)))
                .body(Body::empty())?;
            let resp = app.clone().oneshot(req).await?;
            assert_eq!(resp.status(), StatusCode::FORBIDDEN);
        }
    }
    let dir = tempfile::tempdir()?;
    write_fixture(dir.path())?;
    let mut access = Access::from_file(&dir.path().join("key"))?;
    access.sync = true;
    let app = router(Store::at(dir.path())?, access, std::sync::Arc::default());
    assert_eq!(
        call(&app, "run", Some("{}")).await?.status(),
        StatusCode::FORBIDDEN
    );
    Ok(())
}

#[tokio::test]
async fn stale_remote_proposals_cannot_replace_a_newer_preference() -> Result<()> {
    let dir = tempfile::tempdir()?;
    write_fixture(dir.path())?;
    let store = Store::at(dir.path())?;
    let mut access = Access::from_file(&dir.path().join("key"))?;
    access.sync = true;
    let app = router(store.clone(), access, std::sync::Arc::default());
    let url = "/v2/sync";
    let auth = format!("Bearer {}", "a".repeat(64));
    let req = Request::builder()
        .uri(url)
        .header(header::AUTHORIZATION, &auth)
        .body(Body::empty())?;
    let hello = json(app.clone().oneshot(req).await?).await?;
    let newer = omarchycode::Settings {
        theme: "light".into(),
        provider: None,
    };
    store.save_settings(&newer)?;
    let payload = serde_json::json!({
        "id": hello.get("id"),
        "expected": hello.get("settings"),
        "next": {"provider":null,"theme":"black"}
    });
    let write = Request::builder()
        .method("POST")
        .uri(url)
        .header(header::AUTHORIZATION, auth)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(serde_json::to_vec(&payload)?))?;
    assert_eq!(app.oneshot(write).await?.status(), StatusCode::CONFLICT);
    assert_eq!(store.settings()?, newer);
    Ok(())
}

type Recorded = std::sync::Arc<std::sync::Mutex<Vec<Vec<String>>>>;

async fn lose_first_receipt(
    axum::extract::State(uploads): axum::extract::State<Recorded>,
    req: Request<Body>,
    next: axum::middleware::Next,
) -> Result<Response, StatusCode> {
    if req.uri().path() != "/v2/sync/prompts" {
        return Ok(next.run(req).await);
    }
    let (parts, body) = req.into_parts();
    let data = to_bytes(body, 16384)
        .await
        .map_err(|_| StatusCode::PAYLOAD_TOO_LARGE)?;
    let payload: Value = serde_json::from_slice(&data).map_err(|_| StatusCode::BAD_REQUEST)?;
    let texts = payload
        .get("prompts")
        .ok_or(StatusCode::BAD_REQUEST)?
        .clone();
    let response = next.run(Request::from_parts(parts, Body::from(data))).await;
    let mut entries = uploads
        .lock()
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    entries.push(serde_json::from_value(texts).map_err(|_| StatusCode::BAD_REQUEST)?);
    if entries.len() == 1 {
        return Err(StatusCode::SERVICE_UNAVAILABLE);
    }
    Ok(response)
}

#[tokio::test]
async fn a_lost_receipt_replays_safely_then_only_changes_cross_the_wire() -> Result<()> {
    use super::sync::{Peer, Resolve};
    let dir = tempfile::tempdir()?;
    write_fixture(dir.path())?;
    let store = Store::at(dir.path())?;
    let mut access = Access::from_file(&dir.path().join("key"))?;
    access.sync = true;
    let uploads = Recorded::default();
    let app = router(store.clone(), access, std::sync::Arc::default()).layer(
        axum::middleware::from_fn_with_state(uploads.clone(), lose_first_receipt),
    );
    let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).await?;
    let peer = Peer::new(
        &format!("http://{}", listener.local_addr()?),
        &format!("Bearer {}", "a".repeat(64)),
    )?;
    let host = tokio::spawn(async move { axum::serve(listener, app).await });
    let dest = tempfile::tempdir()?;
    let local = Store::at(dest.path())?;
    local.import_prompts(&["a".into()])?;
    store.import_prompts(&["b".into()])?;
    assert!(peer.sync(&local, Resolve::Stop).await.is_err());
    assert_eq!(store.prompts("")?, ["a", "b"]);
    peer.sync(&local, Resolve::Stop).await?;
    assert_eq!(local.prompts("")?, ["b", "a"]);
    peer.sync(&local, Resolve::Stop).await?;
    local.import_prompts(&["c".into()])?;
    peer.sync(&local, Resolve::Stop).await?;
    host.abort();
    assert_eq!(store.prompts("")?, ["c", "a", "b"]);
    let recorded = uploads
        .lock()
        .map_err(|_| anyhow::anyhow!("Lost captured uploads"))?;
    assert_eq!(*recorded, [vec!["a"], vec!["a"], vec![], vec!["c"]]);
    Ok(())
}

#[tokio::test]
async fn phone_retries_in_a_fresh_conversation_and_redo_is_conditional() -> Result<()> {
    let (dir, app) = fixture(true)?;
    let store = Store::at(dir.path())?;
    let thread = store.thread(1, "Echo", None)?;
    let input = serde_json::json!({"id":thread,"body":"old"}).to_string();
    assert_eq!(
        call(&app, "run", Some(&input)).await?.status(),
        StatusCode::ACCEPTED
    );
    wait_until_idle(&app, thread).await?;
    let m = store.messages(thread)?.pop().context("answer")?;
    store.edit(m.id, "correction")?;
    store.undo(m.id)?;
    let redo = serde_json::json!({"id":m.id,"version":2}).to_string();
    assert_eq!(
        call(&app, "redo", Some(&redo)).await?.status(),
        StatusCode::OK
    );
    assert_eq!(
        call(&app, "redo", Some(&redo)).await?.status(),
        StatusCode::CONFLICT
    );
    let req = |version| {
        serde_json::json!({"id":m.id,"version":version,"body":"correction","resend":true})
            .to_string()
    };
    assert_eq!(
        call(&app, "branch", Some(&req(2))).await?.status(),
        StatusCode::CONFLICT
    );
    let child = json(call(&app, "branch", Some(&req(3))).await?)
        .await?
        .get("id")
        .and_then(Value::as_i64)
        .context("branch")?;
    wait_until_idle(&app, child).await?;
    let query = serde_json::json!({"id":child,"after":0}).to_string();
    let tree = json(call(&app, "branches", Some(&query)).await?).await?;
    assert_eq!(
        tree.pointer("/1/origin").and_then(Value::as_i64),
        Some(thread)
    );
    assert_eq!(store.messages(child)?.pop().context("retry")?.body, "old");
    assert_eq!(
        store.messages(thread)?.pop().context("original")?.body,
        "correction"
    );
    Ok(())
}
