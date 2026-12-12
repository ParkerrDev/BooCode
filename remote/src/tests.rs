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

use super::{Access, Store, router};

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
    let access = Access::from_file(&dir.path().join("key"), control, 0)?;
    let store = Store::at(dir.path())?;
    Ok((dir, router(store, access, std::sync::Arc::default())))
}

async fn call(app: &Router, action: &str, data: Option<&str>) -> Result<Response> {
    let mut builder = Request::builder()
        .uri(format!("/v1/{action}"))
        .header(header::AUTHORIZATION, format!("Bearer {}", "a".repeat(64)));
    if data.is_some() {
        builder = builder
            .method("POST")
            .header(header::CONTENT_TYPE, "application/json");
    }
    let req = builder.body(Body::from(data.unwrap_or_default().to_owned()))?;
    Ok(app.clone().oneshot(req).await?)
}

async fn json(response: Response) -> Result<Value> {
    let bytes = to_bytes(response.into_body(), 1_048_576).await?;
    Ok(serde_json::from_slice(&bytes)?)
}

#[test]
fn rejects_loose_and_malformed_key_files() -> Result<()> {
    let dir = tempfile::tempdir()?;
    write_fixture(dir.path())?;
    let file = dir.path().join("key");
    fs::set_permissions(&file, fs::Permissions::from_mode(0o644))?;
    assert!(Access::from_file(&file, false, 0).is_err());
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600))?;
    fs::write(&file, "z".repeat(64))?;
    assert!(Access::from_file(&file, false, 0).is_err());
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
    for route in ["thread", "edit", "undo", "run", "stop"] {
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
        ("stop", r#"{"id":101}"#, 404),
    ] {
        assert_eq!(
            call(&app, route, Some(body)).await?.status().as_u16(),
            status
        );
    }
    let oversized = "a".repeat(262_145);
    assert_eq!(
        call(&app, "edit", Some(&oversized)).await?.status(),
        StatusCode::PAYLOAD_TOO_LARGE
    );
    Ok(())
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
    let route = format!("messages/{id}");
    for _ in 0..100 {
        let state = json(call(&app, &route, None).await?).await?;
        if state.get("running") == Some(&Value::Bool(false)) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let store = Store::at(dir.path())?;
    let messages = store.messages(id)?;
    assert_eq!(messages.len(), 2);
    assert_eq!(store.prompts("Check")?, ["Check the build"]);
    for message in messages {
        assert_eq!(message.body, "Check the build");
        let payload = format!(r#"{{"id":{},"body":"Edited"}}"#, message.id);
        assert_eq!(
            call(&app, "edit", Some(&payload)).await?.status(),
            StatusCode::OK
        );
        assert!(
            store
                .messages(id)?
                .iter()
                .any(|m| m.id == message.id && m.body == "Edited" && m.edited)
        );
        let undo = format!(r#"{{"id":{}}}"#, message.id);
        assert_eq!(
            call(&app, "undo", Some(&undo)).await?.status(),
            StatusCode::OK
        );
        assert!(
            store
                .messages(id)?
                .iter()
                .any(|m| m.id == message.id && m.body == message.body && !m.edited)
        );
    }
    Ok(())
}

#[tokio::test]
async fn separate_workspaces_pull_only_preferences_and_prompts() -> Result<()> {
    let (source, app) = fixture(false)?;
    let origin = Store::at(source.path())?;
    origin.import_prompts(&["new".into(), "prior".into()])?;
    origin.save_settings(&omarchycode::Settings {
        provider: Some("Echo".into()),
        theme: "black".into(),
    })?;
    origin.thread(1, "Echo", None)?;
    let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).await?;
    let url = format!("http://{}", listener.local_addr()?);
    let host = tokio::spawn(async move { axum::serve(listener, app).await });
    let dest = tempfile::tempdir()?;
    let target = Store::at(dest.path())?;
    for expected in [2, 0] {
        let data = super::sync::fetch(&url, format!("Bearer {}", "a".repeat(64))).await?;
        assert_eq!(data.save(&target)?, expected);
    }
    host.abort();
    assert_eq!(target.settings()?.theme, "black");
    assert_eq!(target.settings()?.provider, None);
    assert_eq!(target.prompts("")?, ["new", "prior"]);
    assert!(target.snapshot()?.threads.is_empty());
    assert!(!dest.path().join("providers.json").exists());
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
    let stop = format!(r#"{{"id":{id}}}"#);
    assert_eq!(
        call(&app, "run", Some(&data)).await?.status(),
        StatusCode::ACCEPTED
    );
    assert_eq!(
        call(&app, "run", Some(&data)).await?.status(),
        StatusCode::CONFLICT
    );
    assert_eq!(
        call(&app, "stop", Some(&stop)).await?.status(),
        StatusCode::OK
    );
    for _ in 0..100 {
        if store
            .snapshot()?
            .threads
            .first()
            .is_some_and(|t| t.status == "stopped")
        {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    anyhow::bail!("Cancellation did not stop the provider")
}

#[tokio::test]
async fn a_connected_phone_gets_the_active_host_palette() -> Result<()> {
    let (dir, app) = fixture(false)?;
    Store::at(dir.path())?.save_settings(&omarchycode::Settings {
        theme: "black".into(),
        provider: None,
    })?;
    let workspace = json(call(&app, "workspace", None).await?).await?;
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
