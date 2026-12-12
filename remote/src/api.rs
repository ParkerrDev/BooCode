use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use omarchycode::{Message, Provider, Store, Thread};
use serde::{Deserialize, Serialize};
use tokio::task;

use crate::{Shared, jobs};

type Reply<T> = Result<Json<T>, StatusCode>;

pub(crate) async fn blocking<T, F, E>(state: &Shared, operation: F) -> Result<T, StatusCode>
where
    T: Send + 'static,
    F: FnOnce(Store) -> Result<T, E> + Send + 'static,
    E: Send + 'static,
{
    let store = state.store.clone();
    task::spawn_blocking(move || operation(store))
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .map_err(|_| StatusCode::CONFLICT)
}

#[derive(Serialize)]
struct Project {
    id: i64,
    name: String,
}

#[derive(Serialize)]
pub struct Workspace {
    palette: omarchycode::Palette,
    control: bool,
    projects: Vec<Project>,
    threads: Vec<Thread>,
    providers: Vec<Provider>,
    prompts: Vec<String>,
}

pub async fn workspace(
    State(state): State<Shared>,
    scope: Option<axum::Extension<crate::link::Scope>>,
) -> Reply<Workspace> {
    let (data, palette) = blocking(&state, |store| {
        Ok::<_, omarchycode::Error>((
            store.snapshot()?,
            omarchycode::palette(&store.settings()?.theme),
        ))
    })
    .await?;
    Ok(Json(Workspace {
        palette,
        control: state.access.control && scope.is_none_or(|s| s.0 == crate::link::Scope::Control),
        projects: data
            .projects
            .into_iter()
            .map(|p| Project {
                id: p.id,
                name: p.name,
            })
            .collect(),
        threads: data.threads,
        providers: data.providers,
        prompts: data.prompts,
    }))
}

#[derive(Serialize)]
pub struct Transcript {
    running: bool,
    stopping: bool,
    turn: Option<String>,
    messages: Vec<Message>,
    #[serde(skip_serializing_if = "Option::is_none")]
    older: Option<i64>,
}

fn may_stop(state: &Shared, id: i64, turn: &str) -> Result<bool, StatusCode> {
    Ok(state.access.control && (state.access.stop_local || state.jobs.owns(id, turn)?))
}

pub async fn messages(State(state): State<Shared>, Path(id): Path<i64>) -> Reply<Transcript> {
    let (active, messages) = blocking(&state, move |s| s.conversation(id)).await?;
    transcript(&state, id, active, messages, None)
}

pub async fn history(
    State(state): State<Shared>,
    Path((id, cursor)): Path<(i64, u64)>,
) -> Reply<Transcript> {
    let cursor = i64::try_from(cursor).map_err(|_| StatusCode::BAD_REQUEST)?;
    let before = (cursor != 0).then_some(cursor);
    let (active, messages, older) =
        blocking(&state, move |s| s.conversation_page(id, before)).await?;
    transcript(&state, id, active, messages, older)
}

fn transcript(
    state: &Shared,
    id: i64,
    active: omarchycode::Turn,
    messages: Vec<Message>,
    older: Option<i64>,
) -> Reply<Transcript> {
    let turn = match active.turn {
        Some(value) if !active.stopping && may_stop(state, id, &value)? => Some(value),
        _ => None,
    };
    Ok(Json(Transcript {
        running: active.status == "running",
        stopping: active.stopping,
        turn,
        messages,
        older,
    }))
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
    turn: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Edit {
    id: i64,
    version: i64,
    body: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Undo {
    id: i64,
    version: i64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Earlier {
    id: i64,
    version: i64,
    depth: u32,
}

pub async fn revision(
    State(state): State<Shared>,
    Json(input): Json<Earlier>,
) -> Reply<omarchycode::Revision> {
    blocking(&state, move |s| {
        s.revision(input.id, input.version, input.depth)
    })
    .await
    .map(Json)
}

pub async fn prompts(State(state): State<Shared>, Json(query): Json<String>) -> Reply<Vec<String>> {
    if query.len() > 1024 {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    blocking(&state, move |s| s.recent_prompts(&query))
        .await
        .map(Json)
}

pub async fn edit(State(state): State<Shared>, Json(input): Json<Edit>) -> Reply<()> {
    blocking(&state, move |s| {
        s.revise_if_unchanged(input.id, input.version, Some(&input.body))
    })
    .await
    .map(Json)
}

pub async fn undo(State(state): State<Shared>, Json(input): Json<Undo>) -> Reply<()> {
    blocking(&state, move |s| {
        s.revise_if_unchanged(input.id, input.version, None)
    })
    .await
    .map(Json)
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
    if !may_stop(&state, input.id, &input.turn)? {
        return Err(StatusCode::CONFLICT);
    }
    blocking(&state, move |s| {
        s.stop_turn(input.id, &input.turn, omarchycode::Origin::Local)
    })
    .await
    .map(Json)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fork {
    id: i64,
    version: i64,
    body: String,
    resend: bool,
}

pub async fn branch(State(state): State<Shared>, Json(input): Json<Fork>) -> Reply<Thread> {
    let start = blocking(&state, move |s| {
        s.branch(
            input.id,
            Some(input.version),
            Some(&input.body),
            input.resend,
        )
    })
    .await?;
    let id = start.thread;
    if let Some(prompt) = start.prompt {
        jobs::start(state.clone(), id, prompt).await?;
    }
    blocking(&state, move |s| s.thread_by_id(id))
        .await
        .map(Json)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tree {
    id: i64,
    after: i64,
}

pub async fn branches(
    State(state): State<Shared>,
    Json(input): Json<Tree>,
) -> Reply<Vec<omarchycode::Branch>> {
    blocking(&state, move |s| s.branches(input.id, input.after))
        .await
        .map(Json)
}

pub async fn redo(State(state): State<Shared>, Json(input): Json<Undo>) -> Reply<()> {
    blocking(&state, move |s| s.redo(input.id, Some(input.version)))
        .await
        .map(Json)
}
