//! The person's other programs that answer an app: one JSON request on
//! standard input, one JSON answer back. keep comes with the app, and twofa
//! is its own program that is found here when it is there.
use crate::{Error, Result, check};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::Mutex,
    time::{Duration, Instant, SystemTime},
};
use zeroize::Zeroizing;

/// How long a plain request may take.
pub(crate) const SOON: Duration = Duration::from_secs(20);
/// How long one may take that goes through a whole file.
pub(crate) const LONG: Duration = Duration::from_secs(300);
const MAX_ANSWER: u64 = 64 << 20;

/// What each program said to hello, and from which file, so it is asked once.
static MET: Mutex<BTreeMap<PathBuf, (SystemTime, Option<Value>)>> = Mutex::new(BTreeMap::new());

/// The copy that came with this app, beside the program that is running.
fn bundled(name: &str) -> Option<PathBuf> {
    let app = std::env::current_exe().ok()?.canonicalize().ok()?;
    let bin = app
        .parent()?
        .join("../share/omarchycode/integrations/bin")
        .canonicalize()
        .ok()?;
    Some(bin.join(name)).filter(|program| program.is_file())
}

/// Where `name` is: this app's own copy, or the one installed. `variable`, if
/// any, names another copy, or "off".
pub(crate) fn find(name: &str, variable: &str) -> Option<PathBuf> {
    if let Some(set) = std::env::var_os(variable) {
        return (set != "off" && !set.is_empty()).then(|| PathBuf::from(set));
    }
    if let Some(own) = bundled(name) {
        return Some(own);
    }
    let home = std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/bin"));
    let path = std::env::var_os("PATH").unwrap_or_default();
    home.into_iter()
        .chain(std::env::split_paths(&path).take(64))
        .map(|dir| dir.join(name))
        .find(|p| p.is_file())
}

/// Its answer to hello, or none when it does not speak to apps.
pub(crate) fn hello(name: &str, program: &Path) -> Option<Value> {
    let changed = program.metadata().ok()?.modified().ok()?;
    let mut met = MET.lock().ok()?;
    if let Some((when, said)) = met.get(program)
        && *when == changed
    {
        return said.clone();
    }
    let request = Zeroizing::new(json!({"op": "hello"}).to_string());
    let said = exchange(name, program, request, SOON).ok();
    if met.len() >= 32 {
        met.clear();
    }
    met.insert(program.to_owned(), (changed, said.clone()));
    said
}

/// The request with a value under `key`. Only the wiped text ever holds it.
pub(crate) fn sealed(
    request: &Value,
    key: &str,
    value: &Zeroizing<String>,
) -> Result<Zeroizing<String>> {
    check(!value.is_empty(), "Type the password first")?;
    let rest = request.to_string();
    let rest = rest
        .strip_prefix('{')
        .ok_or_else(|| Error::Invalid("Nothing to ask".into()))?;
    let quoted = Zeroizing::new(serde_json::to_string(value.as_str())?);
    // One allocation of the full size, so no shorter copy stays behind.
    let size = [rest.len(), quoted.len(), key.len(), 16]
        .into_iter()
        .fold(0, usize::saturating_add);
    let mut body = Zeroizing::new(String::with_capacity(size));
    for part in ["{\"", key, "\":", quoted.as_str(), ",", rest] {
        body.push_str(part);
    }
    Ok(body)
}

fn read(pipe: Option<impl Read + Send + 'static>) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut text = String::new();
        if let Some(pipe) = pipe {
            let _short = pipe.take(MAX_ANSWER).read_to_string(&mut text);
        }
        text
    })
}

/// One request in, one answer out, within the limit.
pub(crate) fn exchange(
    name: &str,
    program: &Path,
    request: Zeroizing<String>,
    limit: Duration,
) -> Result<Value> {
    let mut child = Command::new(program)
        .arg("app")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| Error::Invalid(format!("{name} did not start: {e}")))?;
    let answer = read(child.stdout.take());
    let mut stdin = child.stdin.take();
    let writer = std::thread::spawn(move || {
        if let Some(pipe) = &mut stdin {
            let _closed = pipe.write_all(request.as_bytes());
        }
    });
    let started = Instant::now();
    let mut pause = Duration::from_millis(1);
    while child.try_wait()?.is_none() {
        if started.elapsed() >= limit {
            let _gone = child.kill();
            let _reaped = child.wait();
            return Err(Error::Invalid(format!("{name} took too long to answer")));
        }
        std::thread::sleep(pause);
        pause = pause.saturating_mul(2).min(Duration::from_millis(20));
    }
    let _written = writer.join();
    let text = answer.join().unwrap_or_default();
    let said: Value = serde_json::from_str(&text).map_err(|_| {
        Error::Invalid(format!("{name} gave no answer. Update it, then try again."))
    })?;
    if let Some(problem) = said.get("error").and_then(Value::as_str) {
        // A vault's state carries a problem along with everything else.
        check(said.get("state").is_some(), &format!("{name}: {problem}"))?;
    }
    Ok(said)
}
