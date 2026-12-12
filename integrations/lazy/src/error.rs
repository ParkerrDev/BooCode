//! The library's error type.

use std::io;

/// Everything that can go wrong in the shim's core.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The command line was not understood.
    #[error("{0}")]
    Usage(String),
    /// A file or stream operation failed.
    #[error("{what}: {source}")]
    Io {
        /// What was being done.
        what: &'static str,
        /// The underlying error.
        #[source]
        source: io::Error,
    },
    /// The real server could not be started.
    #[error("could not start {command}: {source}")]
    Spawn {
        /// The command, without its arguments.
        command: String,
        /// The underlying error.
        #[source]
        source: io::Error,
    },
    /// The cache file is unusable.
    #[error("cache: {0}")]
    Cache(String),
    /// JSON could not be encoded.
    #[error("json: {0}")]
    Json(#[from] serde_json::Error),
}

impl Error {
    /// Wraps an I/O error with a short description of the operation.
    #[must_use]
    pub fn io(what: &'static str, source: io::Error) -> Self {
        Self::Io { what, source }
    }
}
