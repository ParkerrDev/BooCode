//! The router: answers from the cache while it can, starts the real server
//! when it must, and pipes both ways after that.

use std::collections::{HashMap, VecDeque};
use std::io::Write;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::cache::{Cache, LIST_METHODS, changed_notice};
use crate::child::{self, Event, Server, Side};
use crate::config::Config;
use crate::lists::{Collector, Step};
use crate::log::Log;
use crate::msg::{self, Kind, METHOD_NOT_FOUND, PARSE_ERROR, SERVER_ERROR};

/// Most client messages held while the server starts.
const QUEUE_MAX: usize = 1024;
/// Most client requests tracked for error replies if the server dies.
const INFLIGHT_MAX: usize = 4096;
/// How long the server gets to answer the shim's `initialize`.
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(60);
/// How long the server gets to answer the shim's list calls.
const LISTS_TIMEOUT: Duration = Duration::from_secs(15);
/// How long a server whose stdin was closed gets to leave.
const SHUTDOWN_GRACE: Duration = Duration::from_secs(2);
/// How long to wait for an exit status after the server's stdout closes.
const EXIT_WAIT: Duration = Duration::from_millis(500);
/// Most events handled while finishing the cache after the client left.
const SETTLE_EVENTS: usize = 100_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// Answering from the cache, no server.
    Lazy,
    /// Server started, waiting for its `initialize` answer.
    Starting,
    /// Piping both ways.
    Live,
    /// The server failed; requests get errors.
    Dead,
}

#[derive(Debug, Clone, Copy)]
enum Purpose {
    Handshake,
    List(usize),
}

#[derive(Debug)]
struct Incoming {
    raw: Vec<u8>,
    /// Set for requests only.
    id: Option<Value>,
    method: String,
    task: bool,
}

#[derive(Debug)]
struct Pending {
    id: Value,
    method: String,
    at: Instant,
}

enum Wait {
    Event(Event),
    Timeout,
    Closed,
}

/// What a session starts from.
#[derive(Debug)]
pub struct Setup {
    /// The command line.
    pub config: Config,
    /// The cache file for this command.
    pub cache_path: PathBuf,
    /// The cache read from it, if any.
    pub cache: Option<Cache>,
    /// Where logs go.
    pub log: Log,
}

/// One client session.
#[derive(Debug)]
pub struct Shim<W: Write> {
    config: Config,
    cache_path: PathBuf,
    out: W,
    log: Log,
    events: SyncSender<Event>,
    /// What the client was served from, then the latest saved cache.
    cache: Option<Cache>,
    /// The cache being recorded from the live server.
    fresh: Option<Cache>,
    warm: bool,
    phase: Phase,
    dead: String,
    server: Option<Server>,
    client_init: Option<Value>,
    told_version: Option<String>,
    init_id: Option<String>,
    sent_initialized: bool,
    queue: VecDeque<Incoming>,
    inflight: HashMap<String, Pending>,
    internal: HashMap<String, Purpose>,
    next_id: u64,
    lists: Option<Collector>,
    handshake_by: Option<Instant>,
    lists_by: Option<Instant>,
    born: Instant,
    started: Instant,
    stopping: bool,
}

fn incoming(raw: Vec<u8>, parsed: Option<&Value>) -> Incoming {
    let (id, method) = match parsed.map(msg::classify) {
        Some(Kind::Request { id, method }) => (Some(id), method),
        Some(Kind::Notification { method }) => (None, method),
        Some(Kind::Response { .. }) => (None, "response".to_owned()),
        Some(Kind::Other) | None => (None, "other".to_owned()),
    };
    let task = parsed
        .and_then(|m| m.pointer("/params/task"))
        .is_some_and(Value::is_object);
    Incoming {
        raw,
        id,
        method,
        task,
    }
}

