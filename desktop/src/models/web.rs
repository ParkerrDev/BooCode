//! Artificial Analysis and Slopalytics as they are: their own pages, drawn
//! by the browser on this computer into the app's page. Without a browser
//! the page shows this app's own charts of the same numbers.
use super::index::SMALL;
use crate::{
    Action, Panel, Studio,
    controls::{Icon, small, spinning},
    picker::Input,
};
use num_traits::ToPrimitive;
use omarchycode::{
    ModelSource,
    browser::{Browser, Button, Event, Look, Mods},
};
use rune::{Cursor, Drag, El, Key, KeyEvent, Phase, Pixels, PointerEvent, Tx, Waker, WheelEvent};
use rune::{col, el, row, text};
use std::{
    cell::Cell,
    sync::mpsc::{Receiver, channel},
    time::{Duration, Instant},
};

/// How long the browser stays ready after its page was left.
const KEPT: Duration = Duration::from_secs(180);
/// How often the pointer's shape is asked for.
const SHAPES: Duration = Duration::from_millis(60);

#[derive(Clone, Debug)]
pub enum Step {
    Back,
    Forward,
    Reload,
    Home,
    /// The page that is shown, in the person's own browser.
    Outside,
}

/// What the reader thread hands over: pictures already unpacked.
enum News {
    Picture(u8, Pixels),
    Said(Event),
}

#[derive(Default)]
struct Site {
    opened: bool,
    picture: Option<Pixels>,
    address: String,
    loading: bool,
    /// Whether there is a page to go back and forward to.
    trail: (bool, bool),
    look: Look,
}

struct Web {
    browser: Browser,
    news: Receiver<News>,
    scale: f32,
}

impl Drop for State {
    fn drop(&mut self) {
        self.stop();
    }
}

#[derive(Default)]
pub(crate) struct State {
    web: Option<Web>,
    sites: [Site; 2],
    /// Why there is no browser to draw with.
    failed: Option<String>,
    /// The tab whose pictures come in.
    watched: Option<u8>,
    left: Option<Instant>,
    cursor: Cursor,
    asked: Option<Instant>,
    /// Physical pixels to one point.
    pub(crate) scale: Cell<f32>,
    size: (f32, f32),
}

impl State {
    /// Closing takes a moment, so it is not waited for.
    fn stop(&mut self) {
        self.sites = <[Site; 2]>::default();
        self.watched = None;
        if let Some(web) = self.web.take() {
            std::thread::spawn(move || drop(web));
        }
    }

    fn site(&self, tab: u8) -> Option<&Site> {
        self.sites.get(usize::from(tab))
    }

    fn site_mut(&mut self, tab: u8) -> Option<&mut Site> {
        self.sites.get_mut(usize::from(tab))
    }
}

fn home(source: ModelSource) -> &'static str {
    match source {
        ModelSource::Slopalytics => "https://slopalytics.com/",
        _ => "https://artificialanalysis.ai/",
    }
}

fn unpack(bytes: &[u8]) -> Option<Pixels> {
    let format = image::ImageFormat::Jpeg;
    let picture = image::load_from_memory_with_format(bytes, format).ok()?;
    let picture = picture.into_rgba8();
    let (w, h) = picture.dimensions();
    Some(Pixels::from_rgba(w, h, picture.into_raw()))
}

fn mods(m: rune::Mods) -> Mods {
    Mods {
        alt: m.alt,
        ctrl: m.ctrl || m.cmd,
        shift: m.shift,
    }
}

/// The DOM's name for a key the page takes.
fn dom_key(key: &Key) -> Option<&str> {
    Some(match key {
        Key::Text(text) => text,
        Key::Enter => "Enter",
        Key::Backspace => "Backspace",
        Key::Delete => "Delete",
        Key::Left => "ArrowLeft",
        Key::Right => "ArrowRight",
        Key::Up => "ArrowUp",
        Key::Down => "ArrowDown",
        Key::Home => "Home",
        Key::End => "End",
        Key::PageUp => "PageUp",
        Key::PageDown => "PageDown",
        Key::Tab => "Tab",
        _ => return None,
    })
}

fn shape(name: &str) -> Cursor {
    match name {
        "pointer" => Cursor::Pointer,
        "text" | "vertical-text" => Cursor::Text,
        "grab" | "-webkit-grab" => Cursor::Grab,
        "grabbing" => Cursor::Grabbing,
        "not-allowed" => Cursor::NotAllowed,
        "move" => Cursor::Move,
        "col-resize" | "ew-resize" => Cursor::ResizeColumn,
        "row-resize" | "ns-resize" => Cursor::ResizeRow,
        _ => Cursor::Default,
    }
}

