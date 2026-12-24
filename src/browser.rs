//! A site shown inside the app, drawn by the browser this computer already
//! has. Chromium runs without a window and with a profile of its own, sends
//! a picture of every change and takes the pointer and the keys. Nothing is
//! read out of a page: what comes back is its pictures, its address, the
//! shape of the pointer and the text the person copies.
use crate::{Error, Result, check, companion};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs::File,
    io::{BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        mpsc::{Receiver, SyncSender, sync_channel},
    },
    time::Duration,
};

/// The largest message a page may send, a picture of a large screen included.
const MOST: u64 = 48 << 20;
/// Messages that may wait for the browser before new ones are dropped.
const QUEUE: usize = 1024;
/// How many windows can each show sites at once.
const PROFILES: u8 = 8;
const PROGRAMS: [&str; 7] = [
    "chromium",
    "google-chrome-stable",
    "google-chrome",
    "brave",
    "brave-browser",
    "microsoft-edge-stable",
    "chromium-browser",
];
const APPS: [&str; 4] = [
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    "/Applications/Chromium.app/Contents/MacOS/Chromium",
    "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser",
    "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
];
/// The name of the shape the pointer has over a point of the page.
const POINTER: &str = "(()=>{const e=document.elementFromPoint(X,Y);if(!e)return'default';\
const c=getComputedStyle(e).cursor.split(',').pop().trim();if(c!=='auto')return c;\
const r=document.caretRangeFromPoint(X,Y);return r&&r.startContainer.nodeType===3&&\
e.contains(r.startContainer)&&getComputedStyle(e).userSelect!=='none'?'text':'default'})()";

/// The browser to draw with. `OMARCHYCODE_WEB` names another one, or "off".
#[must_use]
pub fn program() -> Option<PathBuf> {
    if std::env::var_os("OMARCHYCODE_WEB").is_some() {
        return companion::find("chromium", "OMARCHYCODE_WEB");
    }
    let found = PROGRAMS.iter().find_map(|name| companion::find(name, ""));
    found.or_else(|| APPS.iter().map(PathBuf::from).find(|p| p.is_file()))
}

/// How large a page is, in its own pixels, and whether it is dark.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Look {
    pub width: u32,
    pub height: u32,
    pub dark: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods {
    pub alt: bool,
    pub ctrl: bool,
    pub shift: bool,
}

impl Mods {
    fn bits(self) -> u8 {
        u8::from(self.alt) | u8::from(self.ctrl) << 1 | u8::from(self.shift) << 3
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Down,
    /// Moved while held.
    Held,
    Up,
}

/// What a page has to say. The number is the tab it comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// The page as it looks now, as a JPEG.
    Frame(u8, Vec<u8>),
    Address(u8, String),
    Loading(u8, bool),
    /// Whether there is a page to go back and forward to.
    Trail(u8, bool, bool),
    /// The CSS name of the pointer's shape.
    Pointer(String),
    /// Text the person copied.
    Copied(String),
    /// A link that wants a window of its own.
    Outside(String),
    /// The browser is gone, with what it was that went wrong.
    Gone(String),
}

/// What an answer is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ask {
    Target(u8),
    Session(u8),
    Trail(u8),
    Pointer,
    Copy,
}

