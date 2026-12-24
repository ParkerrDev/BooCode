//! End to end, against a throwaway headless Brave: its own temporary
//! profile with the built extension loaded and the host manifest in the
//! profile's `NativeMessagingHosts` folder, driven through the MCP server.
//! It never touches the user's own profile, and opens no window.
//!
//! Brave reads user native messaging manifests from its default config
//! folder (`$XDG_CONFIG_HOME/BraveSoftware/Brave-Browser`), not from
//! `--user-data-dir`, so the test points `XDG_CONFIG_HOME` at a temporary
//! folder too and puts the manifest in both places.
//!
//! Needs the extension built (`npm run build` in extension/) and Brave at
//! /opt/brave-bin/brave (or `AGENT_BROWSER_TEST_BROWSER`). Run with:
//!   cargo test --test live -- --ignored --nocapture
//! With `AGENT_BROWSER_TEST_HEADED=1` Brave gets a window instead (start it
//! on an agent desk), and downloads, which headless Brave always cancels,
//! must reach the disk.

#![expect(
    clippy::expect_used,
    clippy::panic,
    clippy::print_stderr,
    clippy::needless_pass_by_value,
    clippy::manual_assert,
    reason = "a test: failing loudly is its job"
)]

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

const EXE: &str = env!("CARGO_BIN_EXE_agent-browser");

const PAGE: &str = r#"<!doctype html>
<html><head><title>agent-browser test</title></head>
<body>
  <h1>Test page</h1>
  <label for="name">Name</label> <input id="name" type="text">
  <label for="pw">Password</label> <input id="pw" type="password">
  <button id="go">Go</button>
  <p id="out"></p>
  <select id="color"><option value="r">Red</option><option value="g">Green</option></select>
  <label><input id="agree" type="checkbox"> Agree</label>
  <button id="ask" onclick="document.getElementById('answer').textContent = String(confirm('Sure?'))">Ask</button>
  <p id="answer"></p>
  <script>
    document.getElementById('go').addEventListener('click', async (e) => {
      const v = document.getElementById('name').value;
      const r = await fetch('/api?name=' + encodeURIComponent(v));
      const j = await r.json();
      document.getElementById('out').textContent = 'Hello ' + j.name + (e.isTrusted ? ' (trusted)' : '');
      console.log('clicked', j.name);
    });
    document.addEventListener('keydown', (e) => { if (e.key === 'k' && e.ctrlKey) document.title = 'ctrl-k'; });
    console.warn('page ready');
  </script>
</body></html>"#;

const TWO: &str = r#"<!doctype html>
<html><head><title>page two</title></head>
<body>
  <a href="/">home</a> <a href="/file.txt">the file</a>
  <div id="hov" onmouseover="this.textContent='hovered'">hover me</div>
  <div id="dbl" ondblclick="this.textContent='double'">double me</div>
  <div id="src" style="width:40px;height:40px;background:#c00">drag</div>
  <div id="dst" style="width:80px;height:80px;background:#0c0">drop</div>
  <p id="dragout"></p>
  <input id="up" type="file" onchange="document.getElementById('upout').textContent = this.files[0].name">
  <p id="upout"></p>
  <iframe id="fr" src="/frame"></iframe>
  <div style="height:3000px"></div><p id="bottom">bottom</p>
  <script>
    localStorage.setItem('lk', 'lv'); sessionStorage.setItem('sk', 'sv');
    document.cookie = 'c1=cookieval';
    let down = false;
    document.getElementById('src').addEventListener('mousedown', () => { down = true; });
    document.addEventListener('mouseup', (e) => {
      const r = document.getElementById('dst').getBoundingClientRect();
      if (down && e.clientX >= r.left && e.clientX <= r.right && e.clientY >= r.top && e.clientY <= r.bottom) {
        document.getElementById('dragout').textContent = 'dropped';
      }
      down = false;
    });
    console.error('two loaded');
  </script>
</body></html>"#;

