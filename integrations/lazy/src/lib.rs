//! mcp-lazy: a stdio MCP shim that answers a client's startup traffic from a
//! cache and starts the real server only when the client needs it.
//!
//! The library never prints: logs go through the [`Log`] sink the binary
//! hands in, and protocol traffic goes to the writer it hands in.

pub mod cache;
pub mod child;
pub mod config;
pub mod error;
pub mod frame;
pub mod hash;
pub mod lists;
pub mod log;
pub mod msg;
pub mod shim;

use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::mpsc;

pub use crate::cache::Cache;
pub use crate::config::{Cli, Config, USAGE, parse};
pub use crate::error::Error;
pub use crate::log::Log;

/// Events the reader threads may queue before they wait for the router.
const EVENT_QUEUE: usize = 1024;

/// The cache file this process would use: the key hashes the command, its
/// arguments and the executable.
#[must_use]
pub fn cache_path(config: &Config) -> PathBuf {
    let path_var = std::env::var_os("PATH");
    let stamp = config::exe_stamp(&config.command, path_var.as_deref());
    config.cache_file(config.cache_key(stamp))
}

/// Serves one client on `input` and `output` until the client closes
/// `input`.
///
/// # Errors
///
/// Returns an error when the client reader thread cannot be started. Every
/// failure of the real server is reported to the client as JSON-RPC errors
/// instead.
pub fn run<R, W>(config: Config, input: R, output: W, log: Log) -> Result<(), Error>
where
    R: Read + Send + 'static,
    W: Write,
{
    let path = cache_path(&config);
    let cache = Cache::load(&path).unwrap_or_else(|e| {
        log.warn(format_args!(
            "boocode lazy[{}]: ignoring the cache: {e}",
            config.name
        ));
        None
    });
    let (events, inbox) = mpsc::sync_channel(EVENT_QUEUE);
    child::spawn_pump(input, events.clone(), child::Side::Client)?;
    let setup = shim::Setup {
        config,
        cache_path: path,
        cache,
        log,
    };
    shim::Shim::new(setup, output, events).run(&inbox);
    Ok(())
}
