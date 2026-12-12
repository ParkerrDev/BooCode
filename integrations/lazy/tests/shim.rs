//! End-to-end tests: the mcp-lazy binary in front of the fake server.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const SHIM: &str = env!("CARGO_BIN_EXE_mcp-lazy");
const FAKE: &str = env!("CARGO_BIN_EXE_fake-mcp-server");
const WAIT: Duration = Duration::from_secs(10);
const POLL: Duration = Duration::from_millis(20);
const MAX_MESSAGES: usize = 64;

/// A scratch directory per test.
struct Dir {
    root: PathBuf,
}

impl Dir {
    fn new(name: &str) -> TestResult<Self> {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        std::fs::remove_dir_all(&root).ok();
        std::fs::create_dir_all(&root)?;
        let dir = Self { root };
        dir.set_tools("echo,b,c")?;
        Ok(dir)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    fn set_tools(&self, tools: &str) -> TestResult {
        Ok(std::fs::write(self.path("tools"), tools)?)
    }

    /// How many times the fake server has started.
    fn starts(&self) -> usize {
        std::fs::read_to_string(self.path("mark")).map_or(0, |text| text.lines().count())
    }

    fn last_pid(&self) -> Option<String> {
        let text = std::fs::read_to_string(self.path("mark")).ok()?;
        text.lines()
            .last()?
            .split_whitespace()
            .nth(1)
            .map(str::to_owned)
    }

    fn cache_files(&self) -> Vec<PathBuf> {
        let entries = std::fs::read_dir(self.path("cache"))
            .into_iter()
            .flatten()
            .flatten();
        entries
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "json"))
            .collect()
    }

    fn cache(&self) -> TestResult<Value> {
        let files = self.cache_files();
        let file = files.first().ok_or("no cache file")?;
        Ok(serde_json::from_slice(&std::fs::read(file)?)?)
    }
}

fn wait_until(what: &str, mut done: impl FnMut() -> bool) -> TestResult {
    let start = Instant::now();
    for _ in 0..10_000 {
        if done() {
            return Ok(());
        }
        if start.elapsed() > WAIT {
            break;
        }
        thread::sleep(POLL);
    }
    Err(format!("timed out waiting for {what}").into())
}

/// One mcp-lazy process with a client's view of it.
struct Session {
    child: Child,
    stdin: Option<ChildStdin>,
    lines: Receiver<Value>,
    next: u64,
}

impl Session {
    fn start(dir: &Dir, extra: &[&str]) -> TestResult<Self> {
        let mut command = Command::new(SHIM);
        command
            .args(["--name", "fake", "--cache-dir"])
            .arg(dir.path("cache"))
            .args(["--", FAKE]);
        command.arg("--tools-file").arg(dir.path("tools"));
        command.arg("--mark").arg(dir.path("mark"));
        command.arg("--fail-file").arg(dir.path("fail"));
        command
            .args(extra)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit());
        let mut child = command.spawn()?;
        let lines = lines_of(&mut child)?;
        Ok(Self {
            stdin: child.stdin.take(),
            child,
            lines,
            next: 0,
        })
    }

    fn send(&mut self, message: &Value) -> TestResult {
        let stdin = self.stdin.as_mut().ok_or("stdin closed")?;
        writeln!(stdin, "{message}")?;
        Ok(stdin.flush()?)
    }

    fn recv(&self) -> TestResult<Value> {
        self.lines
            .recv_timeout(WAIT)
            .map_err(|_| "timed out waiting for a message".into())
    }

    /// Sends a request and returns its response, skipping whatever came first.
    fn request(&mut self, method: &str, params: Value) -> TestResult<Value> {
        self.next = self.next.saturating_add(1);
        let id = json!(self.next);
        let mut message = json!({"jsonrpc": "2.0", "id": id, "method": method});
        if let Some(object) = message.as_object_mut() {
            object.insert("params".into(), params);
        }
        self.send(&message)?;
        for _ in 0..MAX_MESSAGES {
            let message = self.recv()?;
            if message.get("id") == Some(&id) && message.get("method").is_none() {
                return Ok(message);
            }
        }
        Err("no response".into())
    }

    fn initialize(&mut self, version: &str) -> TestResult<Value> {
        let params = json!({
            "protocolVersion": version,
            "capabilities": {"sampling": {}},
            "clientInfo": {"name": "test", "version": "0"},
        });
        let response = self.request("initialize", params)?;
        self.send(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}))?;
        Ok(response)
    }

    fn close(mut self) -> TestResult<ExitStatus> {
        self.stdin = None;
        let start = Instant::now();
        for _ in 0..10_000 {
            if let Some(status) = self.child.try_wait()? {
                return Ok(status);
            }
            if start.elapsed() > WAIT {
                break;
            }
            thread::sleep(POLL);
        }
        self.child.kill().ok();
        Err("mcp-lazy did not exit after stdin closed".into())
    }
}

