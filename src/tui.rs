mod grid;
mod picker;
use anyhow::{Context, Result, ensure};
use crossterm::{
    cursor,
    event::{
        self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
        Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind,
    },
    execute, queue,
    style::{Color, Print, ResetColor, SetBackgroundColor, SetForegroundColor},
    terminal::{self, Clear, ClearType},
};
use omarchycode::Store;
use std::fmt::Write as _;
use std::{
    io::{self, Write},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{SyncSender, sync_channel},
    },
    thread,
};
use unicode_width::UnicodeWidthChar;

struct Pane {
    status: String,
    offset: usize,
    previous: Option<(u16, usize)>,
    id: i64,
    provider: String,
    project: i64,
    draft: String,
    history: String,
    reply: String,
    cancel: Option<Arc<AtomicBool>>,
}
struct Desk {
    grid: grid::Grid,
    picker: Option<picker::Picker>,
    zoom: bool,
    colors: omarchycode::Palette,
    prefix: bool,
    panes: Vec<Pane>,
    active: usize,
    store: Store,
    tx: SyncSender<Update>,
    notice: String,
    exit: Exit,
}
#[derive(PartialEq)]
enum Exit {
    Open,
    Requested,
    Disconnected,
}

enum Update {
    Input(io::Result<Event>),
    Text(i64, String),
    Done(i64, omarchycode::Result<()>, Option<String>),
}

pub fn run(store: &Store, args: &[String]) -> Result<()> {
    ensure!(args.len() <= 4, "Open up to four threads at once");
    let (tx, rx) = sync_channel(128);
    let mut desk = Desk {
        grid: grid::Grid::load(store)?,
        picker: None,
        zoom: false,
        colors: omarchycode::palette(&store.settings()?.theme),
        prefix: false,
        panes: vec![],
        active: 0,
        store: store.clone(),
        tx: tx.clone(),
        notice: String::new(),
        exit: Exit::Open,
    };
    desk.restore(args)?;
    terminal::enable_raw_mode()?;
    let result = (|| -> Result<()> {
        execute!(
            io::stdout(),
            terminal::EnterAlternateScreen,
            cursor::Hide,
            EnableMouseCapture,
            EnableBracketedPaste
        )?;
        read_input(tx);
        desk.interact(&rx)
    })();
    let reset = execute!(
        io::stdout(),
        ResetColor,
        cursor::Show,
        DisableMouseCapture,
        DisableBracketedPaste,
        terminal::LeaveAlternateScreen
    );
    terminal::disable_raw_mode()?;
    reset?;
    result
}

fn read_input(tx: SyncSender<Update>) {
    thread::spawn(move || {
        for _ in 0..u32::MAX {
            let event = event::read();
            if matches!(&event, Ok(Event::Mouse(m)) if m.kind == MouseEventKind::Moved) {
                continue;
            }
            let failed = event.is_err();
            if tx.send(Update::Input(event)).is_err() || failed {
                return;
            }
        }
        let _closed = tx.send(Update::Input(Err(io::Error::other(
            "Terminal input limit reached",
        ))));
    });
}

impl Desk {
    fn interact(&mut self, rx: &std::sync::mpsc::Receiver<Update>) -> Result<()> {
        self.paint()?;
        for event in rx {
            for update in std::iter::once(event).chain(rx.try_iter()).take(64) {
                if let Err(error) = self.apply(update) {
                    self.notice = error.to_string();
                }
            }
            if self.exit != Exit::Open && self.panes.iter().all(|p| p.cancel.is_none()) {
                match self.save() {
                    Ok(()) => return Ok(()),
                    Err(error) if self.exit == Exit::Disconnected => return Err(error),
                    Err(error) => {
                        self.exit = Exit::Open;
                        self.notice = format!("Session not saved. {error}. Retry Ctrl+Q");
                    }
                }
            }
            self.paint()?;
        }
        self.save()
    }