impl Studio {
    /// The tab the open page belongs to, when a site is what it shows.
    fn web_tab(&self) -> Option<u8> {
        if self.panel != Some(Panel::Models)
            || !self.library_ui.page_mode
            || self.selector.plans.visible
        {
            return None;
        }
        match self.selector.sources.current {
            ModelSource::Analysis => Some(0),
            ModelSource::Slopalytics => Some(1),
            ModelSource::HuggingFace => None,
        }
    }

    /// Whether the page draws the site itself.
    pub(super) fn web_shown(&self) -> bool {
        self.library_ui.interactive && self.selector.web.failed.is_none()
    }

    /// Starts and stops the browser with its page and takes in what it says.
    pub(crate) fn poll_web(&mut self, tx: &mut Tx) -> bool {
        let tab = self.web_tab().filter(|_| self.web_shown());
        if tab.is_some() {
            self.selector.web.left = None;
        } else if self.selector.web.web.is_none() {
            return false;
        } else {
            let left = *self.selector.web.left.get_or_insert_with(Instant::now);
            if left.elapsed() >= KEPT {
                self.selector.web.stop();
                return false;
            }
            tx.wake_after(KEPT.saturating_sub(left.elapsed()));
        }
        if let Some(tab) = tab {
            self.start_web();
            self.open_site(tab);
        }
        self.watch_site(tab);
        self.take_news(tx)
    }

    fn start_web(&mut self) {
        let state = &mut self.selector.web;
        let scale = state.scale.get();
        let moved = |w: &Web| (w.scale - scale).abs() > 0.01;
        // Its pictures have the density it was started with.
        if state.web.as_ref().is_some_and(moved) && scale > 0. {
            state.stop();
        }
        if state.web.is_some() || scale <= 0. || state.size.0 < 1. {
            return;
        }
        let (Some(store), Some(wake)) = (&self.store, self.speech.wake.clone()) else {
            return;
        };
        let (send, news) = channel();
        let tell = move |event| hand_over(event, &send, &wake);
        match Browser::start(store.directory(), scale, tell) {
            Ok(browser) => {
                state.web = Some(Web {
                    browser,
                    news,
                    scale,
                });
            }
            Err(error) => state.failed = Some(error.to_string()),
        }
    }

    fn look(&self) -> Look {
        let (w, h) = self.selector.web.size;
        Look {
            width: w.round().to_u32().unwrap_or(1).max(1),
            height: h.round().to_u32().unwrap_or(1).max(1),
            dark: self.data.colors.dark(),
        }
    }

    fn open_site(&mut self, tab: u8) {
        let look = self.look();
        let url = home(self.selector.sources.current);
        let state = &mut self.selector.web;
        let Some(web) = &state.web else { return };
        let Some(site) = state.sites.get_mut(usize::from(tab)) else {
            return;
        };
        if !site.opened {
            // An address that was asked for before the page was there.
            let first = std::mem::take(&mut site.address);
            let url = if first.is_empty() { url } else { &first };
            site.opened = web.browser.open(tab, url, look).is_ok();
            site.loading = true;
            site.look = look;
        } else if site.look != look {
            web.browser.look(tab, look);
            site.look = look;
        }
    }

    fn watch_site(&mut self, tab: Option<u8>) {
        let state = &mut self.selector.web;
        let Some(web) = state.web.as_ref().filter(|_| state.watched != tab) else {
            return;
        };
        if let Some(old) = state.watched {
            web.browser.watch(old, false);
        }
        if let Some(new) = tab {
            web.browser.watch(new, true);
        }
        state.watched = tab;
    }

    fn take_news(&mut self, tx: &mut Tx) -> bool {
        let mut changed = false;
        for _ in 0..256 {
            let web = self.selector.web.web.as_ref();
            let Some(Ok(news)) = web.map(|w| w.news.try_recv()) else {
                break;
            };
            changed = true;
            match news {
                News::Picture(tab, picture) => {
                    if let Some(site) = self.selector.web.site_mut(tab) {
                        site.picture = Some(picture);
                    }
                }
                News::Said(event) => self.web_said(event, tx),
            }
        }
        changed
    }