fn result(response: &Value) -> TestResult<&Value> {
    response
        .get("result")
        .ok_or_else(|| format!("not a result: {response}").into())
}

fn error_message(response: &Value) -> TestResult<String> {
    let message = response.pointer("/error/message").and_then(Value::as_str);
    message
        .map(str::to_owned)
        .ok_or_else(|| format!("not an error: {response}").into())
}

fn tool_count(response: &Value) -> TestResult<usize> {
    Ok(result(response)?
        .get("tools")
        .and_then(Value::as_array)
        .ok_or("no tools")?
        .len())
}

/// A cold session that leaves a cache behind.
fn prime(dir: &Dir) -> TestResult {
    let mut session = Session::start(dir, &[])?;
    session.initialize("2025-11-25")?;
    wait_until("the cache file", || !dir.cache_files().is_empty())?;
    session.close()?;
    Ok(())
}

#[test]
fn cold_start_records_the_cache() -> TestResult {
    let dir = Dir::new("cold")?;
    let mut session = Session::start(&dir, &[])?;
    wait_until("the server to start at once", || dir.starts() == 1)?;
    let init = session.initialize("2025-11-25")?;
    assert_eq!(
        result(&init)?.get("protocolVersion"),
        Some(&json!("2025-11-25"))
    );
    let tools = session.request("tools/list", json!({}))?;
    assert_eq!(
        tool_count(&tools)?,
        2,
        "a cold session is a plain pipe, pages and all"
    );
    wait_until("the cache file", || !dir.cache_files().is_empty())?;
    assert!(session.close()?.success());
    let cache = dir.cache()?;
    let cached_tools = cache
        .pointer("/lists/tools~1list/result/tools")
        .and_then(Value::as_array);
    assert_eq!(
        cached_tools.map(Vec::len),
        Some(3),
        "all pages merged: {cache}"
    );
    assert!(
        cache
            .pointer("/lists/tools~1list/result/nextCursor")
            .is_none()
    );
    assert_eq!(
        cache.pointer("/lists/resources~1templates~1list/error/code"),
        Some(&json!(-32601))
    );
    assert_eq!(
        cache.pointer("/initialize/serverInfo/name"),
        Some(&json!("fake"))
    );
    assert_eq!(cache.get("protocol_versions"), Some(&json!(["2025-11-25"])));
    Ok(())
}

#[test]
fn short_cold_session_still_records_the_cache() -> TestResult {
    let dir = Dir::new("short")?;
    let mut session = Session::start(&dir, &[])?;
    session.request("initialize", json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "t", "version": "0"}}))?;
    session.close()?;
    assert_eq!(
        dir.cache_files().len(),
        1,
        "a health check that never sent initialized still leaves a cache"
    );
    Ok(())
}

#[test]
fn pipelined_cold_session_still_records_the_cache() -> TestResult {
    let dir = Dir::new("pipelined")?;
    let mut session = Session::start(&dir, &[])?;
    session.send(&json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "t", "version": "0"}}}))?;
    session.send(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}))?;
    session.close()?;
    assert_eq!(
        dir.cache_files().len(),
        1,
        "initialized sent before the server answered still leaves a cache"
    );
    Ok(())
}