    fn attach(&mut self, id: i64) -> Result<()> {
        ensure!(!self.panes.iter().any(|p| p.id == id), "Already open");
        let t = self.store.thread_by_id(id)?;
        let history = history(&self.store, id)?;
        let (draft, offset) = self.saved_draft(id);
        self.panes.push(Pane {
            id,
            provider: t.provider,
            project: t.project,
            status: t.status,
            offset,
            previous: None,
            draft,
            history,
            reply: String::new(),
            cancel: None,
        });
        self.active = self.panes.len().saturating_sub(1);
        Ok(())
    }
    fn create(&mut self, delegate: bool) -> Result<()> {
        ensure!(
            self.panes.len() < 4,
            "Four panes open. Close one with Ctrl+W."
        );
        let state = self.store.snapshot()?;
        let current = self.panes.get(self.active);

        let next = current
            .and_then(|p| state.providers.iter().position(|v| v.name == p.provider))
            .and_then(|i| state.providers.get(i.saturating_add(1)));
        let pref = self.store.settings()?.provider;
        let preferred = state
            .providers
            .iter()
            .find(|p| Some(&p.name) == pref.as_ref());
        let provider = next
            .or_else(|| if current.is_none() { preferred } else { None })
            .or_else(|| state.providers.first())
            .context("Enable a provider")?;
        self.new_pane(&provider.name, delegate)
    }
    fn new_pane(&mut self, provider: &str, delegate: bool) -> Result<()> {
        let current = self.panes.get(self.active);
        let project = current.map_or(1, |p| p.project);
        let parent = current.filter(|_| delegate).map(|p| p.id);
        self.zoom = false;
        self.attach(self.store.thread(project, provider, parent)?)?;
        self.persist()
    }
    fn apply(&mut self, event: Update) -> Result<()> {
        match event {
            Update::Input(Ok(Event::Key(key)))
                if key.kind == KeyEventKind::Press && self.exit == Exit::Open =>
            {
                self.notice.clear();
                self.handle(key)?;
            }
            Update::Input(Ok(Event::Paste(text))) if self.exit == Exit::Open => {
                if let Some(picker) = &mut self.picker {
                    return picker.paste(&text);
                }
                if let Some(pane) = self.panes.get_mut(self.active) {
                    ensure!(
                        text.len().saturating_add(pane.draft.len()) <= 131_072,
                        "Paste exceeds 128 KiB"
                    );
                    pane.draft.push_str(&text);
                }
            }
            Update::Input(Ok(Event::Mouse(mouse))) if self.exit == Exit::Open => {
                if self.picker.is_none() {
                    self.mouse(mouse)?;
                }
            }
            Update::Input(Err(e)) => {
                self.stop();
                self.exit = Exit::Disconnected;
                self.notice = e.to_string();
            }
            Update::Text(id, s) => {
                if let Some(p) = self.panes.iter_mut().find(|p| p.id == id) {
                    p.reply.push_str(&s);
                }
            }
            Update::Done(id, result, unsaved) => {
                if let Some(p) = self.panes.iter_mut().find(|p| p.id == id) {
                    p.cancel = None;
                    if let Some(mut previous) = unsaved {
                        if !p.draft.is_empty() {
                            previous.push('\n');
                            previous.push_str(&p.draft);
                        }
                        p.draft = previous;
                    }
                    p.status = match result {
                        Ok(()) => "idle",
                        Err(omarchycode::Error::Stopped) => "stopped",
                        Err(_) => "failed",
                    }
                    .into();
                    p.history = history(&self.store, id)?;
                    p.reply.clear();
                }
                result?;
            }
            Update::Input(_) => {}
        }
        Ok(())
    }
    fn stop(&mut self) {
        self.exit = Exit::Requested;
        for p in &self.panes {
            if let Some(token) = &p.cancel {
                token.store(true, Ordering::Release);
            }
        }
    }
    fn handle(&mut self, key: KeyEvent) -> Result<()> {
        if self.picker.is_some() {
            return self.picker_key(key);
        }
        if self.prefix {
            self.prefix = false;
            return self.leader(key.code);
        }
        let n = self.panes.len();
        let p = self.panes.get_mut(self.active).context("Select a pane")?;
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            KeyCode::Char('b') if ctrl => self.prefix = true,
            KeyCode::Char('z') if ctrl => self.zoom = !self.zoom,
            KeyCode::PageUp => p.scroll(true),
            KeyCode::PageDown => p.scroll(false),
            KeyCode::Tab => {
                self.active = self
                    .active
                    .saturating_add(1)
                    .checked_rem(n)
                    .unwrap_or_default();
            }
            KeyCode::Char('q') if ctrl => self.stop(),
            KeyCode::Char('c') if ctrl => {
                if let Some(token) = &p.cancel {
                    token.store(true, Ordering::Release);
                } else {
                    p.draft.clear();
                }
            }
            KeyCode::Char('w') if ctrl => {
                ensure!(
                    p.cancel.is_none() && p.draft.is_empty(),
                    "Stop or clear the pane first"
                );
                if n == 1 {
                    self.stop();
                } else {
                    self.panes.remove(self.active);
                    self.active = self.active.saturating_sub(1);
                    self.persist()?;
                }
            }
            KeyCode::Char('n' | 'd') if ctrl => self.create(key.code == KeyCode::Char('d'))?,
            KeyCode::Char('r') if ctrl => self.reload()?,
            KeyCode::Char(c @ ('k' | 'p' | 'e')) if ctrl => self.open_picker(c)?,
            KeyCode::Backspace => {
                p.draft.pop();
            }
            KeyCode::Char(c) if !ctrl && p.draft.len() < 131_068 => p.draft.push(c),
            KeyCode::Enter if p.cancel.is_none() && !p.draft.trim().is_empty() => {
                let (w, h) = terminal::size()?;
                ensure!(w >= 8 && h >= 4, "Enlarge the terminal before sending");
                p.send(self.store.clone(), self.tx.clone());
            }
            _ => {}
        }
        Ok(())
    }
    fn reload(&mut self) -> Result<()> {
        self.colors = omarchycode::palette(&self.store.settings()?.theme);
        let state = self.store.snapshot()?;
        for pane in &mut self.panes {
            if let Some(item) = state.threads.iter().find(|t| t.id == pane.id) {
                pane.status.clone_from(&item.status);
                pane.history = history(&self.store, pane.id)?;
            }
        }
        Ok(())
    }
    fn leader(&mut self, code: KeyCode) -> Result<()> {
        match code {
            KeyCode::Left | KeyCode::Right | KeyCode::Up | KeyCode::Down | KeyCode::Char('0') => {
                self.notice = self.grid.resize(code);
            }

            KeyCode::Char('%' | '"' | 'c') => self.create(false)?,
            KeyCode::Char('z') => self.zoom = !self.zoom,
            KeyCode::Char('1'..='4') => {
                if let KeyCode::Char(c) = code {
                    let index = usize::from(u8::try_from(c)?.saturating_sub(b'1'));
                    if index < self.panes.len() {
                        self.active = index;
                    }
                }
            }
            KeyCode::Char('o') => {
                self.active = self
                    .active
                    .saturating_add(1)
                    .checked_rem(self.panes.len())
                    .unwrap_or_default();
            }
            _ => {}
        }
        Ok(())
    }
    fn mouse(&mut self, mouse: event::MouseEvent) -> Result<()> {
        if !matches!(
            mouse.kind,
            MouseEventKind::Up(MouseButton::Left)
                | MouseEventKind::ScrollUp
                | MouseEventKind::ScrollDown
        ) {
            return Ok(());
        }
        for (position, rect) in self.geometry()? {
            if mouse.column >= rect.x
                && mouse.column < rect.x.saturating_add(rect.w)
                && mouse.row >= rect.y
                && mouse.row < rect.y.saturating_add(rect.h)
            {
                if mouse.kind == MouseEventKind::Up(MouseButton::Left) {
                    self.active = position;
                } else if let Some(p) = self.panes.get_mut(position) {
                    p.scroll(mouse.kind == MouseEventKind::ScrollUp);
                }
                break;
            }
        }
        Ok(())
    }
    fn geometry(&self) -> Result<Vec<(usize, Rect)>> {
        let (w, h) = terminal::size()?;
        let rows = if w >= 100 {
            self.panes.len().div_ceil(2)
        } else {
            self.panes.len()
        };
        if self.zoom || usize::from(h.saturating_sub(1)) < rows.saturating_mul(3) {
            return Ok(vec![(
                self.active,
                Rect {
                    x: 0,
                    y: 0,
                    w,
                    h: h.saturating_sub(1),
                },
            )]);
        }
        self.grid.geometry(self.panes.len(), w, h.saturating_sub(1))
    }
    fn paint(&mut self) -> Result<()> {
        let (w, h) = terminal::size()?;
        let mut out = io::stdout().lock();
        queue!(
            out,
            cursor::MoveTo(0, 0),
            SetBackgroundColor(rgb(self.colors.background)),
            SetForegroundColor(rgb(self.colors.text)),
            Clear(ClearType::All)
        )?;
        for (position, rect) in self
            .geometry()?
            .into_iter()
            .filter(|_| self.picker.is_none())
        {
            if let Some(pane) = self.panes.get_mut(position) {
                pane.draw(&mut out, rect, position == self.active, self.colors)?;
            }
        }
        if let Some(picker) = &mut self.picker {
            if let Err(error) = picker.refresh(&self.store) {
                self.notice = error.to_string();
            }
            picker.draw(&mut out, w, h, self.colors)?;
        }
        let hint = if !self.notice.is_empty() {
            &self.notice
        } else if let Some(picker) = &self.picker {
            picker.hint()
        } else if self.prefix {
            "  % split   1-4 select   o next   z zoom   Arrows resize   0 reset   Esc cancel"
        } else {
            " ^B panes   ^K commands   ^E edit   ^P prompts   Tab switch   ^N split   ^D delegate   ^Z zoom   ^C stop   ^Q quit"
        };
        queue!(
            out,
            cursor::MoveTo(0, h.saturating_sub(1)),
            Print(clip(hint, w))
        )?;
        out.flush()?;
        Ok(())
    }
}
#[derive(Clone, Copy)]
struct Rect {
    x: u16,
    y: u16,
    w: u16,
    h: u16,
}
impl Pane {
    fn scroll(&mut self, up: bool) {
        self.offset = if up {
            self.offset.saturating_add(4).min(65536)
        } else {
            self.offset.saturating_sub(4)
        };
    }
    fn send(&mut self, store: Store, tx: SyncSender<Update>) {
        self.offset = 0;
        let token = Arc::new(AtomicBool::new(false));
        self.cancel = Some(token.clone());
        let id = self.id;
        let prompt = std::mem::take(&mut self.draft);
        self.reply = format!("\nYou   {prompt}\n{}   ", self.provider);
        thread::spawn(move || {
            let mut saved = false;
            let result = store.run_notified(
                id,
                &prompt,
                &token,
                (
                    |_| saved = true,
                    |s| {
                        if tx.send(Update::Text(id, s.display())).is_err() {
                            token.store(true, Ordering::Release);
                        }
                    },
                ),
            );
            let _delivered = tx.send(Update::Done(id, result, (!saved).then_some(prompt)));
        });
    }
    fn draw(
        &mut self,
        out: &mut impl Write,
        area: Rect,
        active: bool,
        colors: omarchycode::Palette,
    ) -> Result<()> {
        let Rect { x, y, w, h } = area;
        if h < 3 || w < 6 {
            return Ok(());
        }
        let status = if self.cancel.is_some() {
            "working"
        } else {
            self.status.as_str()
        };
        let title = format!(" {}  /  {}   {status}", self.provider, self.id);
        let color = rgb(if active { colors.accent } else { colors.muted });
        queue!(
            out,
            cursor::MoveTo(x, y),
            SetForegroundColor(color),
            Print(clip(&title, w)),
            SetForegroundColor(rgb(colors.text))
        )?;
        let count = usize::from(h.saturating_sub(2));
        let lines = wrap(&self.history, &self.reply, w);
        let available = lines.len().saturating_sub(count);
        if self.offset > 0
            && let Some((width, before)) = self.previous
            && width == w
        {
            self.offset = self
                .offset
                .saturating_add(lines.len().saturating_sub(before));
        }
        self.offset = self.offset.min(available);
        self.previous = Some((w, lines.len()));
        let skip = available.saturating_sub(self.offset);
        for (i, line) in lines.iter().skip(skip).take(count).enumerate() {
            let offset = u16::try_from(i)?;
            queue!(
                out,
                cursor::MoveTo(x, y.saturating_add(1).saturating_add(offset)),
                Print(line)
            )?;
        }
        let draft = wrap("", &self.draft, w.saturating_sub(4))
            .pop()
            .unwrap_or_default();
        queue!(
            out,
            cursor::MoveTo(x, y.saturating_add(h.saturating_sub(1))),
            SetForegroundColor(color),
            Print(format!("> {draft}{}", if active { "▏" } else { "" })),
            SetForegroundColor(rgb(colors.text))
        )?;
        Ok(())
    }
}
fn history(store: &Store, id: i64) -> Result<String> {
    let mut rows = store.messages(id)?;
    rows.drain(..rows.len().saturating_sub(24));
    let mut transcript = String::new();
    for message in rows {
        writeln!(transcript, "{}   {}", message.role, message.body)?;
    }
    Ok(transcript)
}
fn rgb(value: u32) -> Color {
    let [_, r, g, b] = value.to_be_bytes();
    Color::Rgb { r, g, b }
}
fn clip(s: &str, width: u16) -> String {
    let mut left = usize::from(width);
    s.chars()
        .filter(|c| !c.is_control())
        .take_while(|c| {
            if let Some(n) = left.checked_sub(c.width().unwrap_or_default()) {
                left = n;
                true
            } else {
                false
            }
        })
        .collect()
}
fn wrap(s: &str, tail: &str, width: u16) -> Vec<String> {
    let chars = s
        .chars()
        .chain(tail.chars())
        .rev()
        .take(65536)
        .collect::<Vec<_>>()
        .into_iter()
        .rev();
    wrapped(chars, width).collect()
}

fn wrapped(chars: impl Iterator<Item = char>, width: u16) -> impl Iterator<Item = String> {
    let mut line = String::new();
    let mut used = 0usize;
    chars.chain(std::iter::once('\n')).filter_map(move |c| {
        let size = c.width().unwrap_or_default();
        let split = c == '\n' || used.saturating_add(size) > usize::from(width);
        let finished = split.then(|| {
            used = 0;
            std::mem::take(&mut line)
        });
        if !c.is_control() {
            line.push(c);
            used = used.saturating_add(size);
        }
        finished
    })
}
