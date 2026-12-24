//! The native messaging host. The browser starts it when the extension
//! connects, and talks to it over stdin and stdout. It opens a unix socket
//! named after the browser profile, and passes each command a client sends
//! on to the extension, and the answer back to that client.
//!
//! One host per profile: the everyday Brave is one, and the Omarchy web
//! apps, which share one Brave profile with a container per site, are the
//! other. Each has its own socket.

use std::collections::HashMap;
use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{Map, Value, json};

use crate::client;
use crate::frame::{self, FrameError, MAX_FROM_BROWSER};
use crate::paths::{self, PathError};

const MAX_CLIENTS: usize = 32;
const MAX_PENDING: usize = 256;
const MAX_REQUEST: u64 = 2 * 1024 * 1024;
const STALE: Duration = Duration::from_mins(15);

#[derive(Debug, thiserror::Error)]
pub enum HostError {
    #[error(transparent)]
    Frame(#[from] FrameError),
    #[error(transparent)]
    Path(#[from] PathError),
    #[error("socket {0}: {1}")]
    Socket(PathBuf, io::Error),
    #[error("every socket name for profile {0} is taken")]
    NoName(String),
    #[error("the extension's first message was not its hello")]
    NoHello,
}

struct Pending {
    client: Arc<Mutex<UnixStream>>,
    client_id: Value,
    since: Instant,
}

struct Shared {
    out: Mutex<Box<dyn Write + Send>>,
    pending: Mutex<HashMap<u64, Pending>>,
    next: AtomicU64,
    clients: AtomicUsize,
    info: Value,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // A thread that panicked while holding the lock cannot leave these maps
    // half written (each change is one insert or remove), so carry on.
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Runs the host until the browser closes stdin.
///
/// # Errors
/// When the extension's hello never comes, or no socket can be opened.
pub fn run(stdin: impl Read, stdout: impl Write + Send + 'static) -> Result<(), HostError> {
    run_in(&paths::socket_dir(), stdin, stdout)
}

/// [`run`], with the socket folder given.
///
/// # Errors
/// As for [`run`].
pub fn run_in(dir: &Path, stdin: impl Read, stdout: impl Write + Send + 'static) -> Result<(), HostError> {
    let mut input = BufReader::new(stdin);
    let hello = frame::read_frame(&mut input, MAX_FROM_BROWSER)?.ok_or(HostError::NoHello)?;
    let hello: Value = serde_json::from_slice(&hello).map_err(|_| HostError::NoHello)?;
    if hello.get("type").and_then(Value::as_str) != Some("hello") {
        return Err(HostError::NoHello);
    }
    let home = paths::home()?;
    let profile = paths::browser_profile(&home).unwrap_or_else(|| PathBuf::from("unknown"));
    let base = paths::profile_name(&profile, &home);
    paths::private_dir(dir)?;
    let (name, listener, socket) = bind(dir, &base, &hello)?;
    let info = json!({
        "name": name,
        "profile": profile,
        "pid": std::process::id(),
        "started": now_secs(),
        "extension": hello.get("version"),
        "instance": hello.get("instance"),
        "user_agent": hello.get("user_agent"),
    });
    let shared = Arc::new(Shared {
        out: Mutex::new(Box::new(stdout)),
        pending: Mutex::new(HashMap::new()),
        next: AtomicU64::new(1),
        clients: AtomicUsize::new(0),
        info,
    });
    let accept = Arc::clone(&shared);
    thread::spawn(move || accept_loop(&listener, &accept));
    let result = read_loop(&mut input, &shared);
    let _ = fs::remove_file(&socket);
    result
}

/// Binds `NAME.sock`, or `NAME-2.sock` and on when a live host of another
/// profile in the same folder holds the name. A dead socket is taken over.
fn bind(dir: &Path, base: &str, hello: &Value) -> Result<(String, UnixListener, PathBuf), HostError> {
    let instance = hello.get("instance");
    for n in 1..=9u8 {
        let name = if n == 1 {
            base.to_owned()
        } else {
            format!("{base}-{n}")
        };
        let path = dir.join(format!("{name}.sock"));
        if path.exists() {
            match client::probe(&path) {
                // The same profile's old host still answering: it is on its
                // way out (its browser port closed), so this one replaces it.
                Some(l) if l.info.get("instance") == instance => {}
                Some(_) => continue,
                None => {}
            }
            let _ = fs::remove_file(&path);
        }
        let listener = UnixListener::bind(&path).map_err(|e| HostError::Socket(path.clone(), e))?;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600))
            .map_err(|e| HostError::Socket(path.clone(), e))?;
        return Ok((name, listener, path));
    }
    Err(HostError::NoName(base.to_owned()))
}

/// Reads the extension's answers and hands each to the client that asked.
/// It ends when the browser closes the pipe: that is the host's whole life.
fn read_loop(input: &mut impl Read, shared: &Shared) -> Result<(), HostError> {
    loop {
        let Some(msg) = frame::read_frame(input, MAX_FROM_BROWSER)? else {
            return Ok(());
        };
        let Ok(Value::Object(mut obj)) = serde_json::from_slice::<Value>(&msg) else {
            continue;
        };
        let Some(id) = obj.get("id").and_then(Value::as_u64) else {
            continue;
        };
        let Some(p) = lock(&shared.pending).remove(&id) else {
            continue;
        };
        obj.insert("id".to_owned(), p.client_id);
        let _ = reply(&p.client, &Value::Object(obj));
    }
}

fn reply(client: &Mutex<UnixStream>, v: &Value) -> io::Result<()> {
    let mut line = serde_json::to_vec(v).map_err(io::Error::other)?;
    line.push(b'\n');
    lock(client).write_all(&line)
}

/// Accepts clients for as long as the host lives; each gets a thread.
fn accept_loop(listener: &UnixListener, shared: &Arc<Shared>) {
    for conn in listener.incoming() {
        let Ok(stream) = conn else { continue };
        if shared.clients.load(Ordering::SeqCst) >= MAX_CLIENTS {
            let _ = reply(
                &Mutex::new(stream),
                &json!({ "ok": false, "error": "too many clients" }),
            );
            continue;
        }
        shared.clients.fetch_add(1, Ordering::SeqCst);
        let s = Arc::clone(shared);
        thread::spawn(move || {
            let _ = serve_client(stream, &s);
            s.clients.fetch_sub(1, Ordering::SeqCst);
        });
    }
}

fn serve_client(stream: UnixStream, shared: &Shared) -> io::Result<()> {
    let writer = Arc::new(Mutex::new(stream.try_clone()?));
    let mut reader = BufReader::new(stream);
    // One client sends a handful of commands; the bound only stops a runaway.
    for _ in 0..100_000 {
        let mut line = Vec::new();
        if (&mut reader).take(MAX_REQUEST).read_until(b'\n', &mut line)? == 0 {
            return Ok(());
        }
        let answer = match serde_json::from_slice::<Value>(&line) {
            Ok(Value::Object(req)) => forward(req, &writer, shared),
            _ => Some(json!({ "ok": false, "error": "not a JSON object" })),
        };
        if let Some(a) = answer {
            reply(&writer, &a)?;
        }
    }
    Ok(())
}

/// Sends a command on to the extension. An answer now means it did not go
/// (or was for the host itself); otherwise the answer comes from `read_loop`.
fn forward(mut req: Map<String, Value>, writer: &Arc<Mutex<UnixStream>>, shared: &Shared) -> Option<Value> {
    let client_id = req.remove("id").unwrap_or(Value::Null);
    let cmd = req.get("cmd").and_then(Value::as_str).unwrap_or("").to_owned();
    if cmd == "host.info" {
        return Some(json!({ "id": client_id, "ok": true, "result": shared.info }));
    }
    if cmd.is_empty() {
        return Some(json!({ "id": client_id, "ok": false, "error": "no cmd" }));
    }
    let id = shared.next.fetch_add(1, Ordering::SeqCst);
    {
        let mut pending = lock(&shared.pending);
        pending.retain(|_, p| p.since.elapsed() < STALE);
        if pending.len() >= MAX_PENDING {
            return Some(
                json!({ "id": client_id, "ok": false, "error": "the browser is busy: too many commands waiting" }),
            );
        }
        pending.insert(
            id,
            Pending {
                client: Arc::clone(writer),
                client_id: client_id.clone(),
                since: Instant::now(),
            },
        );
    }
    let msg = json!({ "id": id, "cmd": cmd, "params": req.remove("params").unwrap_or_else(|| json!({})) });
    let sent = serde_json::to_vec(&msg)
        .map_err(|e| e.to_string())
        .and_then(|bytes| {
            let mut out = lock(&shared.out);
            frame::write_frame(&mut *out, &bytes).map_err(|e| e.to_string())
        });
    match sent {
        Ok(()) => None,
        Err(e) => {
            lock(&shared.pending).remove(&id);
            Some(json!({ "id": client_id, "ok": false, "error": e }))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn send(w: &mut impl Write, v: &Value) -> Result<(), FrameError> {
        frame::write_frame(w, &serde_json::to_vec(v).map_err(io::Error::other)?)
    }

    /// A pretend extension: says hello, then answers each command with its name.
    #[test]
    fn host_round_trip() -> Result<(), Box<dyn std::error::Error>> {
        let t = tempfile::tempdir()?;
        let dir = t.path().join("run");
        let (host_in, mut to_host) = io::pipe()?;
        let (mut from_host, host_out) = io::pipe()?;
        send(
            &mut to_host,
            &json!({ "type": "hello", "version": "9", "instance": "abc" }),
        )?;
        let d = dir.clone();
        let host = thread::spawn(move || run_in(&d, host_in, host_out));
        let mut socket = None;
        for _ in 0..200 {
            socket = client::sockets(&dir).into_iter().next();
            if socket.is_some() {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        let socket = socket.ok_or("no socket")?;
        assert_eq!(fs::metadata(&socket)?.permissions().mode() & 0o777, 0o600);
        let live = client::probe(&socket).ok_or("no info")?;
        assert_eq!(live.info.get("instance"), Some(&json!("abc")));
        let ext = thread::spawn(move || -> Result<(), FrameError> {
            let msg = frame::read_frame(&mut from_host, 1 << 20)?.ok_or(FrameError::Truncated)?;
            let v: Value = serde_json::from_slice(&msg).map_err(io::Error::other)?;
            send(
                &mut to_host,
                &json!({ "id": v.get("id"), "ok": true, "result": v.get("cmd") }),
            )?;
            drop(to_host);
            Ok(())
        });
        let r = client::call(&socket, "tabs", &json!({}), Duration::from_secs(5))?;
        assert_eq!(r.get("result"), Some(&json!("tabs")));
        assert_eq!(r.get("id"), Some(&json!(1)));
        ext.join().map_err(|_| "ext thread")??;
        host.join().map_err(|_| "host thread")??;
        assert!(
            !socket.exists(),
            "the socket goes when the browser closes the pipe"
        );
        Ok(())
    }
}
