use anyhow::Result;
use omarchycode::Store;
use omarchycode_remote::{Access, Command, Jobs, Phones, USAGE, command, router, sync_file};
use std::{io::Write, net::Ipv4Addr, sync::Arc};
use tokio::net::TcpListener;

#[tokio::main(worker_threads = 2)]
async fn main() -> Result<()> {
    omarchycode::incidents::watch_panics("gateway");
    let report = match Command::parse(std::env::args_os().skip(1))? {
        Command::Help => {
            writeln!(std::io::stdout(), "{USAGE}")?;
            return Ok(());
        }
        Command::Pair(args) => return command(&args).await,
        Command::Paired(path, policy) => sync_file(&path, policy).await?,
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
    print_report(&report)
}

fn print_report(report: &omarchycode_remote::Report) -> Result<()> {
    if report.incomplete {
        writeln!(
            std::io::stderr(),
            "Reached the prompt limit. Use sync again to continue a two-way transfer."
        )?;
    }
    if report.link_lists > 0 {
        writeln!(
            std::io::stdout(),
            "Synced {} GitHub link lists.",
            report.link_lists
        )?;
    }
    if report.missing_links > 0 {
        writeln!(
            std::io::stderr(),
            "{} GitHub shares are no longer available on the paired device.",
            report.missing_links
        )?;
    }
    if report.legacy {
        writeln!(
            std::io::stderr(),
            "This peer does not support model and display preferences. Those settings stayed local."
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
    // This one is always up, so phones find the computer with no window open.
    let _phones = Phones::start(&store)?;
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