    fn web_said(&mut self, event: Event, tx: &mut Tx) {
        let state = &mut self.selector.web;
        match event {
            Event::Address(tab, url) => {
                if let Some(site) = state.site_mut(tab) {
                    site.address = url;
                }
            }
            Event::Loading(tab, on) => {
                if let Some(site) = state.site_mut(tab) {
                    site.loading = on;
                }
            }
            Event::Trail(tab, back, forward) => {
                if let Some(site) = state.site_mut(tab) {
                    site.trail = (back, forward);
                }
            }
            Event::Pointer(name) => state.cursor = shape(&name),
            Event::Copied(text) => {
                tx.copy(text);
                self.note = Some("Copied.".into());
            }
            Event::Outside(url) => self.visit(&url, tx),
            Event::Gone(_) => state.stop(),
            Event::Frame(..) => (),
        }
    }

    /// Goes to a page of a site inside the app, or in the person's own
    /// browser when there is none to draw it with.
    pub(super) fn web_go(&mut self, source: ModelSource, url: &str, tx: &mut Tx) {
        if !self.web_shown() || omarchycode::browser::program().is_none() {
            return self.visit(url, tx);
        }
        self.selector.index.close();
        self.selector.sources.current = source;
        self.selector.plans.visible = false;
        self.library_ui.page_mode = true;
        self.panel = Some(Panel::Models);
        let Some(tab) = self.web_tab() else { return };
        let look = self.look();
        let state = &mut self.selector.web;
        let Some(site) = state.sites.get_mut(usize::from(tab)) else {
            return;
        };
        match &state.web {
            Some(web) if site.opened => {
                web.browser.open(tab, url, look).ok();
            }
            _ => url.clone_into(&mut site.address),
        }
    }

    pub(crate) fn web_step(&mut self, step: &Step, tx: &mut Tx) {
        let Some(tab) = self.web_tab() else { return };
        let look = self.look();
        let state = &self.selector.web;
        let (Some(web), Some(site)) = (&state.web, state.site(tab)) else {
            return;
        };
        match step {
            Step::Back => web.browser.step(tab, true),
            Step::Forward => web.browser.step(tab, false),
            Step::Reload => web.browser.reload(tab),
            Step::Home => {
                let url = home(self.selector.sources.current);
                web.browser.open(tab, url, look).ok();
            }
            Step::Outside => {
                let url = site.address.clone();
                self.visit(&url, tx);
            }
        }
    }
}

fn hand_over(event: Event, send: &std::sync::mpsc::Sender<News>, wake: &Waker) {
    let news = match event {
        Event::Frame(tab, bytes) => unpack(&bytes).map(|p| News::Picture(tab, p)),
        other => Some(News::Said(other)),
    };
    if let Some(news) = news
        && send.send(news).is_ok()
    {
        wake();
    }
}

/// The page and what is done to it.
impl Studio {
    fn with_web(&self, act: impl FnOnce(&Browser, u8)) {
        if let (Some(tab), Some(web)) = (self.web_tab(), &self.selector.web.web) {
            act(&web.browser, tab);
        }
    }

    pub(super) fn web_view(&self) -> El {
        let c = self.scores_colors();
        let state = &self.selector.web;
        let site = self.web_tab().and_then(|tab| state.site(tab));
        let picture = site.and_then(|s| s.picture.as_ref());
        let body = match picture {
            Some(picture) => el().w_full().h_full().pixels(picture),
            None => col()
                .w_full()
                .h_full()
                .center()
                .child(spinning(20., c.muted)),
        };
        el().key("site-view")
            .grow(1.)
            .min_h(0.)
            .w_full()
            .fill(c.background)
            .clip_soft(0.)
            .role("document")
            .label("Web page")
            .focusable(true)
            .focus_ring(0., 0., rune::Color::TRANSPARENT)
            .hit()
            .cursor(state.cursor)
            .on_layout_tx(|s: &mut Self, [_, _, w, h], _: &mut Tx| {
                s.selector.web.size = (w, h);
            })
            .on_pointer_move_local(|s: &mut Self, p: PointerEvent, tx: &mut Tx| {
                s.web_hover((p.x, p.y));
                tx.live_only();
            })
            .on_drag(|s: &mut Self, d: &mut Drag, tx: &mut Tx| s.web_press(d, tx))
            .on_wheel(|s: &mut Self, e: WheelEvent, tx: &mut Tx| {
                let by = (-e.dx, -e.dy);
                s.with_web(|w, tab| w.wheel(tab, (e.x, e.y), by, Mods::default()));
                tx.live_only();
                true
            })
            .on_key(|s: &mut Self, e: &KeyEvent, _: &mut Tx| s.web_key(e))
            .on_paste(|s: &mut Self, text: &str, _: &mut Tx| {
                s.with_web(|w, tab| w.insert(tab, text));
            })
            .child(body)
    }

