use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use omarchycode::{Message, Snapshot, Store};
use serde::{Deserialize, Serialize};
use tokio::task;

use crate::{Shared, jobs};

type Reply<T> = Result<Json<T>, StatusCode>;

async fn blocking<T, F>(state: &Shared, operation: F) -> Result<T, StatusCode>
where
    T: Send + 'static,
    F: FnOnce(Store) -> omarchycode::Result<T> + Send + 'static,
{
    let store = state.store.clone();
    task::spawn_blocking(move || operation(store))
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .map_err(|_| StatusCode::CONFLICT)
}

#[derive(Serialize)]
pub struct Workspace {
    palette: omarchycode::Palette,
    control: bool,
    #[serde(flatten)]
    data: Snapshot,
}

pub async fn workspace(State(state): State<Shared>) -> Reply<Workspace> {
    let (data, palette) = blocking(&state, |store| {
        Ok((
            store.snapshot()?,
            omarchycode::palette(&store.settings()?.theme),
        ))
    })
    .await?;
    Ok(Json(Workspace {
        palette,
        control: state.access.control,
        data,
    }))
}

#[derive(Serialize)]
pub struct Transcript {
    running: bool,
    messages: Vec<Message>,
}

pub async fn messages(State(state): State<Shared>, Path(id): Path<i64>) -> Reply<Transcript> {
    let running = state.jobs.active(id)?;
    let messages = blocking(&state, move |s| s.messages(id)).await?;
    Ok(Json(Transcript { running, messages }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewThread {
    project: i64,
    provider: String,
    parent: Option<i64>,
}

pub async fn thread(State(state): State<Shared>, Json(input): Json<NewThread>) -> Reply<i64> {
    blocking(&state, move |s| {
        s.thread(input.project, &input.provider, input.parent)
    })
    .await
    .map(Json)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Text {
    id: i64,
    body: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    id: i64,
}

pub async fn edit(State(state): State<Shared>, Json(input): Json<Text>) -> Reply<()> {
    blocking(&state, move |s| s.edit(input.id, &input.body))
        .await
        .map(Json)
}

pub async fn undo(State(state): State<Shared>, Json(input): Json<Target>) -> Reply<()> {
    blocking(&state, move |s| s.undo(input.id)).await.map(Json)
}

pub async fn run(
    State(state): State<Shared>,
    Json(input): Json<Text>,
) -> Result<StatusCode, StatusCode> {
    if omarchycode::validate_body(&input.body).is_err() {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    let snapshot = blocking(&state, |s| s.snapshot()).await?;
    let threads = snapshot.threads;
    let thread = threads
        .iter()
        .find(|t| t.id == input.id)
        .ok_or(StatusCode::NOT_FOUND)?;
    if thread.status == "running" || !snapshot.providers.iter().any(|p| p.name == thread.provider) {
        return Err(StatusCode::CONFLICT);
    }
    jobs::start(state, input.id, input.body).await?;
    Ok(StatusCode::ACCEPTED)
}

pub async fn stop(State(state): State<Shared>, Json(input): Json<Target>) -> Reply<()> {
    state.jobs.stop(input.id)?;
    Ok(Json(()))
}

pub async fn export(State(state): State<Shared>) -> Reply<crate::sync::Bundle> {
    blocking(&state, |store| crate::sync::Bundle::export(&store))
        .await
        .map(Json)
}
