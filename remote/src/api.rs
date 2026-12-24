use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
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

/// Only threads that run on this computer are served. A copy of one from
/// another computer is not passed on, and only that computer changes it.
pub(crate) async fn ours(state: &Shared, thread: i64) -> Result<(), StatusCode> {
    let copy = blocking(state, move |s| s.origin(thread)).await?.is_some();
    if copy {
        return Err(StatusCode::NOT_FOUND);
    }
    Ok(())
}

async fn our_message(state: &Shared, message: i64) -> Result<(), StatusCode> {
    if blocking(state, move |s| s.is_copied(message)).await? {
        return Err(StatusCode::NOT_FOUND);
    }
    Ok(())
}

#[derive(Serialize)]
struct Project {
    id: i64,
    name: String,
}

#[derive(Serialize)]
pub struct Workspace {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pending_reviews: Vec<i64>,
    desk: crate::pocket::Desk,
    file_uploads: bool,
    project_drafts: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    draft_edits: Option<u8>,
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
    let (data, desk, palette) = blocking(&state, |store| {
        let data = store.snapshot()?;
        let desk = crate::desk::desk(&store, &data)?;
        let palette = omarchycode::palette(&store.settings()?.theme);
        Ok::<_, omarchycode::Error>((data, desk, palette))
    })
    .await?;
    let control = state.access.control && scope.is_none_or(|s| s.0 == crate::link::Scope::Control);
    Ok(Json(Workspace {
        pending_reviews: if control && state.access.review_everything() {
            let waits = desk
                .threads
                .iter()
                .filter(|(_, f)| f.has(crate::pocket::Flag::Approval));
            waits.map(|(id, _)| *id).collect()
        } else if control && state.access.review_tools() {
            state.jobs.reviews()?
        } else {
            Vec::new()
        },
        desk,
        file_uploads: control,
        project_drafts: true,
        draft_edits: control.then_some(1),
        palette,
        control,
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
    #[serde(skip_serializing_if = "Option::is_none")]
    activity: Option<crate::live::Activity>,
    #[serde(skip_serializing_if = "Option::is_none")]
    rewind: Option<omarchycode::RewindPoint>,
    running: bool,
    succeeded: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    delivery: Option<omarchycode::DeliveryTarget>,
    stopping: bool,
    turn: Option<String>,
    messages: Vec<MobileMessage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    older: Option<i64>,
}

#[derive(Serialize)]
struct MobileMessage {
    #[serde(flatten)]
    message: Message,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    files: Vec<omarchycode::Attachment>,
}

fn may_stop(state: &Shared, id: i64, turn: &str) -> Result<bool, StatusCode> {
    Ok(state.access.control && (state.access.stop_local || state.jobs.owns(id, turn)?))
}

pub async fn messages(State(state): State<Shared>, Path(id): Path<i64>) -> Reply<Transcript> {
    ours(&state, id).await?;
    let (active, messages) = blocking(&state, move |s| s.conversation(id)).await?;
    transcript(
        &state,
        false,
        omarchycode::PhonePage {
            turn: active,
            messages,
            older: None,
            delivery: None,
            rewind: None,
        },
    )
}

pub async fn history(
    State(state): State<Shared>,
    Path((id, cursor)): Path<(i64, u64)>,
    scope: Option<axum::Extension<crate::link::Scope>>,
) -> Reply<Transcript> {
    ours(&state, id).await?;
    let cursor = i64::try_from(cursor).map_err(|_| StatusCode::BAD_REQUEST)?;
    let before = (cursor != 0).then_some(cursor);
    let control = state.access.control && scope.is_none_or(|s| s.0 == crate::link::Scope::Control);
    let everything = control && before.is_none() && state.access.review_everything();
    let (page, now) = blocking(&state, move |s| {
        let page = s.phone_page(id, before, control)?;
        let turn = page.turn.turn.as_deref().filter(|_| everything);
        let now = turn.map(|turn| following(&s, id, turn)).transpose()?;
        Ok::<_, omarchycode::Error>((page, now))
    })
    .await?;
    let mut reply = transcript(&state, control && before.is_none(), page)?;
    if now.is_some() {
        reply.0.activity = now;
    }
    Ok(reply)
}

/// What a turn is doing, whichever window runs it. A command that wants root
/// is answered at the computer, not from a pocket.
fn following(store: &Store, thread: i64, turn: &str) -> omarchycode::Result<crate::live::Activity> {
    let tail = store.tail(thread, turn).unwrap_or_default();
    let ask = store.permission(thread)?;
    Ok(crate::live::Activity {
        preview: tail.text,
        clipped: tail.clipped,
        tools: tail.tools,
        completed: tail.completed,
        problems: tail.problems,
        last_tool: tail.tool,
        waiting: ask.is_some(),
        review: ask.filter(answerable).map(|p| crate::live::Review {
            ticket: p.ticket,
            what: p.what,
        }),
    })
}

fn answerable(ask: &omarchycode::Permission) -> bool {
    matches!(ask.wants, omarchycode::access::Wants::Tool)
}

fn transcript(state: &Shared, live: bool, page: omarchycode::PhonePage) -> Reply<Transcript> {
    let omarchycode::PhonePage {
        turn: active,
        messages,
        older,
        delivery,
        rewind,
    } = page;
    let turn = match active.turn {
        Some(value) if !active.stopping && may_stop(state, active.thread, &value)? => Some(value),
        _ => None,
    };
    let rewind = rewind.filter(|p| active.status != "running" || turn.as_ref() == Some(&p.turn));
    let activity = if live && let Some(token) = &turn {
        state.jobs.activity(active.thread, token)?
    } else {
        None
    };
    Ok(Json(Transcript {
        activity,
        rewind,
        running: active.status == "running",
        succeeded: active.status == "idle",
        delivery,
        stopping: active.stopping,
        turn,
        messages: messages
            .into_iter()
            .map(|mut message| MobileMessage {
                files: std::mem::take(&mut message.attachments),
                message,
            })
            .collect(),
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
    if let Some(parent) = input.parent {
        ours(&state, parent).await?;
    }
    blocking(&state, move |s| {
        s.thread(input.project, &input.provider, input.parent)
    })
    .await
    .map(Json)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Text {
    pub(super) id: i64,
    pub(super) body: String,
    pub(super) delivery: Option<omarchycode::DeliveryTarget>,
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
    our_message(&state, input.id).await?;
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
    our_message(&state, input.id).await?;
    blocking(&state, move |s| {
        s.revise_if_unchanged(input.id, input.version, Some(&input.body))
    })
    .await
    .map(Json)
}

pub async fn undo(State(state): State<Shared>, Json(input): Json<Undo>) -> Reply<()> {
    our_message(&state, input.id).await?;
    blocking(&state, move |s| {
        s.revise_if_unchanged(input.id, input.version, None)
    })
    .await
    .map(Json)
}

pub async fn run(
    State(state): State<Shared>,
    Json(input): Json<Text>,
) -> Result<Response, StatusCode> {
    dispatch(state, input, jobs::Files::Drafts(Vec::new())).await
}

pub(super) async fn dispatch(
    state: Shared,
    input: Text,
    files: jobs::Files,
) -> Result<Response, StatusCode> {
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
    let next = jobs::start(state, input.id, input.body, files, input.delivery).await?;
    Ok(match next {
        None => StatusCode::ACCEPTED.into_response(),
        Some(receipt) => (StatusCode::ACCEPTED, Json(receipt)).into_response(),
    })
}

pub async fn rewind(
    State(state): State<Shared>,
    Json(target): Json<omarchycode::RewindPoint>,
) -> Reply<Thread> {
    ours(&state, target.thread).await?;
    let allowed = may_stop(&state, target.thread, &target.turn)?;
    blocking(&state, move |s| s.rewind_checked(&target, allowed))
        .await
        .map(Json)
}

pub async fn decision(
    State(state): State<Shared>,
    Json(answer): Json<crate::live::Decision>,
) -> Reply<()> {
    if !state.access.review_tools() {
        return Err(StatusCode::FORBIDDEN);
    }
    let ticket = if state.access.review_everything() {
        let ask = blocking(&state, move |s| s.permission(answer.id)).await?;
        ask.filter(answerable).map(|p| p.ticket)
    } else {
        let current = state.jobs.activity(answer.id, &answer.turn)?;
        current.and_then(|a| a.review).map(|r| r.ticket)
    };
    if ticket.is_none_or(|t| t != answer.ticket) {
        return Err(StatusCode::CONFLICT);
    }
    let jobs = state.jobs.clone();
    blocking(&state, move |s| {
        s.decide_on_turn(answer.id, &answer.turn, &answer.ticket, answer.allow)?;
        jobs.answered(answer.id, &answer.ticket);
        Ok::<_, omarchycode::Error>(())
    })
    .await
    .map(Json)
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
    our_message(&state, input.id).await?;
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
        jobs::start(
            state.clone(),
            id,
            prompt,
            jobs::Files::Drafts(start.files),
            None,
        )
        .await?;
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
    ours(&state, input.id).await?;
    blocking(&state, move |s| s.branches(input.id, input.after))
        .await
        .map(Json)
}

pub async fn redo(State(state): State<Shared>, Json(input): Json<Undo>) -> Reply<()> {
    our_message(&state, input.id).await?;
    blocking(&state, move |s| s.redo(input.id, Some(input.version)))
        .await
        .map(Json)
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "lowercase", deny_unknown_fields)]
pub enum DraftRequest {
    List {
        project: i64,
        before: i64,
    },
    Save {
        project: i64,
        body: String,
    },
    Remove {
        project: i64,
        id: String,
    },
    Manage {
        project: i64,
        change: omarchycode::drafts::DraftOp,
    },
}

#[derive(Serialize)]
#[serde(untagged)]
pub enum SavedDrafts {
    List(Vec<omarchycode::drafts::Draft>),
    Managed(omarchycode::drafts::DraftPage),
}

pub async fn drafts(
    State(state): State<Shared>,
    Json(input): Json<DraftRequest>,
) -> Reply<SavedDrafts> {
    blocking(&state, move |store| {
        let project = match input {
            DraftRequest::Manage { project, change } => {
                return store
                    .manage_drafts(project, change)
                    .map(SavedDrafts::Managed);
            }
            DraftRequest::List { project, before } => {
                return store.project_drafts(project, before).map(SavedDrafts::List);
            }
            DraftRequest::Save { project, body } => {
                store.save_draft(project, &body)?;
                project
            }
            DraftRequest::Remove { project, id } => {
                store.remove_draft(project, &id)?;
                project
            }
        };
        store.project_drafts(project, 0).map(SavedDrafts::List)
    })
    .await
    .map(Json)
}