/// Serves the pages, /api, /headers, /frame and /file.txt until told to stop.
fn serve(stop: Arc<AtomicBool>) -> (u16, thread::JoinHandle<()>) {
    let l = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = l.local_addr().expect("addr").port();
    l.set_nonblocking(true).expect("nonblocking");
    let h = thread::spawn(move || {
        for _ in 0..600_000 {
            if stop.load(Ordering::SeqCst) {
                return;
            }
            let Ok((mut s, _)) = l.accept() else {
                thread::sleep(Duration::from_millis(5));
                continue;
            };
            let _ = s.set_nonblocking(false);
            let mut reader = BufReader::new(&s);
            let mut req = String::new();
            let _ = reader.read_line(&mut req);
            let mut seen = String::new();
            for _ in 0..100 {
                let mut h = String::new();
                if reader.read_line(&mut h).unwrap_or(0) == 0 || h.trim().is_empty() {
                    break;
                }
                if h.to_lowercase().starts_with("x-agent-test:") {
                    h.trim().clone_into(&mut seen);
                }
            }
            let path = req.split_whitespace().nth(1).unwrap_or("/").to_owned();
            let mut extra = String::new();
            let (ctype, body) = if path == "/headers" {
                ("text/plain", format!("seen [{seen}]"))
            } else if path == "/two" {
                ("text/html", TWO.to_owned())
            } else if path == "/frame" {
                ("text/html", "<p>inside the frame</p>".to_owned())
            } else if path == "/file.txt" {
                "Content-Disposition: attachment; filename=\"got.txt\"\r\n".clone_into(&mut extra);
                ("text/plain", "downloaded body".to_owned())
            } else if path.starts_with("/api") {
                let name = path.split("name=").nth(1).unwrap_or("").to_owned();
                ("application/json", format!("{{\"name\":\"{name}\"}}"))
            } else if path == "/" {
                ("text/html", PAGE.to_owned())
            } else {
                ("text/plain", String::new())
            };
            let _ = write!(
                s,
                "HTTP/1.1 200 OK\r\nContent-Type: {ctype}\r\n{extra}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    (port, h)
}

struct Mcp {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    next: u64,
}

impl Mcp {
    fn start(run: &Path, state: &Path) -> Self {
        let mut child = Command::new(EXE)
            .arg("mcp")
            .env("XDG_RUNTIME_DIR", run.parent().expect("parent"))
            .env("XDG_STATE_HOME", state)
            .env("HOME", state.parent().expect("tmp").join("home"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("mcp");
        let input = child.stdin.take().expect("stdin");
        let output = BufReader::new(child.stdout.take().expect("stdout"));
        Self {
            child,
            input,
            output,
            next: 1,
        }
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        let id = self.next;
        self.next = self.next.saturating_add(1);
        let msg = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        writeln!(self.input, "{msg}").expect("write");
        let mut line = String::new();
        self.output.read_line(&mut line).expect("read");
        let v: Value = serde_json::from_str(&line).expect("json");
        assert_eq!(v.get("id"), Some(&json!(id)));
        v
    }

    /// Calls a tool; the text of its result, and whether it held an image.
    fn call(&mut self, tool: &str, mut args: Value) -> (String, bool) {
        // This scenario intentionally exercises debugger-only operations.
        if tool != "browsers"
            && let Some(obj) = args.as_object_mut()
        {
            obj.insert("browser".into(), json!("fixture"));
        }
        let v = self.request("tools/call", json!({ "name": tool, "arguments": args }));
        let content = v
            .pointer("/result/content")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let text: Vec<String> = content
            .iter()
            .filter_map(|c| c.get("text").and_then(Value::as_str).map(str::to_owned))
            .collect();
        let image = content.iter().any(|c| {
            c.get("type") == Some(&json!("image"))
                && c.get("data")
                    .and_then(Value::as_str)
                    .is_some_and(|d| d.len() > 100)
        });
        let text = text.join("\n");
        if v.pointer("/result/isError") == Some(&json!(true)) {
            panic!("{tool} failed: {text}");
        }
        eprintln!(
            "{tool}: {}",
            text.chars().take(300).collect::<String>().replace('\n', " | ")
        );
        (text, image)
    }
}

fn find_ref(snapshot: &str, role: &str, name: &str) -> String {
    let needle = format!("{role} \"{name}\" [ref=");
    let line = snapshot
        .lines()
        .find(|l| l.contains(&needle))
        .unwrap_or_else(|| panic!("no {role} {name} in:\n{snapshot}"));
    let (_, rest) = line.split_once("[ref=").expect("ref");
    rest.split(']').next().expect("end").to_owned()
}

fn browser_path() -> Option<PathBuf> {
    let p = std::env::var_os("AGENT_BROWSER_TEST_BROWSER")
        .map_or_else(|| PathBuf::from("/opt/brave-bin/brave"), PathBuf::from);
    p.exists().then_some(p)
}

/// `AGENT_BROWSER_TEST_HEADED=1` runs Brave with a window, on the display the
/// test was started on: start it on an agent desk, never the user's screen.
fn headed() -> bool {
    std::env::var_os("AGENT_BROWSER_TEST_HEADED").is_some_and(|v| v == "1")
}

fn start_brave(brave: &Path, profile: &Path, ext: &Path, run: &Path, config: &Path) -> Child {
    let mut cmd = Command::new(brave);
    if headed() {
        cmd.arg("--ozone-platform=wayland");
    } else {
        cmd.arg("--headless=new")
            .env_remove("WAYLAND_DISPLAY")
            .env_remove("DISPLAY");
    }
    cmd.args([
        "--no-first-run",
        "--no-default-browser-check",
        "--disable-gpu",
        "--disable-features=DisableLoadExtensionCommandLineSwitch",
    ])
    .arg(format!("--user-data-dir={}", profile.display()))
    .arg(format!("--load-extension={}", ext.display()))
    .arg("--window-size=1280,900")
    .arg("about:blank")
    .env("XDG_RUNTIME_DIR", run.parent().expect("parent"))
    .env("XDG_CONFIG_HOME", config)
    .env("HOME", config.parent().expect("tmp").join("home"))
    .stdout(Stdio::null())
    .stderr(Stdio::null())
    .process_group(0)
    .spawn()
    .expect("brave")
}

fn wait_socket(run: &Path) {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(40) {
        if agent_browser::client::discover(run).len() == 1 {
            return;
        }
        thread::sleep(Duration::from_millis(200));
    }
    panic!(
        "the extension never connected to its host (no socket in {})",
        run.display()
    );
}

fn stop_brave(mut b: Child) {
    let _ = Command::new("kill")
        .args(["-TERM", &format!("-{}", b.id())])
        .status();
    thread::sleep(Duration::from_millis(500));
    let _ = Command::new("kill")
        .args(["-KILL", &format!("-{}", b.id())])
        .status();
    let _ = b.wait();
}

#[test]
#[ignore = "starts a headless Brave: cargo test --test live -- --ignored"]
fn drives_a_headless_brave() {
    let Some(brave) = browser_path() else {
        eprintln!("no Brave: skipped");
        return;
    };
    let ext = Path::new(env!("CARGO_MANIFEST_DIR")).join("extension/dist");
    assert!(ext.join("manifest.json").exists(), "build the extension first");
    let t = tempfile::tempdir().expect("tmp");
    let profile = t.path().join("home/.local/share/bravesync-plus/profiles/fixture");
    let run = t.path().join("xdg/agent-browser");
    let state = t.path().join("state");
    let config = t.path().join("config");
    fs::create_dir_all(t.path().join("home/Downloads")).expect("downloads");
    let manifest = agent_browser::install::host_manifest(Path::new(EXE)).to_string();
    for dir in [
        profile.join("NativeMessagingHosts"),
        config.join("BraveSoftware/Brave-Browser/NativeMessagingHosts"),
    ] {
        fs::create_dir_all(&dir).expect("mkdir");
        fs::write(dir.join("dev.agent_browser.host.json"), &manifest).expect("manifest");
    }
    let stop = Arc::new(AtomicBool::new(false));
    let (port, server) = serve(Arc::clone(&stop));
    let b = start_brave(&brave, &profile, &ext, &run, &config);
    // Brave is stopped whatever happens, so a failure leaves nothing running.
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        wait_socket(&run);
        let mut m = Mcp::start(&run, &state);
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            scenario(&mut m, port, t.path());
        }));
        let _ = m.child.kill();
        let _ = m.child.wait();
        if let Err(e) = r {
            std::panic::resume_unwind(e);
        }
    }));
    stop_brave(b);
    stop.store(true, Ordering::SeqCst);
    let _ = server.join();
    let audit = fs::read_to_string(state.join("agent-browser/audit.log")).unwrap_or_default();
    if let Err(e) = result {
        std::panic::resume_unwind(e);
    }
    assert!(audit.lines().count() >= 15, "every call is in the audit log");
    assert!(!audit.contains("s3cret"), "password text is kept out of the log");
    assert!(audit.contains("\"tool\":\"click\""));
}

