//! One browser grant at a time. The host exits on native port closure even
//! when no local client is waiting. Each local call owns a single connection.

use crate::frame::{self, MAX_FROM_BROWSER};
use crate::review::{self, Review};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind};
use std::os::unix::fs::{DirBuilderExt, FileTypeExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(5);
pub const ACTIONS: [&str; 7] = ["snapshot", "up", "down", "top", "bottom", "click", "follow"];

fn validate(action: &str, target: Option<&str>) -> Result<()> {
    ensure!(ACTIONS.contains(&action), "unsupported action");
    if matches!(action, "click" | "follow") {
        let link = target.context("pass a link id from the latest snapshot")?;
        ensure!(
            link.len() == 32 && link.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')),
            "invalid link id"
        );
    } else {
        ensure!(target.is_none(), "this action does not accept a target");
    }
    Ok(())
}

pub fn call(socket: &Path, action: &str, target: Option<&str>) -> Result<Value> {
    response(request(socket, action, target)?)
}

pub fn request(socket: &Path, action: &str, target: Option<&str>) -> Result<UnixStream> {
    validate(action, target)?;
    let mut local =
        UnixStream::connect(socket).context("share a tab from the P3 Code extension first")?;
    local.set_read_timeout(Some(if action == "follow" {
        review::WAIT.saturating_add(TIMEOUT)
    } else {
        Duration::from_secs(7)
    }))?;
    local.set_write_timeout(Some(TIMEOUT))?;
    frame::write_frame(&mut local, &serde_json::to_vec(&(action, target))?)?;
    Ok(local)
}

pub fn response(mut local: UnixStream) -> Result<Value> {
    let bytes = frame::read_frame(&mut local, MAX_FROM_BROWSER)?.context("browser disconnected")?;
    let reply: Value = serde_json::from_slice(&bytes)?;
    if let Some(error) = reply.get("error").and_then(Value::as_str) {
        bail!("browser: {error}")
    }
    reply
        .get("result")
        .cloned()
        .context("missing browser response")
}

fn bind(path: &Path) -> Result<(File, UnixListener)> {
    let parent = path.parent().context("missing socket directory")?;
    fs::DirBuilder::new()
        .mode(0o700)
        .recursive(true)
        .create(parent)?;
    let info = parent.symlink_metadata()?;
    ensure!(
        info.is_dir() && info.permissions().mode().trailing_zeros() >= 6,
        "{} must be a private directory",
        parent.display()
    );
    let guard = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(parent.join("browser.lock"))?;
    guard.try_lock().context("another tab is already shared")?;
    match path.symlink_metadata() {
        Ok(meta) if meta.file_type().is_socket() => fs::remove_file(path)?,
        Ok(_) => bail!("refusing to overwrite {}", path.display()),
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    let listener = UnixListener::bind(path)?;
    Ok((guard, listener))
}

fn relay(
    local: &mut UnixStream,
    id: usize,
    responses: &Receiver<Vec<u8>>,
    review: &Review,
) -> Result<()> {
    local.set_read_timeout(Some(TIMEOUT))?;
    local.set_write_timeout(Some(TIMEOUT))?;
    let bytes = frame::read_frame(local, 128)?.context("client disconnected")?;
    let (action, target): (&str, Option<&str>) = serde_json::from_slice(&bytes)?;
    validate(action, target)?;
    review.available()?;
    let command = json!({"id":id,"action":action,"target":target});
    if action == "follow" {
        return review.begin(local, id, &serde_json::to_vec(&command)?);
    }
    frame::write_frame(&mut io::stdout().lock(), &serde_json::to_vec(&command)?)?;
    // A delayed reply to a timed-out request must never satisfy a later one.
    let deadline = std::time::Instant::now();
    for _ in 0..4 {
        let response = responses.recv_timeout(TIMEOUT.saturating_sub(deadline.elapsed()))?;
        let reply: Value = serde_json::from_slice(&response)?;
        if reply.get("id") == Some(&json!(id)) {
            frame::write_frame(local, &response)?;
            return Ok(());
        }
    }
    bail!("stale browser replies")
}

pub fn host(socket: &Path) -> Result<()> {
    let (_guard, listener) = bind(socket)?;
    let bound = socket.symlink_metadata()?;
    let result = serve(socket, listener);
    if socket
        .symlink_metadata()
        .is_ok_and(|current| current.dev() == bound.dev() && current.ino() == bound.ino())
    {
        fs::remove_file(socket)?;
    }
    result
}

fn serve(socket: &Path, listener: UnixListener) -> Result<()> {
    fs::set_permissions(socket, fs::Permissions::from_mode(0o600))?;
    let ready = json!({"type":"ready","actions":ACTIONS});
    frame::write_frame(&mut io::stdout().lock(), &serde_json::to_vec(&ready)?)?;
    let (tx, rx) = mpsc::sync_channel(4);
    let review = Review::default();
    let requests = review.clone();
    std::thread::Builder::new()
        .name("tab-sharing".into())
        .spawn(move || {
            for (id, stream) in listener.incoming().enumerate().take(1_000_000) {
                let Ok(mut client) = stream else { break };
                if let Err(err) = relay(&mut client, id, &rx, &requests) {
                    let reply = json!({"error":err.to_string()});
                    let _ = frame::write_frame(&mut client, reply.to_string().as_bytes());
                }
            }
            let _ = frame::write_frame(&mut io::stdout().lock(), br#"{"type":"closed"}"#);
        })?;
    let mut native = io::stdin().lock();
    // The browser owns this process lifetime via stdin.
    for _ in 0..1_000_000 {
        let Some(msg) = frame::read_frame(&mut native, MAX_FROM_BROWSER)? else {
            break;
        };
        if !review.deliver(&msg)? {
            tx.try_send(msg)?;
        }
    }
    Ok(())
}
