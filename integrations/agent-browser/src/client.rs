//! Talking to a running host over its socket: one JSON line out, one back.
//! A socket is live when its host answers `host.info`; a socket file that
//! does not answer is left from a host that died.

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};

/// The largest answer read back: a full-page screenshot fits.
pub const MAX_REPLY: u64 = 96 * 1024 * 1024;
const MAX_SOCKETS: usize = 64;

#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    #[error("cannot reach {0}: {1}")]
    Connect(PathBuf, std::io::Error),
    #[error("talking to the browser: {0}")]
    Io(#[from] std::io::Error),
    #[error("the browser's answer is not JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("the browser closed the connection without answering")]
    NoAnswer,
    #[error("no answer from the browser in {0} seconds")]
    Timeout(u64),
}

/// One browser profile with the extension connected.
#[derive(Debug, Clone, PartialEq)]
pub struct Live {
    pub name: String,
    pub socket: PathBuf,
    pub info: Value,
}

/// Sends one command and reads its answer.
///
/// # Errors
/// When the socket cannot be reached, the answer is late, or is not JSON.
pub fn call(socket: &Path, cmd: &str, params: &Value, timeout: Duration) -> Result<Value, ClientError> {
    let mut s = UnixStream::connect(socket).map_err(|e| ClientError::Connect(socket.to_path_buf(), e))?;
    s.set_read_timeout(Some(timeout))?;
    s.set_write_timeout(Some(Duration::from_secs(10)))?;
    let mut line = serde_json::to_vec(&json!({ "id": 1, "cmd": cmd, "params": params }))?;
    line.push(b'\n');
    s.write_all(&line)?;
    let mut reader = BufReader::new(s.take(MAX_REPLY));
    let mut buf = Vec::new();
    match reader.read_until(b'\n', &mut buf) {
        Ok(0) => Err(ClientError::NoAnswer),
        Ok(_) => Ok(serde_json::from_slice(&buf)?),
        Err(e)
            if matches!(
                e.kind(),
                std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
            ) =>
        {
            Err(ClientError::Timeout(timeout.as_secs()))
        }
        Err(e) => Err(ClientError::Io(e)),
    }
}

/// Every socket file in the folder, sorted by name.
#[must_use]
pub fn sockets(dir: &Path) -> Vec<PathBuf> {
    let Ok(rd) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = rd
        .take(1024)
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "sock"))
        .take(MAX_SOCKETS)
        .collect();
    out.sort();
    out
}

/// Asks a socket's host who it is; `None` when nobody answers.
#[must_use]
pub fn probe(socket: &Path) -> Option<Live> {
    let reply = call(socket, "host.info", &json!({}), Duration::from_secs(3)).ok()?;
    let info = reply.get("result")?.clone();
    let name = info.get("name")?.as_str()?.to_owned();
    Some(Live {
        name,
        socket: socket.to_path_buf(),
        info,
    })
}

/// The live profiles, by socket. Sockets nobody answers are left alone here.
#[must_use]
pub fn discover(dir: &Path) -> Vec<Live> {
    sockets(dir).iter().filter_map(|s| probe(s)).collect()
}

#[derive(Debug, PartialEq)]
pub enum Pick<'a> {
    One(&'a Live),
    None,
    Unknown(String),
    Ambiguous(Vec<String>),
}

/// Only an exact name can select a personal or managed profile.
#[must_use]
pub fn pick<'a>(live: &'a [Live], wanted: Option<&str>) -> Pick<'a> {
    let w = wanted.unwrap_or("agents").to_lowercase();
    if live.is_empty() {
        return Pick::None;
    }
    if let Some(l) = live.iter().find(|l| l.name == w) {
        return Pick::One(l);
    }
    if matches!(
        w.as_str(),
        "" | "agents" | "proton-headless" | "brave" | "webapps"
    ) {
        return Pick::Unknown(w);
    }
    let prefix = |n: &str| n.starts_with(w.as_str());
    let part = |n: &str| n.contains(w.as_str());
    for test in [&prefix as &dyn Fn(&str) -> bool, &part] {
        let hits: Vec<&Live> = live
            .iter()
            .filter(|l| {
                !matches!(
                    l.name.as_str(),
                    "brave" | "webapps" | "agents" | "shared" | "proton-headless"
                ) && test(&l.name)
            })
            .collect();
        match hits.as_slice() {
            [one] => return Pick::One(one),
            [] => {}
            _ => return Pick::Ambiguous(hits.iter().map(|l| l.name.clone()).collect()),
        }
    }
    Pick::Unknown(w)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixListener;

    fn live(name: &str) -> Live {
        Live {
            name: name.to_owned(),
            socket: PathBuf::from(format!("/x/{name}.sock")),
            info: json!({}),
        }
    }

    #[test]
    #[expect(clippy::indexing_slicing, reason = "fixed test vectors")]
    fn picking_a_profile() {
        let mut l = vec![live("brave"), live("web.whatsapp.com"), live("app.slack.com")];
        assert_eq!(pick(&l, None), Pick::Unknown("agents".into()));
        assert_eq!(pick(&l, Some("brave")), Pick::One(&l[0]));
        let agents = live("agents");
        l.push(agents.clone());
        assert_eq!(pick(&l, None), Pick::One(&agents));
        assert_eq!(pick(&l, Some("WEB.WHATSAPP.COM")), Pick::One(&l[1]));
        assert_eq!(pick(&l, Some("web")), Pick::One(&l[1]));
        assert_eq!(pick(&l, Some("slack")), Pick::One(&l[2]));
        assert!(matches!(pick(&l, Some(".com")), Pick::Ambiguous(v) if v.len() == 2));
        assert_eq!(pick(&l, Some("nope")), Pick::Unknown("nope".to_owned()));
        assert_eq!(pick(&[], None), Pick::None);
        let two = vec![live("a"), live("b")];
        assert!(matches!(pick(&two, None), Pick::Unknown(_)));
        assert!(matches!(pick(&two[..1], None), Pick::Unknown(_)));
    }

    #[test]
    fn discovery_skips_dead_sockets() -> Result<(), Box<dyn std::error::Error>> {
        let t = tempfile::tempdir()?;
        // A dead socket: bound, then the listener dropped.
        drop(UnixListener::bind(t.path().join("dead.sock"))?);
        fs::write(t.path().join("notes.txt"), "x")?;
        let listener = UnixListener::bind(t.path().join("alive.sock"))?;
        let server = std::thread::spawn(move || -> std::io::Result<()> {
            let (s, _) = listener.accept()?;
            let mut r = BufReader::new(s.try_clone()?);
            let mut line = String::new();
            r.read_line(&mut line)?;
            let mut w = s;
            w.write_all(b"{\"id\":1,\"ok\":true,\"result\":{\"name\":\"alive\"}}\n")?;
            Ok(())
        });
        assert_eq!(sockets(t.path()).len(), 2);
        let found = discover(t.path());
        assert_eq!(found.len(), 1);
        assert_eq!(found.first().map(|l| l.name.as_str()), Some("alive"));
        server.join().map_err(|_| "server thread")??;
        Ok(())
    }
}