impl<W: Write> Shim<W> {
    /// A session served from the setup's cache when there is one.
    pub fn new(setup: Setup, out: W, events: SyncSender<Event>) -> Self {
        let Setup {
            config,
            cache_path,
            cache,
            log,
        } = setup;
        let warm = cache.is_some();
        Self {
            config,
            cache_path,
            out,
            log,
            events,
            cache,
            fresh: None,
            warm,
            phase: Phase::Lazy,
            dead: String::new(),
            server: None,
            client_init: None,
            told_version: None,
            init_id: None,
            sent_initialized: false,
            queue: VecDeque::new(),
            inflight: HashMap::new(),
            internal: HashMap::new(),
            next_id: 0,
            lists: None,
            handshake_by: None,
            lists_by: None,
            born: Instant::now(),
            started: Instant::now(),
            stopping: false,
        }
    }

    /// Runs until the client closes stdin, then finishes the cache and stops the server.
    pub fn run(mut self, events: &Receiver<Event>) {
        let mode = if self.warm {
            "warm: answering from cache"
        } else {
            "cold: no cache, starting the server"
        };
        self.log
            .info(format_args!("mcp-lazy[{}]: {mode}", self.config.name));
        if !self.warm {
            self.start_server();
        }
        // The session loop: it ends when the client closes stdin or stdout
        // (a server loop, the Rule 2 exception). Every pass handles one event.
        while !self.stopping {
            match self.wait(events) {
                Wait::Event(event) => self.on_event(event),
                Wait::Timeout => self.on_timeout(),
                Wait::Closed => break,
            }
        }
        self.settle(events);
        if let Some(server) = self.server.take() {
            server.shutdown(SHUTDOWN_GRACE);
        }
        let ms = self.born.elapsed().as_millis();
        self.log.info(format_args!(
            "mcp-lazy[{}]: session ended after {ms} ms",
            self.config.name
        ));
    }

    fn wait(&self, events: &Receiver<Event>) -> Wait {
        let deadline = match (self.handshake_by, self.lists_by) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        let Some(deadline) = deadline else {
            return events.recv().map_or(Wait::Closed, Wait::Event);
        };
        match events.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(event) => Wait::Event(event),
            Err(RecvTimeoutError::Timeout) => Wait::Timeout,
            Err(RecvTimeoutError::Disconnected) => Wait::Closed,
        }
    }

    fn on_event(&mut self, event: Event) {
        match event {
            Event::Line(Side::Client, raw) => self.on_client_line(raw),
            Event::Line(Side::Server, raw) => self.on_server_line(&raw),
            Event::TooLong(Side::Client) => {
                self.log.warn(format_args!(
                    "mcp-lazy[{}]: dropped a client message over 64 MiB",
                    self.config.name
                ));
                self.write_value(&msg::error(
                    &Value::Null,
                    PARSE_ERROR,
                    "message larger than 64 MiB",
                    None,
                ));
            }
            Event::TooLong(Side::Server) => {
                self.log.warn(format_args!(
                    "mcp-lazy[{}]: dropped a server message over 64 MiB",
                    self.config.name
                ));
            }
            Event::Eof(Side::Client, _) => {
                self.log.info(format_args!(
                    "mcp-lazy[{}]: client closed stdin",
                    self.config.name
                ));
                self.stopping = true;
            }
            Event::Eof(Side::Server, why) => {
                self.server_gone(why.map(|e| format!("reading its output failed: {e}")));
            }
        }
    }

    fn on_timeout(&mut self) {
        let now = Instant::now();
        if self.handshake_by.is_some_and(|by| by <= now) {
            self.handshake_by = None;
            let secs = HANDSHAKE_TIMEOUT.as_secs();
            self.fail(format!("it did not answer initialize within {secs} s"));
        }
        if self.lists_by.is_some_and(|by| by <= now) {
            self.log.warn(format_args!(
                "mcp-lazy[{}]: list calls timed out, caching what came",
                self.config.name
            ));
            self.finish_lists();
        }
    }

    /// After the client left: let a recording in progress finish, so short
    /// sessions (health checks) still leave a cache behind.
    fn settle(&mut self, events: &Receiver<Event>) {
        if self.phase == Phase::Live && self.fresh.is_some() && !self.sent_initialized {
            self.sent_initialized = true;
            self.send_value(&msg::notification("notifications/initialized"));
            self.begin_lists();
        }
        for _ in 0..SETTLE_EVENTS {
            let recording = self.lists.is_some();
            // `initialize` still unanswered: its answer starts the recording.
            let answering = self.init_id.is_some() && self.phase != Phase::Dead;
            if !recording && !answering {
                return;
            }
            if !recording && self.lists_by.is_none() {
                self.lists_by = Instant::now().checked_add(LISTS_TIMEOUT);
            }
            match self.wait(events) {
                Wait::Event(Event::Line(Side::Server, raw)) => self.on_server_line(&raw),
                Wait::Event(Event::Eof(Side::Server, why)) => {
                    self.server_gone(why.map(|e| format!("reading its output failed: {e}")));
                }
                Wait::Event(_) => {}
                Wait::Timeout if self.lists.is_none() => return,
                Wait::Timeout => self.on_timeout(),
                Wait::Closed => return,
            }
        }
    }
}