    fn web_hover(&mut self, at: (f32, f32)) {
        self.with_web(|w, tab| w.point(tab, at, Mods::default()));
        let asked = self.selector.web.asked;
        if asked.is_none_or(|t| t.elapsed() > SHAPES) {
            self.selector.web.asked = Some(Instant::now());
            self.with_web(|w, tab| w.shape(tab, at));
        }
    }

    fn web_press(&mut self, d: &Drag, tx: &mut Tx) {
        let button = match d.phase {
            Phase::Down => Button::Down,
            Phase::Up => Button::Up,
            Phase::Move => Button::Held,
        };
        if button == Button::Down {
            tx.focus("site-view", false);
        }
        let held = mods(d.press_mods());
        self.with_web(|w, tab| w.press(tab, (d.x, d.y), (button, d.clicks), held));
        tx.live_only();
    }

    /// Keys the page takes. Shortcuts of the app stay the app's.
    fn web_key(&mut self, e: &KeyEvent) -> bool {
        let held = mods(e.mods);
        let letter = match &e.key {
            Key::Command(c) => Some(c.to_ascii_lowercase()),
            Key::Text(t) if held.ctrl => t.chars().next().map(|c| c.to_ascii_lowercase()),
            _ => None,
        };
        match letter {
            Some('c') => self.with_web(Browser::copy),
            Some('a') => {
                let all = Mods { ctrl: true, ..held };
                self.with_web(|w, tab| w.key(tab, "a", all));
            }
            Some(_) => return false,
            None => {
                let Some(name) = dom_key(&e.key).filter(|_| !held.alt && !held.ctrl) else {
                    return false;
                };
                self.with_web(|w, tab| w.key(tab, name, held));
            }
        }
        true
    }

    /// Back, forward, reload, the address and the way out of the app.
    pub(super) fn web_tools(&self) -> Option<El> {
        let tab = self.web_tab().filter(|_| self.web_shown())?;
        let c = self.site();
        let site = self.selector.web.site(tab)?;
        let tool =
            |key, words, icon, step| small(key, words, icon, c, Action::Pick(Input::Web(step)));
        let address = site.address.trim_start_matches("https://");
        let address = address.trim_end_matches('/').to_owned();
        let mut tools = row()
            .grow(1.)
            .min_w(0.)
            .gap(2.)
            .center_y()
            .pl(8.)
            .child(tool("web-back", "Back", Icon::Back, Step::Back).disabled(!site.trail.0))
            .child(
                tool("web-forward", "Forward", Icon::Forward, Step::Forward)
                    .disabled(!site.trail.1),
            );
        tools = tools.child(if site.loading {
            row().w(28.).h(28.).center().child(spinning(13., c.muted))
        } else {
            tool("web-reload", "Reload", Icon::Refresh, Step::Reload)
        });
        Some(
            tools
                .child(
                    text(address)
                        .font(SMALL)
                        .color(c.muted)
                        .truncate()
                        .min_w(0.)
                        .grow(1.)
                        .shrink()
                        .px(6.),
                )
                .child(tool("web-home", "Front page", Icon::Home, Step::Home))
                .child(tool(
                    "web-outside",
                    "Open in your browser",
                    Icon::Out,
                    Step::Outside,
                )),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{dom_key, home, shape, unpack};
    use omarchycode::ModelSource;
    use rune::{Cursor, Key};

    #[test]
    fn keys_shapes_and_sites_have_their_web_names() {
        assert_eq!(dom_key(&Key::Up), Some("ArrowUp"));
        assert_eq!(dom_key(&Key::Text("ä".into())), Some("ä"));
        assert_eq!(dom_key(&Key::Escape), None, "Escape leaves the page");
        assert_eq!(shape("pointer"), Cursor::Pointer);
        assert_eq!(shape("url(x)"), Cursor::Default);
        assert!(home(ModelSource::Slopalytics).contains("slopalytics"));
        assert!(unpack(b"not a picture").is_none());
    }
}