fn scenario(m: &mut Mcp, port: u16, tmp: &Path) {
    let init = m.request("initialize", json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "0" } }));
    assert!(init.pointer("/result/instructions").is_some());
    let (b, _) = m.call("browsers", json!({}));
    assert!(b.contains("\"extension\""), "{b}");
    assert!(
        b.contains("\"name\": \"fixture\""),
        "named from --user-data-dir: {b}"
    );
    let url = format!("http://127.0.0.1:{port}/");
    m.call("tab_open", json!({ "url": url, "capture": true }));
    m.call("wait_for", json!({ "selector": "#go", "timeout_ms": 15000 }));
    let (snap, _) = m.call("snapshot", json!({}));
    let name = find_ref(&snap, "textbox", "Name");
    let go = find_ref(&snap, "button", "Go");
    m.call("type", json!({ "ref": name, "text": "Ann" }));
    m.call("type", json!({ "selector": "#pw", "text": "s3cret" }));
    m.call("click", json!({ "ref": go }));
    m.call("wait_for", json!({ "text": "Hello Ann", "timeout_ms": 10000 }));
    let (out, _) = m.call(
        "evaluate",
        json!({ "expression": "document.querySelector('#out').textContent" }),
    );
    assert!(
        out.contains("Hello Ann (trusted)"),
        "the click was a trusted event: {out}"
    );
    acting(m);
    quiet_and_marked(m);
    isolated_input(m, port);
    reading(m, tmp);
    second_page(m, port, tmp);
    tabs_and_downloads(m, port, tmp);
}