// Client to server.
impl<W: Write> Shim<W> {
    fn on_client_line(&mut self, raw: Vec<u8>) {
        if raw.iter().all(u8::is_ascii_whitespace) {
            return;
        }
        let parsed: Option<Value> = serde_json::from_slice(&raw).ok();
        match self.phase {
            Phase::Lazy => self.lazy(raw, parsed),
            Phase::Starting => self.starting(raw, parsed.as_ref()),
            Phase::Live => self.live(incoming(raw, parsed.as_ref()), parsed.as_ref()),
            Phase::Dead => {
                if let Some(id) = incoming(raw, parsed.as_ref()).id {
                    self.refuse(&id);
                }
            }
        }
    }

    fn lazy(&mut self, raw: Vec<u8>, parsed: Option<Value>) {
        let Some(message) = parsed else {
            self.write_value(&msg::error(&Value::Null, PARSE_ERROR, "Parse error", None));
            return;
        };
        let item = incoming(raw, Some(&message));
        if item.id.is_some() {
            self.lazy_request(item, &message);
        } else if msg::classify(&message) == Kind::Other {
            self.wake(item);
        } else {
            self.log.info(format_args!(
                "mcp-lazy[{}]: {} absorbed",
                self.config.name, item.method
            ));
        }
    }

    fn lazy_request(&mut self, item: Incoming, message: &Value) {
        let answer = match item.method.as_str() {
            "initialize" => Some(Ok(self.lazy_initialize(message))),
            "ping" => Some(Ok(json!({}))),
            // A server that answers initialize is a legacy-era server: say so
            // to a modern client's probe, so it falls back to initialize.
            "server/discover" => Some(Err(
                json!({"code": METHOD_NOT_FOUND, "message": "Method not found"}),
            )),
            method => self
                .cache
                .as_ref()
                .and_then(|cache| cache.list_answer(method)),
        };
        let Some(id) = item.id.clone() else { return };
        match answer {
            Some(Ok(result)) => {
                self.log.info(format_args!(
                    "mcp-lazy[{}]: {} answered from cache",
                    self.config.name, item.method
                ));
                self.write_value(&msg::result(&id, result));
            }
            Some(Err(error)) => self.write_value(&msg::error_object(&id, error)),
            None => self.wake(item),
        }
    }

    fn lazy_initialize(&mut self, message: &Value) -> Value {
        let mut params = message.get("params").cloned().unwrap_or_else(|| json!({}));
        let requested = params.get("protocolVersion").and_then(Value::as_str);
        let result = self
            .cache
            .as_ref()
            .map(|c| c.initialize_result(requested))
            .unwrap_or_default();
        self.told_version = result
            .get("protocolVersion")
            .and_then(Value::as_str)
            .map(str::to_owned);
        // The server will later be asked for the version the client accepted.
        if let (Some(version), Some(object)) = (&self.told_version, params.as_object_mut()) {
            object.insert("protocolVersion".into(), version.clone().into());
        }
        self.client_init = Some(params);
        result
    }

    fn wake(&mut self, item: Incoming) {
        self.log.info(format_args!(
            "mcp-lazy[{}]: {} needs the server, starting it",
            self.config.name, item.method
        ));
        self.start_server();
        match self.phase {
            Phase::Starting => self.enqueue(item),
            Phase::Live | Phase::Dead => self.forward(item),
            Phase::Lazy => {}
        }
    }

