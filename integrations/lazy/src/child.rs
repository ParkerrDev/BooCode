//! The real server process and the threads that read streams.

use std::io::{BufReader, Read, Write};
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};
use std::sync::mpsc::SyncSender;
use std::thread;
use std::time::Duration;

use crate::config::Config;
use crate::error::Error;
use crate::frame::{Frame, MAX_MESSAGE, read_frame};

/// Read buffer per stream.
const READ_BUFFER: usize = 64 * 1024;
/// Stack for a reader thread: it only shuffles buffers.
const PUMP_STACK: usize = 128 * 1024;
/// How often a waiting shutdown checks the child.
const POLL: Duration = Duration::from_millis(20);

/// Which end a line came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// The agent (the shim's stdin).
    Client,
    /// The real server (its stdout).
    Server,
}

/// What the reader threads report to the router.
#[derive(Debug)]
pub enum Event {
    /// One message line.
    Line(Side, Vec<u8>),
    /// A line over the size limit was dropped.
    TooLong(Side),
    /// The stream ended, with the read error if there was one.
    Eof(Side, Option<String>),
}

/// Reads frames from `source` into the router until the stream ends.
pub fn pump<R: Read>(source: R, events: &SyncSender<Event>, side: Side) {
    let mut reader = BufReader::with_capacity(READ_BUFFER, source);
    // A stream pump runs until its stream ends (the one Rule 2 exception):
    // every pass reads one frame or leaves.
    loop {
        let event = match read_frame(&mut reader, MAX_MESSAGE) {
            Ok(Frame::Line(line)) => Event::Line(side, line),
            Ok(Frame::TooLong) => Event::TooLong(side),
            Ok(Frame::Eof) => Event::Eof(side, None),
            Err(e) => Event::Eof(side, Some(e.to_string())),
        };
        let last = matches!(event, Event::Eof(..));
        if events.send(event).is_err() || last {
            return;
        }
    }
}

/// Starts a thread running [`pump`].
///
/// # Errors
///
/// Returns an error when the thread cannot be created.
pub fn spawn_pump<R: Read + Send + 'static>(
    source: R,
    events: SyncSender<Event>,
    side: Side,
) -> Result<(), Error> {
    let name = match side {
        Side::Client => "mcp-lazy-client",
        Side::Server => "mcp-lazy-server",
    };
    thread::Builder::new()
        .name(name.into())
        .stack_size(PUMP_STACK)
        .spawn(move || pump(source, &events, side))
        .map(drop)
        .map_err(|e| Error::io("start reader thread", e))
}

/// A running real server.
#[derive(Debug)]
pub struct Server {
    child: Child,
    stdin: Option<ChildStdin>,
}

/// Starts the real server with the shim's environment, stdin and stdout
/// piped, stderr passed through.
///
/// # Errors
///
/// Returns [`Error::Spawn`] when the command cannot be run.
pub fn spawn(config: &Config, events: SyncSender<Event>) -> Result<Server, Error> {
    let mut child = Command::new(&config.command)
        .args(&config.args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .map_err(|source| Error::Spawn {
            command: config.command.to_string_lossy().into_owned(),
            source,
        })?;
    let stdin = child.stdin.take();
    let pumped = child
        .stdout
        .take()
        .ok_or_else(|| Error::Cache("no stdout pipe".into()))
        .and_then(|stdout| spawn_pump(stdout, events, Side::Server));
    let mut server = Server { child, stdin };
    if let Err(e) = pumped {
        server.kill();
        return Err(e);
    }
    Ok(server)
}

impl Server {
    /// Writes one message line to the server.
    ///
    /// # Errors
    ///
    /// Returns the write error, or `BrokenPipe` once stdin is closed.
    pub fn send(&mut self, line: &[u8]) -> std::io::Result<()> {
        let stdin = self.stdin.as_mut().ok_or(std::io::ErrorKind::BrokenPipe)?;
        stdin.write_all(line)?;
        stdin.write_all(b"\n")?;
        stdin.flush()
    }

    /// Waits up to `limit` for the server to exit.
    pub fn wait_for(&mut self, limit: Duration) -> Option<ExitStatus> {
        let steps = limit
            .as_millis()
            .checked_div(POLL.as_millis())
            .unwrap_or(0)
            .min(10_000);
        for _ in 0..=steps {
            match self.child.try_wait() {
                Ok(Some(status)) => return Some(status),
                Ok(None) => thread::sleep(POLL),
                Err(_) => return None,
            }
        }
        None
    }

    /// Kills and reaps the server.
    pub fn kill(&mut self) {
        self.stdin = None;
        self.child.kill().ok();
        self.child.wait().ok();
    }

    /// Closes the server's stdin, waits up to `grace` for it to leave, then
    /// kills it.
    pub fn shutdown(mut self, grace: Duration) {
        self.stdin = None;
        if self.wait_for(grace).is_none() {
            self.kill();
        }
    }
}