/// The debugger leaves an idle tab, page scripts run without it, the tab
/// shows the agent's frame, and the tab the agent opened is in its group.
fn quiet_and_marked(m: &mut Mcp) {
    thread::sleep(Duration::from_secs(10));
    let (tabs, _) = m.call("tabs", json!({}));
    assert!(
        !tabs.contains("\"debugging\": true"),
        "idle tabs are left: {tabs}"
    );
    assert!(
        tabs.contains("\"grouped\": true"),
        "the agent's tab is grouped: {tabs}"
    );
    let (out, _) = m.call(
        "batch",
        json!({ "steps": [
            { "tool": "evaluate", "args": { "expression": "document.title" } },
            { "tool": "evaluate", "args": { "expression": "!!document.getElementById('agent-browser-frame')" } },
            { "tool": "tabs", "args": {} }
        ] }),
    );
    assert!(out.contains("step 3: tabs: ok"), "{out}");
    assert!(out.contains("\"value\": true"), "the frame shows: {out}");
    assert!(
        !out.contains("\"debugging\": true"),
        "evaluate needs no debugger: {out}"
    );
}

fn isolated_input(m: &mut Mcp, port: u16) {
    let (before, _) = m.call("snapshot", json!({}));
    let original_tab = before
        .lines()
        .next()
        .and_then(|line| serde_json::from_str::<Value>(line).ok())
        .and_then(|v| v.pointer("/tab/id").and_then(Value::as_u64))
        .expect("tab id");
    let (opened, _) = m.call(
        "window_open",
        json!({ "focused": false, "url": format!("http://127.0.0.1:{port}/") }),
    );
    let window = serde_json::from_str::<Value>(&opened).expect("window info");
    let id = window.get("window").and_then(Value::as_u64).expect("window id");
    m.call("wait_for", json!({ "selector": "#name", "timeout_ms": 15000 }));
    m.call("type", json!({ "selector": "#name", "text": "isolated" }));
    let (value, _) = m.call(
        "evaluate",
        json!({ "expression": "document.querySelector('#name').value" }),
    );
    assert!(value.contains("isolated"), "{value}");
    let (original_value, _) = m.call(
        "evaluate",
        json!({ "tab": original_tab, "expression": "document.querySelector('#name').value" }),
    );
    assert!(!original_value.contains("isolated"), "{original_value}");
    m.call("window_close", json!({ "window": id }));
    m.call("tab_activate", json!({ "tab": original_tab }));
    m.call("snapshot", json!({ "tab": original_tab }));
}