    // No client request has reached the child during its handshake. A
    // cancellation can remove the request even when the queue is full.
    fn starting(&mut self, raw: Vec<u8>, parsed: Option<&Value>) {
        let item = incoming(raw, parsed);
        if item.id.is_some() || item.method != "notifications/cancelled" {
            self.enqueue(item);
            return;
        }
        let Some(id) = parsed
            .and_then(|m| m.pointer("/params/requestId"))
            .filter(|v| v.is_string() || v.is_i64() || v.is_u64())
        else {
            return;
        };
        // Task requests use tasks/cancel and initialize cannot be cancelled.
        if let Some(index) = self.queue.iter().take(QUEUE_MAX).position(|queued| {
            queued.id.as_ref() == Some(id) && !queued.task && queued.method != "initialize"
        }) {
            self.queue.remove(index);
        }
    }

    fn enqueue(&mut self, item: Incoming) {
        if self.queue.len() < QUEUE_MAX {
            self.queue.push_back(item);
            return;
        }
        if let Some(id) = item.id {
            let text = format!(
                "mcp-lazy: too many requests while server '{}' starts",
                self.config.name
            );
            self.write_value(&msg::error(&id, SERVER_ERROR, &text, None));
        }
    }

    fn live(&mut self, item: Incoming, parsed: Option<&Value>) {
        if item.id.is_some() && item.method == "initialize" && !self.warm {
            self.init_id = item.id.as_ref().map(msg::id_key);
            self.client_init = parsed.and_then(|m| m.get("params")).cloned();
        }
        if item.id.is_none() && item.method == "notifications/initialized" {
            if self.sent_initialized {
                return;
            }
            self.sent_initialized = true;
            self.forward(item);
            self.begin_lists();
            return;
        }
        self.forward(item);
    }

    fn forward(&mut self, item: Incoming) {
        if self.phase == Phase::Dead {
            if let Some(id) = item.id {
                self.refuse(&id);
            }
            return;
        }
        if let Some(id) = item.id {
            self.log.info(format_args!(
                "mcp-lazy[{}]: {} -> server",
                self.config.name, item.method
            ));
            if self.inflight.len() < INFLIGHT_MAX {
                let pending = Pending {
                    id: id.clone(),
                    method: item.method,
                    at: Instant::now(),
                };
                self.inflight.insert(msg::id_key(&id), pending);
            }
        }
        self.send_raw(&item.raw);
    }
}

// Server to client, and the shim's own calls.
impl<W: Write> Shim<W> {
    fn start_server(&mut self) {
        let began = Instant::now();
        let server = match child::spawn(&self.config, self.events.clone()) {
            Ok(server) => server,
            Err(e) => return self.fail(e.to_string()),
        };
        self.server = Some(server);
        self.started = began;
        let params = if self.warm {
            self.client_init.clone()
        } else {
            None
        };
        let Some(params) = params else {
            self.phase = Phase::Live;
            return;
        };
        self.phase = Phase::Starting;
        self.handshake_by = began.checked_add(HANDSHAKE_TIMEOUT);
        let id = self.internal_id(Purpose::Handshake);
        self.send_value(&msg::request(&id, "initialize", params));
    }

    fn internal_id(&mut self, purpose: Purpose) -> String {
        self.next_id = self.next_id.saturating_add(1);
        let id = format!("mcp-lazy-{}", self.next_id);
        self.internal
            .insert(msg::id_key(&Value::String(id.clone())), purpose);
        id
    }