#[test]
fn warm_start_answers_without_a_child() -> TestResult {
    let dir = Dir::new("warm")?;
    prime(&dir)?;
    let mut session = Session::start(&dir, &[])?;
    let init = session.initialize("2025-11-25")?;
    let init = result(&init)?;
    assert_eq!(init.get("protocolVersion"), Some(&json!("2025-11-25")));
    assert_eq!(init.get("instructions"), Some(&json!("a fake server")));
    assert_eq!(
        tool_count(&session.request("tools/list", json!({"cursor": "x"}))?)?,
        3
    );
    assert!(
        result(&session.request("prompts/list", json!({}))?)?
            .get("prompts")
            .is_some()
    );
    assert!(
        result(&session.request("resources/list", json!({}))?)?
            .get("resources")
            .is_some()
    );
    let templates = session.request("resources/templates/list", json!({}))?;
    assert_eq!(templates.pointer("/error/code"), Some(&json!(-32601)));
    assert_eq!(result(&session.request("ping", json!({}))?)?, &json!({}));
    let discover = session.request("server/discover", json!({}))?;
    assert_eq!(discover.pointer("/error/code"), Some(&json!(-32601)));
    thread::sleep(Duration::from_millis(300));
    assert_eq!(dir.starts(), 1, "no server was started");
    assert!(session.close()?.success());

    let mut older = Session::start(&dir, &[])?;
    let init = older.initialize("2024-11-05")?;
    assert_eq!(
        result(&init)?.get("protocolVersion"),
        Some(&json!("2025-11-25")),
        "unknown version: the cached one"
    );
    older.close()?;
    assert_eq!(dir.starts(), 1);
    Ok(())
}

#[test]
fn tools_call_starts_the_server_and_forwards() -> TestResult {
    let dir = Dir::new("call")?;
    prime(&dir)?;
    let mut session = Session::start(&dir, &[])?;
    session.initialize("2025-11-25")?;
    let args = json!({"name": "echo", "arguments": {"text": "hi"}});
    let response = session.request("tools/call", args)?;
    assert_eq!(
        result(&response)?.pointer("/content/0/text"),
        Some(&json!("hi"))
    );
    assert_eq!(dir.starts(), 2);
    let again = session.request(
        "tools/call",
        json!({"name": "echo", "arguments": {"text": "again"}}),
    )?;
    assert_eq!(
        result(&again)?.pointer("/content/0/text"),
        Some(&json!("again"))
    );
    let live_page = session.request("tools/list", json!({}))?;
    assert_eq!(
        tool_count(&live_page)?,
        2,
        "once live, lists come from the server"
    );
    let pid = dir.last_pid().ok_or("no pid")?;
    assert!(session.close()?.success());
    assert!(
        !Path::new("/proc").join(&pid).exists(),
        "the server was ended with the session"
    );
    assert_eq!(dir.starts(), 2);
    Ok(())
}