fn second_page(m: &mut Mcp, port: u16, tmp: &Path) {
    let (mark, _) = m.call("mark", json!({}));
    let since: u64 = serde_json::from_str::<Value>(&mark)
        .ok()
        .and_then(|v| v.get("console").and_then(Value::as_u64))
        .unwrap_or_else(|| panic!("mark: {mark}"));
    m.call(
        "navigate",
        json!({ "url": format!("http://127.0.0.1:{port}/two") }),
    );
    m.call("wait_for", json!({ "selector": "#fr", "timeout_ms": 10000 }));
    let (console, _) = m.call("console", json!({ "since": since }));
    assert!(
        console.contains("two loaded") && !console.contains("page ready"),
        "{console}"
    );
    let (links, _) = m.call("links", json!({}));
    assert!(links.contains("/file.txt"), "{links}");
    let (html, _) = m.call("html", json!({ "selector": "#hov" }));
    assert!(html.contains("hover me"), "{html}");
    let (frames, _) = m.call("frames", json!({}));
    assert!(frames.contains("/frame"), "{frames}");
    let (cookies, _) = m.call("cookies", json!({}));
    assert!(
        cookies.contains("c1") && !cookies.contains("cookieval"),
        "values only on request: {cookies}"
    );
    let (cookies, _) = m.call("cookies", json!({ "values": true }));
    assert!(cookies.contains("cookieval"), "{cookies}");
    let (storage, _) = m.call("storage", json!({}));
    assert!(storage.contains("lv") && storage.contains("sv"), "{storage}");
    m.call("hover", json!({ "selector": "#hov" }));
    m.call("click", json!({ "selector": "#dbl", "double": true }));
    m.call(
        "drag",
        json!({ "from": { "selector": "#src" }, "to": { "selector": "#dst" } }),
    );
    let file = tmp.join("upload-me.txt");
    fs::write(&file, "x").expect("upload file");
    let (chooser, _) = m.call("click", json!({ "selector": "#up" }));
    assert!(
        chooser.contains("fileChooser") && chooser.contains("true"),
        "{chooser}"
    );
    m.call("upload", json!({ "files": [file.to_string_lossy()] }));
    let (state, _) = m.call("evaluate", json!({ "expression": "new Promise(r => setTimeout(() => r(['hov','dbl','dragout','upout'].map(i => document.getElementById(i).textContent)), 100))" }));
    for want in ["hovered", "double", "dropped", "upload-me.txt"] {
        assert!(state.contains(want), "{want} in {state}");
    }
    m.call("scroll", json!({ "selector": "#bottom" }));
    let (y, _) = m.call("evaluate", json!({ "expression": "window.scrollY > 1000" }));
    assert!(y.contains("true"), "{y}");
    navigation(m, port);
}

