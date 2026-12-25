use super::*;
use crate::pocket::{Act, Choose, Desk, Flag, Organize, Task, TaskChange, TaskEdit, Usage};
use omarchycode::Output;
use serde::de::DeserializeOwned;
use std::sync::Arc;

fn phone(dir: &Path) -> Result<(Store, Router)> {
    write_fixture(dir)?;
    let mut access = Access::new(format!("Bearer {}", "a".repeat(64)), true);
    access.own_phone();
    let store = Store::at(dir)?;
    Ok((store.clone(), router(store, access, Arc::default())))
}

async fn read<T: DeserializeOwned>(response: Response) -> Result<T> {
    assert_eq!(response.status(), StatusCode::OK);
    Ok(serde_json::from_slice(
        &to_bytes(response.into_body(), 1 << 20).await?,
    )?)
}

async fn desk(app: &Router) -> Result<Desk> {
    let ws: Value = read(call(app, "workspace", None).await?).await?;
    Ok(serde_json::from_value(
        ws.get("desk").context("no desk")?.clone(),
    )?)
}

#[tokio::test]
async fn a_phone_starts_a_thread_and_puts_it_in_order() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (store, app) = phone(dir.path())?;
    let choose = Choose {
        project: 1,
        provider: "Echo".into(),
        ..Choose::default()
    };
    let id: i64 = read(call(&app, "model", Some(&serde_json::to_string(&choose)?)).await?).await?;
    assert_eq!(store.thread_by_id(id)?.provider, "Echo");
    let blank = |desk: &Desk| desk.threads.get(&id).is_some_and(|f| f.has(Flag::Blank));
    assert!(blank(&desk(&app).await?));
    for act in [Act::Rename("From the sofa".into()), Act::Settle(true)] {
        let body = serde_json::to_string(&Organize { id, act })?;
        read::<()>(call(&app, "organize", Some(&body)).await?).await?;
    }
    let now = desk(&app).await?;
    assert!(now.threads.get(&id).is_some_and(|f| f.has(Flag::Settled)));
    assert_eq!(now.commands.get("Echo").map(String::as_str), Some("cat"));
    assert_eq!(store.thread_by_id(id)?.title, "From the sofa");
    let body = serde_json::to_string(&Organize {
        id,
        act: Act::Delete,
    })?;
    read::<()>(call(&app, "organize", Some(&body)).await?).await?;
    assert!(store.thread_by_id(id).is_err());
    Ok(())
}

#[tokio::test]
async fn a_task_list_is_shared_with_the_phone() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (store, app) = phone(dir.path())?;
    let thread = store.thread(1, "Echo", None)?;
    let change = |change| {
        let app = app.clone();
        async move {
            let body = serde_json::to_string(&TaskEdit { thread, change })?;
            read::<Vec<Task>>(call(&app, "tasks", Some(&body)).await?).await
        }
    };
    let list = change(TaskChange::Add("Ship it".into())).await?;
    let id = list.first().context("no task")?.id;
    let list = change(TaskChange::Done(id, true)).await?;
    assert!(list.first().is_some_and(|t| t.state == "done"));
    let now = desk(&app).await?;
    assert_eq!(
        now.threads.get(&thread).map(|f| (f.done, f.tasks)),
        Some((1, 1))
    );
    let seen: Vec<Task> = read(call(&app, &format!("tasks/{thread}"), None).await?).await?;
    assert_eq!(seen, list);
    assert_eq!(change(TaskChange::Remove(id)).await?, []);
    let usage: Usage = read(call(&app, "usage/week", None).await?).await?;
    assert_eq!(usage.periods.len(), 7);
    assert_eq!(
        call(&app, "usage/forever", None).await?.status(),
        StatusCode::NOT_FOUND
    );
    Ok(())
}

/// A turn that another window runs: its words show, a tool can be allowed,
/// and a command that wants root cannot.
#[tokio::test]
async fn a_phone_follows_and_answers_a_run_from_the_computer() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (store, app) = phone(dir.path())?;
    let id = store.thread(1, "Echo", None)?;
    let db = rusqlite::Connection::open(dir.path().join("state.db"))?;
    let turn: String = db.query_row(
        "INSERT INTO live_turns(thread) VALUES(?) RETURNING turn",
        [id],
        |r| r.get(0),
    )?;
    db.execute("UPDATE threads SET status='running' WHERE id=?", [id])?;
    db.execute(
        "INSERT INTO bs_permissions(thread,what) VALUES(?,'edit')",
        [id],
    )?;
    let mut writer = omarchycode::TailWriter::new(&store, id, &turn).context("no tail")?;
    writer.observe(Output::Text("Reading the plan"));
    let page = || async {
        let page: Value = read(call(&app, &format!("history/{id}/0"), None).await?).await?;
        Ok::<_, anyhow::Error>(page)
    };
    let now = page().await?;
    assert_eq!(
        now.pointer("/activity/preview"),
        Some(&"Reading the plan".into())
    );
    let ticket = now
        .pointer("/activity/review/ticket")
        .and_then(Value::as_str)
        .context("no request")?
        .to_owned();
    let answer = serde_json::json!({"id":id,"turn":turn,"ticket":ticket,"allow":true}).to_string();
    db.execute(
        "INSERT INTO sudo_questions(ticket,pid,kind) VALUES(?,1,1)",
        [&ticket],
    )?;
    let now = page().await?;
    assert_eq!(now.pointer("/activity/waiting"), Some(&true.into()));
    assert!(now.pointer("/activity/review").is_none_or(Value::is_null));
    let refused = call(&app, "decision", Some(&answer)).await?;
    assert_eq!(refused.status(), StatusCode::CONFLICT);
    db.execute("DELETE FROM sudo_questions", [])?;
    read::<()>(call(&app, "decision", Some(&answer)).await?).await?;
    let stop = serde_json::json!({"id":id,"turn":turn}).to_string();
    read::<()>(call(&app, "stop", Some(&stop)).await?).await?;
    Ok(())
}
