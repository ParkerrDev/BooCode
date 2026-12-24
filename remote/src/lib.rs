mod access;
mod activity;
mod api;
mod cli;
mod clients;
mod computers;
mod desk;
mod phone;
pub use phone::{Door, Phones, door, invite_phone, open_wall, set_door};
pub use tokio::sync::Notify as Nudge;
mod far;
pub use far::{Errand, Far, Heard, Offer, Place, Said, Stand, Unsure, Way, Wish};
mod grants;
#[path = "../home.rs"]
mod home;
mod jobs;
#[path = "../link.rs"]
mod link;
#[path = "../live.rs"]
mod live;
mod pairing;
#[path = "../pocket.rs"]
mod pocket;
pub use live::Review;
pub use pocket::{Choose, Model};
mod qr;
mod receive;
#[path = "../upload.rs"]
mod upload;
#[path = "../visit.rs"]
mod visit;
pub use qr::{Code, check_addresses, invitation, invitation_from, local_name};
mod sync;
mod t3;
pub use t3::{Round, T3Link, both_ways, last_round, link_t3, t3_link, unlink_t3};

use std::sync::Arc;

use axum::{
    Router,
    extract::{DefaultBodyLimit, Request},
    http::StatusCode,
    middleware::{self, Next},
    routing::{get, post},
};
use omarchycode::Store;

pub use access::Access;
pub use cli::{Command, USAGE};
pub use clients::{Client, clients, rename, set_scope, set_uses};
pub use computers::{Computer, add_computer, change_computers, computers, join_computer};
pub use grants::{Standing, devices, offer_links, revoke, standing};
pub use jobs::Jobs;
pub use pairing::{SyncProfile, command, join, sync as sync_file};
pub use sync::links::Channel;
pub use sync::threads::{Away, Elsewhere, elsewhere, forget_elsewhere};
pub use sync::{Conflict, Report, Resolve};

struct Gateway {
    store: Store,
    access: Access,
    jobs: Arc<Jobs>,
}

type Shared = Arc<Gateway>;

fn permitted(routes: Router<Shared>, enabled: bool) -> Router<Shared> {
    if enabled {
        return routes;
    }
    routes.route_layer(middleware::from_fn(|_: Request, _: Next| async {
        StatusCode::FORBIDDEN
    }))
}

fn controls() -> Router<Shared> {
    Router::new()
        .route("/v1/thread", post(api::thread))
        .route("/v1/revision", post(api::revision))
        .route("/v1/prompts", post(api::prompts))
        .route("/v1/undo", post(api::undo))
        .route("/v1/redo", post(api::redo))
        .route("/v1/branches", post(api::branches))
        .route("/v1/stop", post(api::stop))
        .route(
            "/v1/decision",
            post(api::decision).layer(DefaultBodyLimit::max(1024)),
        )
        .route("/v1/rewind", post(api::rewind))
        .route("/v1/organize", post(desk::organize))
        .route("/v1/tasks", post(desk::change_tasks))
        .route("/v1/models", get(desk::models))
        .route("/v1/model", post(desk::choose))
        .route("/v1/pulls", get(desk::pulls))
        .route(home::INTRODUCE, post(computers::introduce))
        .route(home::MEET, post(computers::met))
        .layer(DefaultBodyLimit::max(256 * 1024))
        .route(upload::PATH, post(receive::run))
        .route(
            "/v1/drafts",
            post(api::drafts).layer(DefaultBodyLimit::max(
                6 * omarchycode::MAX_PROMPT_BYTES + 1024,
            )),
        )
        // One UTF-8 byte can occupy six bytes in a JSON string.
        .route(
            "/v1/run",
            post(api::run).layer(DefaultBodyLimit::max(
                6 * omarchycode::MAX_PROMPT_BYTES + 1024,
            )),
        )
        .route(
            "/v1/branch",
            post(api::branch).layer(DefaultBodyLimit::max(
                6 * omarchycode::MAX_REPLY_BYTES + 1024,
            )),
        )
        .route(
            "/v1/edit",
            post(api::edit).layer(DefaultBodyLimit::max(
                6 * omarchycode::MAX_REPLY_BYTES + 1024,
            )),
        )
}

pub fn router(store: Store, access: Access, jobs: Arc<Jobs>) -> Router {
    let shared = Arc::new(Gateway {
        store,
        access,
        jobs,
    });
    Router::new()
        .route(
            link::PAIR,
            post(grants::pair).layer(DefaultBodyLimit::max(1024)),
        )
        .route(link::UNPAIR, post(grants::unpair))
        .route("/v1/workspace", get(api::workspace))
        .route(sync::PULL, get(sync::export))
        .route("/v1/messages/{id}", get(api::messages))
        .route("/v1/history/{id}/{before}", get(api::history))
        .route("/v1/usage/{range}", get(desk::usage))
        .route("/v1/tasks/{id}", get(desk::tasks))
        .merge(permitted(controls(), shared.access.control))
        .merge(permitted(sync::routes(), shared.access.sync))
        .layer(middleware::from_fn_with_state(
            shared.clone(),
            access::authorize,
        ))
        .route(
            "/v2/pairing-check/{scope}/{challenge}",
            get(qr::check_gateway),
        )
        .with_state(shared)
}

#[cfg(test)]
mod tests;
