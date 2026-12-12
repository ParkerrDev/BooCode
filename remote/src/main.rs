mod access;
mod api;
mod cli;
mod grants;
mod jobs;
#[path = "../link.rs"]
mod link;
mod pairing;
mod sync;

use std::{io::Write, net::Ipv4Addr, sync::Arc};

use anyhow::Result;
use axum::{
    Router,
    extract::{DefaultBodyLimit, Request},
    http::StatusCode,
    middleware::{self, Next},
    routing::{get, post},
};
use omarchycode::Store;
use tokio::net::TcpListener;

use access::Access;
use jobs::Jobs;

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

fn router(store: Store, access: Access, jobs: Arc<Jobs>) -> Router {
    let shared = Arc::new(Gateway {
        store,
        access,
        jobs,
    });
    let controls = Router::new()
        .route("/v1/thread", post(api::thread))
        .route("/v1/revision", post(api::revision))
        .route("/v1/prompts", post(api::prompts))
        .route("/v1/undo", post(api::undo))
        .route("/v1/redo", post(api::redo))
        .route("/v1/branches", post(api::branches))
        .route("/v1/stop", post(api::stop))
        .layer(DefaultBodyLimit::max(256 * 1024))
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
        );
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
        .merge(permitted(controls, shared.access.control))
        .merge(permitted(sync::routes(), shared.access.sync))
        .layer(middleware::from_fn_with_state(
            shared.clone(),
            access::authorize,
        ))
        .with_state(shared)
}

#[tokio::main(worker_threads = 2)]
async fn main() -> Result<()> {
    use cli::Command;
    omarchycode::incidents::watch_panics("gateway");
    let report = match Command::parse(std::env::args_os().skip(1))? {
        Command::Help => {
            writeln!(std::io::stdout(), "{}", cli::USAGE)?;
            return Ok(());
        }
        Command::Pair(args) => return pairing::command(&args).await,
        Command::Paired(path, policy) => pairing::sync(&path, policy).await?,
        Command::Serve(access) => return serve(access).await,
        Command::Pull(peer) => {
            let report = peer.pull(&Store::open()?).await?;
            if report.incomplete {
                writeln!(
                    std::io::stderr(),
                    "Reached the prompt limit. Earlier prompts may be missing."
                )?;
            }
            writeln!(
                std::io::stdout(),
                "Saved settings and imported {} new prompts.",
                report.imported
            )?;
            return Ok(());
        }
        Command::Sync(peer, resolve) => peer.sync(&Store::open()?, resolve).await?,
    };
    if report.incomplete {
        writeln!(
            std::io::stderr(),
            "Reached the prompt limit. Use sync again to continue a two-way transfer."
        )?;
    }
    if report.provider_skipped {
        writeln!(
            std::io::stderr(),
            "Skipped a preferred provider that is unavailable on one computer."
        )?;
    }
    writeln!(
        std::io::stdout(),
        "Saved settings. Imported {} new prompts and exported {}.",
        report.imported,
        report.exported
    )?;
    Ok(())
}

async fn serve(access: Access) -> Result<()> {
    let address = (Ipv4Addr::LOCALHOST, access.port);
    let jobs = Arc::new(Jobs::default());
    let store = Store::open()?;
    store.monitor_actions();
    let app = router(store, access, jobs.clone());
    let listener = TcpListener::bind(address).await?;
    writeln!(std::io::stderr(), "Listening on {}", listener.local_addr()?)?;
    let mut interrupt = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::interrupt())?;
    let mut terminate = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    let shutdown = async move {
        tokio::select! {
            _ = interrupt.recv() => (),
            _ = terminate.recv() => (),
        }
    };
    let result = axum::serve(listener, app)
        .with_graceful_shutdown(shutdown)
        .await;
    jobs.stop_all()?;
    result?;
    Ok(())
}

#[cfg(test)]
mod tests;