fn navigation(m: &mut Mcp, port: u16) {
    m.call("back", json!({}));
    let (t, _) = m.call("evaluate", json!({ "expression": "location.pathname" }));
    assert!(t.contains("\"/\""), "back: {t}");
    m.call("forward", json!({}));
    m.call("reload", json!({}));
    let (t, _) = m.call("evaluate", json!({ "expression": "location.pathname" }));
    assert!(t.contains("/two"), "forward and reload: {t}");
    m.call("set_headers", json!({ "headers": { "X-Agent-Test": "yes" } }));
    m.call(
        "navigate",
        json!({ "url": format!("http://127.0.0.1:{port}/headers") }),
    );
    let (seen, _) = m.call("text", json!({}));
    assert!(
        seen.contains("x-agent-test: yes") || seen.contains("X-Agent-Test: yes"),
        "{seen}"
    );
    let (net, _) = m.call("network", json!({ "filter": "/headers" }));
    let id = serde_json::from_str::<Value>(net.trim_start_matches(|c| c != '{'))
        .ok()
        .and_then(|v| {
            v.pointer("/entries/0/requestId")
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .unwrap_or_else(|| panic!("no request id in {net}"));
    let (body, _) = m.call("network_body", json!({ "request_id": id }));
    assert!(body.contains("seen ["), "{body}");
    m.call("emulate", json!({ "width": 400, "height": 700 }));
    let (w, _) = m.call("evaluate", json!({ "expression": "window.innerWidth" }));
    assert!(w.contains("400"), "{w}");
    m.call("emulate", json!({ "reset": true }));
}

fn tabs_and_downloads(m: &mut Mcp, port: u16, tmp: &Path) {
    let (opened, _) = m.call("tab_open", json!({ "url": "about:blank", "background": true }));
    let tab = serde_json::from_str::<Value>(&opened)
        .ok()
        .and_then(|v| v.pointer("/tab/id").and_then(Value::as_u64))
        .unwrap_or_else(|| panic!("tab id: {opened}"));
    let rejected = m.request(
        "tools/call",
        json!({ "name": "press", "arguments": { "browser":"fixture", "tab": tab, "keys": "a" } }),
    );
    assert_eq!(
        rejected.pointer("/result/isError"),
        Some(&json!(true)),
        "{rejected}"
    );
    assert!(
        rejected.to_string().contains("target tab is inactive"),
        "{rejected}"
    );
    m.call("tab_move", json!({ "tab": tab, "index": 0 }));
    m.call("tab_activate", json!({ "tab": tab }));
    let (wins, _) = m.call("windows", json!({}));
    assert!(wins.contains("\"tabs\""), "{wins}");
    m.call("tab_close", json!({ "tab": tab }));
    let (tabs, _) = m.call("tabs", json!({}));
    assert!(!tabs.contains(&format!("\"id\": {tab},")), "closed: {tabs}");
    let (d, _) = m.call(
        "download",
        json!({ "url": format!("http://127.0.0.1:{port}/file.txt") }),
    );
    let id = serde_json::from_str::<Value>(&d)
        .ok()
        .and_then(|v| v.get("id").and_then(Value::as_u64))
        .unwrap_or_else(|| panic!("download id: {d}"));
    let (done, _) = m.call("download_wait", json!({ "id": id, "timeout_ms": 15000 }));
    let (list, _) = m.call("downloads", json!({}));
    assert!(list.contains("/file.txt"), "{list}");
    if !headed() {
        // Headless Brave cancels every download, and an extension cannot
        // change that: only the round trip is checked here.
        assert!(
            done.contains("USER_CANCELED") || done.contains("complete"),
            "{done}"
        );
        return;
    }
    assert!(done.contains("complete"), "{done}");
    let got = tmp.join("home/Downloads/got.txt");
    assert_eq!(
        fs::read_to_string(&got).unwrap_or_default(),
        "downloaded body",
        "{done}"
    );
}

fn acting(m: &mut Mcp) {
    m.call("fill", json!({ "selector": "#name", "value": "Bea" }));
    let (v, _) = m.call(
        "evaluate",
        json!({ "expression": "document.querySelector('#name').value" }),
    );
    assert!(v.contains("\"Bea\""), "{v}");
    m.call("select", json!({ "selector": "#color", "labels": ["Green"] }));
    m.call("check", json!({ "selector": "#agree" }));
    let (state, _) = m.call("evaluate", json!({ "expression": "[document.querySelector('#color').value, document.querySelector('#agree').checked]" }));
    assert!(state.contains("\"g\"") && state.contains("true"), "{state}");
    m.call("press", json!({ "keys": "Control+k" }));
    let (title, _) = m.call("evaluate", json!({ "expression": "document.title" }));
    assert!(title.contains("ctrl-k"), "{title}");
    let (clicked, _) = m.call("click", json!({ "selector": "#ask" }));
    assert!(
        clicked.contains("Sure?"),
        "the click reports the dialog: {clicked}"
    );
    m.call("dialog", json!({ "action": "accept" }));
    m.call(
        "wait_for",
        json!({ "text": "true", "selector": "#answer", "state": "visible", "timeout_ms": 5000 }),
    );
}

fn reading(m: &mut Mcp, tmp: &Path) {
    let (shot, image) = m.call("screenshot", json!({}));
    assert!(image, "screenshot returns an image: {shot}");
    let (_, full) = m.call(
        "screenshot",
        json!({ "full_page": true, "format": "jpeg", "max_side": 800 }),
    );
    assert!(full);
    let (_, el) = m.call("screenshot", json!({ "selector": "#go" }));
    assert!(el);
    let (console, _) = m.call("console", json!({}));
    assert!(
        console.contains("clicked Ann") && console.contains("page ready"),
        "{console}"
    );
    let (net, _) = m.call("network", json!({ "filter": "/api" }));
    assert!(
        net.contains("/api?name=Ann") && net.contains("\"status\": 200"),
        "{net}"
    );
    let (text, _) = m.call("text", json!({}));
    assert!(text.contains("Test page"));
    let (forms, _) = m.call("forms", json!({}));
    assert!(
        forms.contains("\"filled\": true") && !forms.contains("s3cret"),
        "password values are never read: {forms}"
    );
    let pdf = tmp.join("page.pdf");
    m.call("pdf", json!({ "path": pdf.to_string_lossy() }));
    let mut head = [0u8; 4];
    fs::File::open(&pdf)
        .and_then(|mut f| f.read_exact(&mut head))
        .expect("pdf written");
    assert_eq!(&head, b"%PDF");
    let (tabs, _) = m.call("tabs", json!({}));
    assert!(tabs.contains("127.0.0.1"), "{tabs}");
    let (cdp, _) = m.call(
        "cdp",
        json!({ "method": "Runtime.evaluate", "params": { "expression": "1+2", "returnByValue": true } }),
    );
    assert!(cdp.contains('3'));
}