    fn on_server_line(&mut self, raw: &[u8]) {
        let parsed: Option<Value> = serde_json::from_slice(raw).ok();
        match parsed.as_ref().map(msg::classify) {
            Some(Kind::Response { id }) => {
                let key = msg::id_key(&id);
                if let (Some(purpose), Some(message)) = (self.internal.remove(&key), &parsed) {
                    return self.on_internal(purpose, message);
                }
                if let Some(done) = self.inflight.remove(&key) {
                    let ms = done.at.elapsed().as_millis();
                    self.log.info(format_args!(
                        "mcp-lazy[{}]: {} answered in {ms} ms",
                        self.config.name, done.method
                    ));
                }
                if self.init_id.as_deref() == Some(key.as_str()) {
                    self.init_id = None;
                    self.record(parsed.as_ref());
                    // A client that sent `initialized` before this answer
                    // came (pipelined) has not started the recording yet.
                    if self.sent_initialized {
                        self.begin_lists();
                    }
                }
            }
            Some(Kind::Request { method, .. } | Kind::Notification { method }) => {
                self.log.info(format_args!(
                    "mcp-lazy[{}]: {method} <- server",
                    self.config.name
                ));
            }
            Some(Kind::Other) | None => {}
        }
        if self.phase != Phase::Dead {
            self.write_raw(raw);
        }
    }

    /// Takes the server's `initialize` answer as the start of a fresh cache.
    fn record(&mut self, response: Option<&Value>) {
        let Some(result) = response
            .and_then(|r| r.get("result"))
            .filter(|r| r.is_object())
        else {
            return;
        };
        let mut fresh = Cache::new(result.clone());
        let params = self.client_init.as_ref();
        let requested = params
            .and_then(|p| p.get("protocolVersion"))
            .and_then(Value::as_str);
        let earlier = self
            .cache
            .as_ref()
            .map(|c| c.versions.clone())
            .unwrap_or_default();
        fresh.note_version(requested, &earlier);
        self.fresh = Some(fresh);
    }

    fn on_internal(&mut self, purpose: Purpose, message: &Value) {
        match purpose {
            Purpose::Handshake => self.on_handshake(message),
            Purpose::List(index) => {
                let step = self
                    .lists
                    .as_mut()
                    .map(|lists| lists.on_response(index, message));
                match step {
                    Some(Step::Page(cursor)) => self.ask_list(index, Some(cursor)),
                    Some(Step::Done) if self.lists.as_ref().is_some_and(Collector::is_complete) => {
                        self.finish_lists();
                    }
                    Some(Step::Done) | None => {}
                }
            }
        }
    }

    fn on_handshake(&mut self, response: &Value) {
        self.handshake_by = None;
        if let Some(error) = response.get("error") {
            let text = error
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("no message");
            return self.fail(format!("it refused initialize: {text}"));
        }
        self.record(Some(response));
        let answered = self
            .fresh
            .as_ref()
            .and_then(Cache::version)
            .map(str::to_owned);
        if answered != self.told_version {
            let (told, got) = (
                self.told_version.as_deref().unwrap_or("?"),
                answered.as_deref().unwrap_or("?"),
            );
            self.log.warn(format_args!(
                "mcp-lazy[{}]: client was told {told}, server chose {got}",
                self.config.name
            ));
        }
        let ms = self.started.elapsed().as_millis();
        self.log.info(format_args!(
            "mcp-lazy[{}]: server ready in {ms} ms",
            self.config.name
        ));
        self.sent_initialized = true;
        self.send_value(&msg::notification("notifications/initialized"));
        if self.phase == Phase::Dead {
            return;
        }
        self.phase = Phase::Live;
        // Through `live`, so a queued `initialized` is not sent a second time.
        for _ in 0..QUEUE_MAX {
            let Some(item) = self.queue.pop_front() else {
                break;
            };
            self.live(item, None);
        }
        self.begin_lists();
    }

    fn begin_lists(&mut self) {
        if self.fresh.is_none() || self.lists.is_some() || self.phase != Phase::Live {
            return;
        }
        self.lists = Some(Collector::default());
        self.lists_by = Instant::now().checked_add(LISTS_TIMEOUT);
        for index in 0..LIST_METHODS.len() {
            self.ask_list(index, None);
        }
    }

    fn ask_list(&mut self, index: usize, cursor: Option<String>) {
        let Some(method) = LIST_METHODS.get(index) else {
            return;
        };
        let params = cursor.map_or_else(|| json!({}), |cursor| json!({ "cursor": cursor }));
        let id = self.internal_id(Purpose::List(index));
        self.send_value(&msg::request(&id, method, params));
    }

