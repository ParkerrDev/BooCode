use super::*;
use crate::{
    Jobs,
    live::{Activity, PREVIEW_BYTES},
};
use omarchycode::{Output, Permission, Tool, ToolState};
use serde_json::json;
use std::sync::Arc;

#[test]
fn preview_preserves_utf8_and_never_includes_tool_arguments_or_diagnostics() {
    let mut a = Activity::default();
    a.observe(Output::Text(&"🦜".repeat(4096)), true);
    a.observe(Output::Preview("✓"), true);
    a.observe(Output::Progress("diagnostics"), true);
    a.observe(Output::Confirmed("final"), true);
    let mut tool = Tool::new("build", ToolState::Running);
    tool.detail = "private arguments".into();
    tool.number = 1;
    a.observe(Output::Tool(&tool), true);
    tool.state = ToolState::Failed;
    a.observe(Output::Tool(&tool), true);
    assert_eq!((a.tools, a.completed, a.problems), (1, 0, 1));
    assert!(a.clipped && a.preview.len() <= PREVIEW_BYTES);
    assert!(a.preview.ends_with("🦜✓"));
    assert!(a.preview.chars().all(|c| matches!(c, '🦜' | '✓')));
    assert_eq!(a.last_tool, "build");
    let p = Permission {
        what: "edit".into(),
        ticket: "unique".into(),
        wants: omarchycode::access::Wants::default(),
    };
    a.observe(Output::Permission(Some(&p)), false);
    assert!(a.waiting && a.review.is_none());
    a.observe(Output::Permission(None), false);
    assert!(!a.waiting);
}

fn access(dir: &Path) -> Result<Access> {
    let key = dir.join("key").into_os_string();
    let flags = [key, "--review-tools".into()];
    assert!(crate::Command::parse(flags.clone().into_iter()).is_err());
    let args = flags
        .into_iter()
        .chain(["--control", "--port", "7300", "--stop-local", "--sync"].map(Into::into));
    let crate::Command::Serve(access) = crate::Command::parse(args)? else {
        anyhow::bail!("Expected server")
    };
    assert!(access.control && access.review_tools() && access.stop_local && access.sync);
    Ok(access)
}

fn ask(store: &Store, jobs: &Jobs, id: i64) -> Result<Permission> {
    rusqlite::Connection::open(store.directory().join("state.db"))?.execute(
        "INSERT INTO bs_permissions(thread,what) VALUES(?,'edit')",
        [id],
    )?;
    let question = store.permission(id)?.context("missing request")?;
    jobs.observe(id, Output::Permission(Some(&question)), true);
    Ok(question)
}

async fn check_grants(
    app: &Router,
    store: &Store,
    issuer: &str,
    id: i64,
    body: &str,
) -> Result<String> {
    let view = claim(app, store, issuer, Scope::View).await?;
    let control = claim(app, store, issuer, Scope::Control).await?;
    let history = format!("/v1/history/{id}/0");
    let visible = json(authenticated(app, &view, &history, None).await?).await?;
    assert!(visible.get("activity").is_none());
    let workspace = json(authenticated(app, &view, "/v1/workspace", None).await?).await?;
    assert!(workspace.get("pending_reviews").is_none());
    let denied = authenticated(app, &view, "/v1/decision", Some(body)).await?;
    assert_eq!(denied.status(), StatusCode::UNAUTHORIZED);
    let allowed = json(authenticated(app, &control, &history, None).await?).await?;
    assert_eq!(
        allowed.pointer("/activity/review/what"),
        Some(&json!("edit"))
    );
    let workspace = json(authenticated(app, &control, "/v1/workspace", None).await?).await?;
    assert_eq!(workspace.get("pending_reviews"), Some(&json!([id])));
    let legacy = json(call(app, &format!("messages/{id}"), None).await?).await?;
    assert!(legacy.get("activity").is_none());
    Ok(control)
}

#[tokio::test]
async fn only_the_owning_gateway_can_answer_once_for_a_live_matching_turn() -> Result<()> {
    let (dir, old) = fixture(true)?;
    fs::write(
        dir.path().join("providers.json"),
        r#"[{"name":"Busy","command":"sleep","args":["15"]}]"#,
    )?;
    let store = Store::at(dir.path())?;
    let id = store.thread(1, "Busy", None)?;
    let owner = access(dir.path())?;
    let issuer = owner.issuer();
    let jobs = Arc::new(Jobs::default());
    let app = router(store.clone(), owner, jobs.clone());
    let other = router(store.clone(), access(dir.path())?, Arc::default());
    let start = json!({"id":id,"body":"wait"}).to_string();
    assert_eq!(
        call(&app, "run", Some(&start)).await?.status(),
        StatusCode::ACCEPTED
    );
    let turn = store.inspect(id)?.turn.context("turn")?;
    let p = ask(&store, &jobs, id)?;
    let body = json!({"id":id,"turn":turn,"ticket":p.ticket,"allow":true}).to_string();
    let control = check_grants(&app, &store, &issuer, id, &body).await?;
    assert_eq!(
        call(&old, "decision", Some(&body)).await?.status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(&other, "decision", Some(&body)).await?.status(),
        StatusCode::CONFLICT
    );
    assert!(store.decide_on_turn(id, "wrong", &p.ticket, false).is_err());
    let stale = body.replace(&turn, "old");
    assert_eq!(
        call(&app, "decision", Some(&stale)).await?.status(),
        StatusCode::CONFLICT
    );
    let (left, right) = tokio::join!(
        authenticated(&app, &control, "/v1/decision", Some(&body)),
        authenticated(&app, &control, "/v1/decision", Some(&body))
    );
    let mut codes = [left?.status(), right?.status()];
    codes.sort();
    assert_eq!(codes, [StatusCode::OK, StatusCode::CONFLICT]);
    assert!(store.permission(id)?.is_none());
    assert!(store.decide(id, &p.ticket, false).is_err());
    let stop = stop_request(&app, id).await?;
    assert_eq!(
        call(&app, "stop", Some(&stop)).await?.status(),
        StatusCode::OK
    );
    wait_until_idle(&app, id).await?;
    assert_eq!(
        call(&app, "decision", Some(&body)).await?.status(),
        StatusCode::CONFLICT
    );
    Ok(())
}
