mod access;
mod activity;
mod api;
mod cli;
mod direct;
pub use direct::{Direct, direct_phone};
mod grants;
mod jobs;
#[path = "../link.rs"]
mod link;
#[path = "../live.rs"]
mod live;
mod pairing;
mod qr;
mod receive;
#[path = "../upload.rs"]
mod upload;
pub use qr::{Code, invitation};
mod sync;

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
pub use grants::{devices, offer_links, revoke};
pub use jobs::Jobs;
pub use pairing::{SyncProfile, command, sync as sync_file};
pub use sync::links::Channel;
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