    fn finish_lists(&mut self) {
        self.lists_by = None;
        let (Some(lists), Some(mut fresh)) = (self.lists.take(), self.fresh.take()) else {
            return;
        };
        fresh.lists = lists.into_lists();
        if let Some(old) = &self.cache {
            for (method, entry) in &old.lists {
                fresh
                    .lists
                    .entry(method.clone())
                    .or_insert_with(|| entry.clone());
            }
        }
        match fresh.save(&self.cache_path, &self.config.name) {
            Ok(()) => self.log.info(format_args!(
                "mcp-lazy[{}]: cache written",
                self.config.name
            )),
            Err(e) => self.log.warn(format_args!(
                "mcp-lazy[{}]: cache not written: {e}",
                self.config.name
            )),
        }
        if self.warm {
            self.announce_changes(&fresh);
        }
        self.cache = Some(fresh);
    }

    /// Tells the client which cached lists turned out stale.
    fn announce_changes(&mut self, fresh: &Cache) {
        let Some(old) = self.cache.take() else { return };
        for method in LIST_METHODS {
            let Some((capability, notice)) = changed_notice(method) else {
                continue;
            };
            let changed = fresh
                .lists
                .get(method)
                .is_some_and(|new| old.lists.get(method) != Some(new));
            if changed && old.allows_list_changed(capability) {
                self.log.info(format_args!(
                    "mcp-lazy[{}]: {method} changed, sending {notice}",
                    self.config.name
                ));
                self.write_value(&msg::notification(notice));
            }
        }
    }

    fn server_gone(&mut self, why: Option<String>) {
        let status = self
            .server
            .as_mut()
            .and_then(|server| server.wait_for(EXIT_WAIT));
        let cause = match (status, why) {
            (Some(status), _) => format!("it exited ({status})"),
            (None, Some(error)) => error,
            (None, None) => "it closed its output".to_owned(),
        };
        self.fail(cause);
    }

    /// Marks the server dead and answers every waiting request with an error.
    fn fail(&mut self, cause: String) {
        if self.phase == Phase::Dead {
            return;
        }
        self.log.warn(format_args!(
            "mcp-lazy[{}]: server unavailable: {cause}",
            self.config.name
        ));
        if let Some(mut server) = self.server.take() {
            server.kill();
        }
        self.phase = Phase::Dead;
        self.dead = cause;
        self.internal.clear();
        self.lists = None;
        self.handshake_by = None;
        self.lists_by = None;
        let mut ids: Vec<Value> = self.queue.drain(..).filter_map(|item| item.id).collect();
        ids.extend(self.inflight.drain().map(|(_, pending)| pending.id));
        for id in ids {
            self.refuse(&id);
        }
    }

    fn refuse(&mut self, id: &Value) {
        let name = &self.config.name;
        let text = format!("mcp-lazy: server '{name}' is unavailable: {}", self.dead);
        let data = json!({ "server": name, "cause": self.dead });
        let reply = msg::error(id, SERVER_ERROR, &text, Some(data));
        self.write_value(&reply);
    }

    fn send_value(&mut self, message: &Value) {
        match serde_json::to_vec(message) {
            Ok(raw) => self.send_raw(&raw),
            Err(e) => self.fail(format!("could not encode a message: {e}")),
        }
    }

    fn send_raw(&mut self, raw: &[u8]) {
        let Some(server) = self.server.as_mut() else {
            return;
        };
        if let Err(e) = server.send(raw) {
            self.server_gone(Some(format!("writing to it failed: {e}")));
        }
    }

    fn write_value(&mut self, message: &Value) {
        match serde_json::to_vec(message) {
            Ok(raw) => self.write_raw(&raw),
            Err(e) => self.log.warn(format_args!(
                "mcp-lazy[{}]: could not encode a reply: {e}",
                self.config.name
            )),
        }
    }

    fn write_raw(&mut self, raw: &[u8]) {
        let written = self
            .out
            .write_all(raw)
            .and_then(|()| self.out.write_all(b"\n"))
            .and_then(|()| self.out.flush());
        if written.is_err() {
            self.stopping = true;
        }
    }
}