#[derive(Default)]
struct Tab {
    target: String,
    session: String,
    /// What is said before the page is there.
    waiting: Vec<(&'static str, Value)>,
    /// The entries of its history and which one is shown.
    trail: (Vec<i64>, usize),
    last: u64,
}

#[derive(Default)]
struct State {
    next: u64,
    asks: BTreeMap<u64, Ask>,
    tabs: BTreeMap<u8, Tab>,
    /// Windows a page opened, until their address is known.
    opened: Vec<String>,
}

struct Shared {
    out: SyncSender<Vec<u8>>,
    state: Mutex<State>,
}

pub struct Browser {
    shared: Arc<Shared>,
    child: Child,
    /// Held while this profile is in use.
    _lock: File,
}

fn hash(bytes: &[u8]) -> u64 {
    let (first, _) = blake3::hash(bytes)
        .as_bytes()
        .split_first_chunk::<8>()
        .map_or(([0; 8], [].as_slice()), |(a, b)| (*a, b));
    u64::from_le_bytes(first)
}

/// Whether an address may be opened: a site, not a file or a script.
#[must_use]
pub fn is_site(url: &str) -> bool {
    url.len() <= 4096 && (url.starts_with("https://") || url.starts_with("http://"))
}

/// A profile no other window is using.
fn profile(root: &Path) -> Result<(PathBuf, File)> {
    for n in 0..PROFILES {
        let dir = root.join(format!("web-{n}"));
        std::fs::create_dir_all(&dir)?;
        let lock = File::create(dir.join("in-use"))?;
        if lock.try_lock().is_ok() {
            return Ok((dir, lock));
        }
    }
    Err(Error::Invalid(
        "Too many windows are showing sites. Close one first.".into(),
    ))
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn say(&self, method: &str, params: &Value, session: &str, ask: Option<Ask>) {
        let id = {
            let mut state = self.state();
            state.next = state.next.saturating_add(1);
            let id = state.next;
            if let Some(ask) = ask {
                state.asks.insert(id, ask);
            }
            id
        };
        let mut message = json!({"id": id, "method": method, "params": params});
        if !session.is_empty()
            && let Some(fields) = message.as_object_mut()
        {
            fields.insert("sessionId".into(), session.into());
        }
        let mut line = message.to_string().into_bytes();
        line.push(0);
        // A browser that stopped listening is noticed by the reader.
        self.out.try_send(line).ok();
    }

    /// Says something to a page, or keeps it until the page is there.
    fn tell(&self, tab: u8, method: &'static str, params: Value) {
        let session = {
            let mut state = self.state();
            let Some(tab) = state.tabs.get_mut(&tab) else {
                return;
            };
            if tab.session.is_empty() {
                if tab.waiting.len() < 64 {
                    tab.waiting.push((method, params));
                }
                return;
            }
            tab.session.clone()
        };
        self.say(method, &params, &session, None);
    }

    fn ask(&self, tab: u8, method: &str, params: &Value, ask: Ask) {
        let session = self.state().tabs.get(&tab).map(|t| t.session.clone());
        if let Some(session) = session.filter(|s| !s.is_empty()) {
            self.say(method, params, &session, Some(ask));
        }
    }

    fn tab_of(&self, message: &Value) -> Option<u8> {
        let session = message.get("sessionId")?.as_str()?;
        let state = self.state();
        let found = state.tabs.iter().find(|(_, t)| t.session == session);
        found.map(|(n, _)| *n)
    }

    /// Takes one message in and says what the app should know of it.
    fn receive(&self, message: &Value) -> Option<Event> {
        if let Some(id) = message.get("id").and_then(Value::as_u64) {
            let ask = self.state().asks.remove(&id)?;
            return self.answer(ask, message.get("result")?);
        }
        let params = message.get("params")?;
        let text = |name: &str| params.get(name).and_then(Value::as_str);
        match message.get("method")?.as_str()? {
            "Target.targetCreated" => self.opened(params.get("targetInfo")?),
            "Target.targetInfoChanged" => self.outside(params.get("targetInfo")?),
            "Page.screencastFrame" => {
                let tab = self.tab_of(message)?;
                let number = params.get("sessionId")?.clone();
                self.tell(tab, "Page.screencastFrameAck", json!({"sessionId": number}));
                self.frame(tab, text("data")?)
            }
            "Page.frameNavigated" => {
                let frame = params.get("frame")?;
                if frame.get("parentId").is_some() {
                    return None;
                }
                self.moved(self.tab_of(message)?, frame.get("url")?.as_str()?)
            }
            "Page.navigatedWithinDocument" => self.moved(self.tab_of(message)?, text("url")?),
            "Page.frameStartedLoading" => Some(Event::Loading(self.tab_of(message)?, true)),
            "Page.loadEventFired" | "Page.frameStoppedLoading" => {
                Some(Event::Loading(self.tab_of(message)?, false))
            }
            "Inspector.targetCrashed" => {
                let tab = self.tab_of(message)?;
                self.tell(tab, "Page.reload", json!({}));
                Some(Event::Loading(tab, true))
            }
            _ => None,
        }
    }

    fn answer(&self, ask: Ask, result: &Value) -> Option<Event> {
        let value = || {
            let value = result.pointer("/result/value")?.as_str()?;
            Some(value.chars().take(1 << 20).collect::<String>())
        };
        match ask {
            Ask::Target(tab) => {
                let target = result.get("targetId")?.as_str()?.to_owned();
                let params = json!({"targetId": target, "flatten": true});
                self.state().tabs.get_mut(&tab)?.target = target;
                self.say(
                    "Target.attachToTarget",
                    &params,
                    "",
                    Some(Ask::Session(tab)),
                );
                None
            }
            Ask::Session(tab) => {
                let session = result.get("sessionId")?.as_str()?.to_owned();
                let waiting = {
                    let mut state = self.state();
                    let tab = state.tabs.get_mut(&tab)?;
                    tab.session = session;
                    std::mem::take(&mut tab.waiting)
                };
                for (method, params) in waiting {
                    self.tell(tab, method, params);
                }
                None
            }
            Ask::Trail(tab) => {
                let ids: Vec<i64> = result
                    .get("entries")?
                    .as_array()?
                    .iter()
                    .take(256)
                    .filter_map(|e| e.get("id")?.as_i64())
                    .collect();
                let at = usize::try_from(result.get("currentIndex")?.as_u64()?).ok()?;
                let ahead = at.saturating_add(1) < ids.len();
                self.state().tabs.get_mut(&tab)?.trail = (ids, at);
                Some(Event::Trail(tab, at > 0, ahead))
            }
            Ask::Pointer => value().map(Event::Pointer),
            Ask::Copy => value().filter(|t| !t.is_empty()).map(Event::Copied),
        }
    }

    /// A page that opened a window. It is closed again, and its address is
    /// for the person's own browser.
    fn opened(&self, info: &Value) -> Option<Event> {
        info.get("openerId")?;
        let target = info.get("targetId")?.as_str()?.to_owned();
        {
            let mut state = self.state();
            if state.opened.len() >= 16 {
                return None;
            }
            state.opened.push(target);
        }
        self.outside(info)
    }

    fn outside(&self, info: &Value) -> Option<Event> {
        let target = info.get("targetId")?.as_str()?;
        let url = info.get("url")?.as_str()?;
        if !is_site(url) {
            return None;
        }
        {
            let mut state = self.state();
            let at = state.opened.iter().position(|t| t == target)?;
            state.opened.remove(at);
        }
        let close = json!({"targetId": target});
        self.say("Target.closeTarget", &close, "", None);
        Some(Event::Outside(url.to_owned()))
    }

    /// A picture, unless the page looks as it did.
    fn frame(&self, tab: u8, data: &str) -> Option<Event> {
        let bytes = STANDARD.decode(data).ok()?;
        let now = hash(&bytes);
        let mut state = self.state();
        let tab_state = state.tabs.get_mut(&tab)?;
        if tab_state.last == now {
            return None;
        }
        tab_state.last = now;
        Some(Event::Frame(tab, bytes))
    }

    fn moved(&self, tab: u8, url: &str) -> Option<Event> {
        let nothing = json!({});
        self.ask(tab, "Page.getNavigationHistory", &nothing, Ask::Trail(tab));
        is_site(url).then(|| Event::Address(tab, url.chars().take(4096).collect()))
    }
}

/// Hands the browser what is said to it, so that nobody waits for it.
fn write(mut pipe: ChildStdin, lines: &Receiver<Vec<u8>>) {
    while let Ok(line) = lines.recv() {
        if pipe.write_all(&line).is_err() {
            break;
        }
    }
}

fn read(shared: &Shared, pipe: ChildStdout, tell: &impl Fn(Event)) {
    let mut pipe = BufReader::with_capacity(1 << 16, pipe);
    let mut line = Vec::new();
    loop {
        line.clear();
        let read = pipe.by_ref().take(MOST).read_until(0, &mut line);
        if !matches!(read, Ok(n) if n > 0) || line.pop() != Some(0) {
            break;
        }
        if let Ok(message) = serde_json::from_slice::<Value>(&line)
            && let Some(event) = shared.receive(&message)
        {
            tell(event);
        }
    }
    tell(Event::Gone("The browser closed.".into()));
}

/// Chromium talks over files 3 and 4 there. The shell puts them in place.
const JOIN: &str = "exec \"$0\" \"$@\" 3<&0 4>&1 0</dev/null 1>/dev/null 2>/dev/null";

fn command(program: &Path, profile: &Path, scale: f32) -> Command {
    let mut command = Command::new("sh");
    command
        .arg("-c")
        .arg(JOIN)
        .arg(program)
        .args([
            "--headless=new",
            "--remote-debugging-pipe",
            "--no-first-run",
            "--no-default-browser-check",
            "--disable-extensions",
            "--disable-sync",
            "--disable-component-update",
            "--mute-audio",
            "--password-store=basic",
            "--use-mock-keychain",
        ])
        .arg(format!("--force-device-scale-factor={scale:.3}"))
        .arg(format!("--user-data-dir={}", profile.display()))
        .arg("about:blank")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    command
}

impl Browser {
    /// Starts the browser. `tell` is called on a thread of its own.
    ///
    /// # Errors
    /// Without a browser, or when it does not start.
    pub fn start(root: &Path, scale: f32, tell: impl Fn(Event) + Send + 'static) -> Result<Self> {
        let program = program().ok_or_else(|| {
            Error::Invalid("No Chromium, Chrome, Brave or Edge is installed.".into())
        })?;
        check(scale.is_finite(), "Unknown screen scale")?;
        let (dir, lock) = profile(root)?;
        let mut child = command(&program, &dir, scale.clamp(0.5, 4.)).spawn()?;
        let (Some(input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
            return Err(Error::Invalid("The browser has no pipe".into()));
        };
        let (out, lines) = sync_channel(QUEUE);
        let shared = Arc::new(Shared {
            out,
            state: Mutex::default(),
        });
        let name = |n: &str| std::thread::Builder::new().name(format!("web {n}"));
        name("out").spawn(move || write(input, &lines))?;
        let reader = shared.clone();
        name("in").spawn(move || read(&reader, output, &tell))?;
        let deny = json!({"behavior": "deny"});
        shared.say("Browser.setDownloadBehavior", &deny, "", None);
        let on = json!({"discover": true});
        shared.say("Target.setDiscoverTargets", &on, "", None);
        Ok(Self {
            shared,
            child,
            _lock: lock,
        })
    }

    /// Opens a site in a tab, or goes there in the one that is open.
    ///
    /// # Errors
    /// When `url` is not a web address.
    pub fn open(&self, tab: u8, url: &str, look: Look) -> Result<()> {
        check(is_site(url), "That is not a web address")?;
        let first = {
            let mut state = self.shared.state();
            let first = !state.tabs.contains_key(&tab);
            state.tabs.entry(tab).or_default();
            first
        };
        if first {
            let blank = json!({"url": "about:blank"});
            let ask = Some(Ask::Target(tab));
            self.shared.say("Target.createTarget", &blank, "", ask);
            self.shared.tell(tab, "Page.enable", json!({}));
            self.look(tab, look);
            self.shared.tell(
                tab,
                "Emulation.setFocusEmulationEnabled",
                json!({"enabled": true}),
            );
            self.watch(tab, true);
        }
        self.shared.tell(tab, "Page.navigate", json!({"url": url}));
        Ok(())
    }

    pub fn look(&self, tab: u8, look: Look) {
        let size = json!({
            "width": look.width.clamp(1, 8192), "height": look.height.clamp(1, 8192),
            "deviceScaleFactor": 0, "mobile": false,
        });
        self.shared
            .tell(tab, "Emulation.setDeviceMetricsOverride", size);
        let scheme = if look.dark { "dark" } else { "light" };
        let media = json!({"features": [{"name": "prefers-color-scheme", "value": scheme}]});
        self.shared.tell(tab, "Emulation.setEmulatedMedia", media);
    }

    /// Whether pictures of a tab are wanted.
    pub fn watch(&self, tab: u8, on: bool) {
        if !on {
            self.shared.tell(tab, "Page.stopScreencast", json!({}));
            return;
        }
        if let Some(tab) = self.shared.state().tabs.get_mut(&tab) {
            tab.last = 0;
        }
        let how = json!({"format": "jpeg", "quality": 92, "everyNthFrame": 1});
        self.shared.tell(tab, "Page.bringToFront", json!({}));
        self.shared.tell(tab, "Page.startScreencast", how);
    }

    pub fn reload(&self, tab: u8) {
        self.shared.tell(tab, "Page.reload", json!({}));
    }

    /// One page back, or one forward.
    pub fn step(&self, tab: u8, back: bool) {
        let entry = {
            let state = self.shared.state();
            let trail = state.tabs.get(&tab).map(|t| &t.trail);
            trail.and_then(|(ids, at)| {
                let to = if back {
                    at.checked_sub(1)?
                } else {
                    at.checked_add(1)?
                };
                ids.get(to).copied()
            })
        };
        if let Some(id) = entry {
            let to = json!({"entryId": id});
            self.shared.tell(tab, "Page.navigateToHistoryEntry", to);
        }
    }

    pub fn point(&self, tab: u8, at: (f32, f32), mods: Mods) {
        let to = json!({"type": "mouseMoved", "x": at.0, "y": at.1, "modifiers": mods.bits()});
        self.shared.tell(tab, "Input.dispatchMouseEvent", to);
    }

    /// Asks for the pointer's shape over a point.
    pub fn shape(&self, tab: u8, at: (f32, f32)) {
        let script = POINTER
            .replace('X', &format!("{:.1}", at.0))
            .replace('Y', &format!("{:.1}", at.1));
        let ask = json!({"expression": script, "returnByValue": true});
        self.shared.ask(tab, "Runtime.evaluate", &ask, Ask::Pointer);
    }

    /// Presses, drags or lets go, as the given click of a run.
    pub fn press(&self, tab: u8, at: (f32, f32), (button, clicks): (Button, u32), mods: Mods) {
        let (kind, held) = match button {
            Button::Down => ("mousePressed", 1),
            Button::Held => ("mouseMoved", 1),
            Button::Up => ("mouseReleased", 0),
        };
        let to = json!({
            "type": kind, "x": at.0, "y": at.1, "button": "left", "buttons": held,
            "clickCount": clicks.clamp(1, 3), "modifiers": mods.bits(),
        });
        self.shared.tell(tab, "Input.dispatchMouseEvent", to);
    }

    /// Scrolls by points, positive down and right.
    pub fn wheel(&self, tab: u8, at: (f32, f32), by: (f32, f32), mods: Mods) {
        let to = json!({
            "type": "mouseWheel", "x": at.0, "y": at.1, "deltaX": by.0, "deltaY": by.1,
            "modifiers": mods.bits(),
        });
        self.shared.tell(tab, "Input.dispatchMouseEvent", to);
    }

    /// Presses a key by its DOM name, such as "Enter" or "a".
    pub fn key(&self, tab: u8, name: &str, mods: Mods) {
        let (code, text) = key_code(name);
        let plain = !(mods.ctrl || mods.alt);
        let mut down = json!({
            "type": "rawKeyDown", "key": name, "modifiers": mods.bits(),
            "windowsVirtualKeyCode": code,
        });
        if let Some(fields) = down.as_object_mut() {
            if let Some(text) = text.filter(|_| plain) {
                fields.insert("type".into(), "keyDown".into());
                fields.insert("text".into(), text.into());
            }
            if mods.ctrl && name == "a" {
                fields.insert("commands".into(), json!(["selectAll"]));
            }
        }
        self.shared.tell(tab, "Input.dispatchKeyEvent", down);
        let up = json!({
            "type": "keyUp", "key": name, "modifiers": mods.bits(),
            "windowsVirtualKeyCode": code,
        });
        self.shared.tell(tab, "Input.dispatchKeyEvent", up);
    }

    /// Puts text where the page's cursor is.
    pub fn insert(&self, tab: u8, text: &str) {
        let text: String = text.chars().take(1 << 16).collect();
        self.shared
            .tell(tab, "Input.insertText", json!({"text": text}));
    }

    /// Asks for the selected text.
    pub fn copy(&self, tab: u8) {
        let script = "(()=>{const e=document.activeElement;return e&&e.selectionStart!=null&&\
e.selectionEnd>e.selectionStart?e.value.slice(e.selectionStart,e.selectionEnd):\
String(getSelection())})()";
        let ask = json!({"expression": script, "returnByValue": true});
        self.shared.ask(tab, "Runtime.evaluate", &ask, Ask::Copy);
    }
}

/// The Windows key code of a DOM key, and the text it types.
fn key_code(name: &str) -> (u32, Option<&str>) {
    match name {
        "Enter" => (13, Some("\r")),
        "Tab" => (9, None),
        "Backspace" => (8, None),
        "Delete" => (46, None),
        "Escape" => (27, None),
        "ArrowLeft" => (37, None),
        "ArrowUp" => (38, None),
        "ArrowRight" => (39, None),
        "ArrowDown" => (40, None),
        "PageUp" => (33, None),
        "PageDown" => (34, None),
        "End" => (35, None),
        "Home" => (36, None),
        text => {
            let mut letters = text.chars();
            let code = letters
                .next()
                .filter(|c| c.is_ascii_alphanumeric() || *c == ' ')
                .map_or(0, |c| u32::from(c.to_ascii_uppercase()));
            (code, Some(text))
        }
    }
}

impl Drop for Browser {
    fn drop(&mut self) {
        self.shared.say("Browser.close", &json!({}), "", None);
        for _ in 0..20 {
            if !matches!(self.child.try_wait(), Ok(None)) {
                return;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        self.child.kill().ok();
        self.child.wait().ok();
    }
}

#[cfg(test)]
mod tests;
