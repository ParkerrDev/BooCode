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
    id: i64,
    provider: String,
    draft: String,
    history: String,
    reply: String,
    cancel: Option<Arc<AtomicBool>>,
}
struct Desk {
    zoom: bool,
    colors: omarchycode::Palette,
    prefix: bool,
    panes: Vec<Pane>,
    active: usize,
    store: Store,
    tx: SyncSender<Update>,
    notice: String,
    quitting: bool,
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
        zoom: false,
        colors: omarchycode::palette(&store.settings()?.theme),
        prefix: false,
        panes: vec![],
        active: 0,
        store: store.clone(),
        tx: tx.clone(),
        notice: String::new(),
        quitting: false,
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
        thread::spawn(move || {
            // The terminal event pump lasts for the process lifetime.
            loop {
                let event = event::read();
                if matches!(&event, Ok(Event::Mouse(m)) if m.kind == MouseEventKind::Moved) {
                    continue;
                }
                let failed = event.is_err();
                if tx.send(Update::Input(event)).is_err() || failed {
                    break;
                }
            }
        });
        desk.paint()?;
        for event in &rx {
            for update in std::iter::once(event).chain(rx.try_iter()).take(64) {
                if let Err(error) = desk.apply(update) {
                    desk.notice = error.to_string();
                }
            }
            if desk.quitting && desk.panes.iter().all(|p| p.cancel.is_none()) {
                break;
            }
            desk.paint()?;
        }
        Ok(())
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

impl Desk {
    fn restore(&mut self, args: &[String]) -> Result<()> {
        let ids = if args.is_empty() {
            self.store.layout()?
        } else {
            args.iter()
                .map(|arg| arg.parse())
                .collect::<Result<Vec<i64>, _>>()?
        };
        for id in ids {
            self.attach(id)?;
        }
        if self.panes.is_empty() {
            if let Some(t) = self.store.snapshot()?.threads.first() {
                self.attach(t.id)?;
            } else {
                self.create(false)?;
            }
        }
        self.persist()
    }
    fn persist(&self) -> Result<()> {
        let ids = self.panes.iter().map(|p| p.id).collect::<Vec<_>>();
        self.store.save_layout(&ids)?;
        Ok(())
    }

    fn attach(&mut self, id: i64) -> Result<()> {
        ensure!(!self.panes.iter().any(|p| p.id == id), "Already open");
        let t = self
            .store
            .snapshot()?
            .threads
            .into_iter()
            .find(|t| t.id == id)
            .context("Thread not found")?;
        self.panes.push(Pane {
            id,
            provider: t.provider,
            status: t.status,
            offset: 0,
            draft: String::new(),
            history: history(&self.store, id)?,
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
        let current_thread = current.and_then(|p| state.threads.iter().find(|t| t.id == p.id));
        let project = current_thread.map_or(1, |t| t.project);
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
        let parent = current_thread.filter(|_| delegate).map(|t| t.id);
        self.zoom = false;
        self.attach(self.store.thread(project, &provider.name, parent)?)?;
        self.persist()
    }
    fn apply(&mut self, event: Update) -> Result<()> {
        match event {
            Update::Input(Ok(Event::Key(key)))
                if key.kind == KeyEventKind::Press && !self.quitting =>
            {
                self.notice.clear();
                self.handle(key)?;
            }
            Update::Input(Ok(Event::Paste(text))) if !self.quitting => {
                if let Some(pane) = self.panes.get_mut(self.active) {
                    ensure!(
                        text.len().saturating_add(pane.draft.len()) <= 131_072,
                        "Paste exceeds 128 KiB"
                    );
                    pane.draft.push_str(&text);
                }
            }
            Update::Input(Ok(Event::Mouse(mouse))) if !self.quitting => {
                self.mouse(mouse)?;
            }
            Update::Input(Err(e)) => {
                self.stop();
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
        self.quitting = true;
        for p in &self.panes {
            if let Some(token) = &p.cancel {
                token.store(true, Ordering::Release);
            }
        }
    }
    fn handle(&mut self, key: KeyEvent) -> Result<()> {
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
            KeyCode::Char('p') if ctrl => {
                let found = self.store.prompts(&p.draft)?;
                p.draft
                    .clone_from(found.first().context("No matching prompt")?);
            }
            KeyCode::Backspace => {
                p.draft.pop();
            }
            KeyCode::Char(c) if !ctrl && p.draft.len() < 131_068 => p.draft.push(c),
            KeyCode::Enter if p.cancel.is_none() && !p.draft.trim().is_empty() => {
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
        if self.zoom {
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
        let mut layout = vec![];
        let total = u16::try_from(self.panes.len())?;
        let cols = if w >= 100 && total >= 2 { 2 } else { 1 };
        let rows = total.div_ceil(cols);
        let width = w.checked_div(cols).context("Invalid width")?;
        let height = h
            .saturating_sub(1)
            .checked_div(rows)
            .context("Invalid height")?;
        for position in 0..self.panes.len() {
            let index = u16::try_from(position)?;
            let x = index
                .checked_rem(cols)
                .context("No columns")?
                .saturating_mul(width);
            let y = index
                .checked_div(cols)
                .context("No rows")?
                .saturating_mul(height);
            let rect = Rect {
                x,
                y,
                w: width.saturating_sub(1),
                h: height,
            };
            layout.push((position, rect));
        }
        Ok(layout)
    }
    fn paint(&self) -> Result<()> {
        let (w, h) = terminal::size()?;
        let mut out = io::stdout().lock();
        queue!(
            out,
            cursor::MoveTo(0, 0),
            SetBackgroundColor(rgb(self.colors.background)),
            SetForegroundColor(rgb(self.colors.text)),
            Clear(ClearType::All)
        )?;
        for (position, rect) in self.geometry()? {
            if let Some(pane) = self.panes.get(position) {
                pane.draw(&mut out, rect, position == self.active, self.colors)?;
            }
        }
        let hint = if self.prefix {
            "  % split    1-4 select    o next    z zoom    Esc cancel"
        } else if self.notice.is_empty() {
            " ^B panes   Tab switch   ^N split   ^D delegate   ^Z zoom   ^P reuse   ^R reload   ^C stop   ^W close   ^Q quit"
        } else {
            &self.notice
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
                    || saved = true,
                    |s| {
                        if tx.send(Update::Text(id, s.to_owned())).is_err() {
                            token.store(true, Ordering::Release);
                        }
                    },
                ),
            );
            let _delivered = tx.send(Update::Done(id, result, (!saved).then_some(prompt)));
        });
    }
    fn draw(
        &self,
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
        let skip = lines
            .len()
            .saturating_sub(count)
            .saturating_sub(self.offset);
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
    let mut lines = Vec::new();
    let mut line = String::new();
    let mut used = 0usize;
    for c in s
        .chars()
        .chain(tail.chars())
        .rev()
        .take(65536)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
    {
        let size = c.width().unwrap_or_default();
        if c == '\n' || used.saturating_add(size) > usize::from(width) {
            lines.push(std::mem::take(&mut line));
            used = 0;
        }
        if !c.is_control() {
            line.push(c);
            used = used.saturating_add(size);
        }
    }
    lines.push(line);
    lines
}
