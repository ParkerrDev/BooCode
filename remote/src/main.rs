mod access;
mod api;
mod jobs;
mod sync;

use std::{io::Write, net::Ipv4Addr, sync::Arc};

use anyhow::Result;
use axum::{
    Router,
    extract::DefaultBodyLimit,
    middleware,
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

fn router(store: Store, access: Access, jobs: Arc<Jobs>) -> Router {
    let shared = Arc::new(Gateway {
        store,
        access,
        jobs,
    });
    Router::new()
        .route("/v1/workspace", get(api::workspace))
        .route("/v1/sync", get(api::export))
        .route("/v1/messages/{id}", get(api::messages))
        .route("/v1/thread", post(api::thread))
        .route("/v1/edit", post(api::edit))
        .route("/v1/undo", post(api::undo))
        .route("/v1/run", post(api::run))
        .route("/v1/stop", post(api::stop))
        .layer(DefaultBodyLimit::max(256 * 1024))
        .layer(middleware::from_fn_with_state(
            shared.clone(),
            access::authorize,
        ))
        .with_state(shared)
}

#[tokio::main(worker_threads = 2)]
async fn main() -> Result<()> {
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("pull")) {
        let (count, capped) = sync::pull().await?;
        if capped {
            writeln!(
                std::io::stderr(),
                "Reached the prompt limit. Earlier prompts may be missing."
            )?;
        }
        writeln!(
            std::io::stdout(),
            "Saved settings and imported {count} new prompts."
        )?;
        return Ok(());
    }
    let access = Access::load()?;
    let address = (Ipv4Addr::LOCALHOST, access.port);
    let jobs = Arc::new(Jobs::default());
    let app = router(Store::open()?, access, jobs.clone());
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