#[test]
fn server_requests_and_notifications_pass_through() -> TestResult {
    let dir = Dir::new("through")?;
    prime(&dir)?;
    dir.set_tools("echo,b,c,d")?;
    let mut session = Session::start(&dir, &[])?;
    session.initialize("2025-11-25")?;
    assert_eq!(
        tool_count(&session.request("tools/list", json!({}))?)?,
        3,
        "stale but cached"
    );
    let ask = json!({"name": "ask", "_meta": {"progressToken": "p1"}});
    session
        .send(&json!({"jsonrpc": "2.0", "id": "ask-1", "method": "tools/call", "params": ask}))?;
    let mut seen = Vec::new();
    let mut answered = None;
    for _ in 0..MAX_MESSAGES {
        let message = session.recv()?;
        if message.get("method") == Some(&json!("sampling/createMessage")) {
            let reply = json!({"role": "assistant", "content": {"type": "text", "text": "yo"}, "model": "m"});
            session.send(&json!({"jsonrpc": "2.0", "id": message.get("id"), "result": reply}))?;
        }
        if message.get("id") == Some(&json!("ask-1")) {
            answered = Some(message.clone());
        }
        seen.push(message);
        let changed = seen
            .iter()
            .any(|m| m.get("method") == Some(&json!("notifications/tools/list_changed")));
        if answered.is_some() && changed {
            break;
        }
    }
    let methods: Vec<&str> = seen
        .iter()
        .filter_map(|m| m.get("method").and_then(Value::as_str))
        .collect();
    assert!(methods.contains(&"notifications/progress"), "{methods:?}");
    assert!(methods.contains(&"notifications/message"), "{methods:?}");
    assert!(
        methods.contains(&"notifications/tools/list_changed"),
        "{methods:?}"
    );
    let text = answered
        .as_ref()
        .and_then(|a| a.pointer("/result/content/0/text"))
        .and_then(Value::as_str);
    assert!(text.is_some_and(|t| t.contains("yo")), "{answered:?}");
    session.close()?;
    let tools = dir
        .cache()?
        .pointer("/lists/tools~1list/result/tools")
        .and_then(Value::as_array)
        .map(Vec::len);
    assert_eq!(tools, Some(4), "the cache was refreshed");
    Ok(())
}

#[test]
fn a_crash_gives_errors_not_a_hang() -> TestResult {
    let dir = Dir::new("crash")?;
    prime(&dir)?;
    let mut session = Session::start(&dir, &[])?;
    session.initialize("2025-11-25")?;
    let crashed = session.request("tools/call", json!({"name": "crash"}))?;
    let message = error_message(&crashed)?;
    assert!(
        message.contains("'fake'") && message.contains("exit status: 3"),
        "{message}"
    );
    let later = session.request("tools/call", json!({"name": "echo"}))?;
    assert!(error_message(&later)?.contains("'fake'"));
    assert!(session.close()?.success());
    Ok(())
}

#[test]
fn a_server_that_will_not_start_gives_errors() -> TestResult {
    let dir = Dir::new("nostart")?;
    prime(&dir)?;
    std::fs::write(dir.path("fail"), "")?;
    let mut session = Session::start(&dir, &[])?;
    session.initialize("2025-11-25")?;
    assert_eq!(tool_count(&session.request("tools/list", json!({}))?)?, 3);
    let call = session.request("tools/call", json!({"name": "echo"}))?;
    let message = error_message(&call)?;
    assert!(
        message.contains("'fake'") && message.contains("exit status: 1"),
        "{message}"
    );
    session.close()?;

    let missing = Dir::new("missing")?;
    let mut command = Command::new(SHIM);
    command
        .args(["--name", "ghost", "--cache-dir"])
        .arg(missing.path("cache"));
    let mut child = command
        .args(["--", "/nonexistent/server"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let mut ghost = Session {
        stdin: child.stdin.take(),
        lines: lines_of(&mut child)?,
        child,
        next: 0,
    };
    let init = ghost.request("initialize", json!({"protocolVersion": "2025-11-25"}))?;
    let message = error_message(&init)?;
    assert!(
        message.contains("'ghost'") && message.contains("could not start /nonexistent/server"),
        "{message}"
    );
    ghost.close()?;
    Ok(())
}

fn lines_of(child: &mut Child) -> TestResult<Receiver<Value>> {
    let stdout = child.stdout.take().ok_or("no stdout")?;
    let (tx, rx) = channel();
    thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if let Ok(value) = serde_json::from_str::<Value>(&line)
                && tx.send(value).is_err()
            {
                return;
            }
        }
    });
    Ok(rx)
}

#[test]
fn a_changed_command_invalidates_the_cache() -> TestResult {
    let dir = Dir::new("changed")?;
    prime(&dir)?;
    let mut session = Session::start(&dir, &["--extra"])?;
    wait_until("a cold start", || dir.starts() == 2)?;
    session.initialize("2025-11-25")?;
    wait_until("a second cache file", || dir.cache_files().len() == 2)?;
    session.close()?;
    Ok(())
}
