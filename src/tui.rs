mod grid;
mod picker;
mod transcript;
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
use std::{
    io::{self, Write},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{SyncSender, sync_channel},
    },
    thread,
};
use transcript::Transcript;
use unicode_width::UnicodeWidthChar;

struct Pane {
    status: String,
    id: i64,
    provider: String,
    project: i64,
    draft: String,
    history: Transcript,
    reply: String,
    request: Option<omarchycode::Permission>,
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
    LimitsTick,
    Text(i64, String),
    Permission(i64, Option<omarchycode::Permission>),
    Done(i64, omarchycode::Result<()>, Option<String>, Option<String>),
}

pub fn run(store: &Store, args: &[String]) -> Result<()> {
    ensure!(
        args.len() <= grid::MAX_PANES,
        "Open up to four threads at once"
    );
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
    terminal::enable_raw_mode()?;
    let result = (|| -> Result<()> {
        execute!(
            io::stdout(),
            terminal::EnterAlternateScreen,
            cursor::Hide,
            EnableMouseCapture,
            EnableBracketedPaste
        )?;
        desk.restore(args)?;
        store.monitor_actions();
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
    fn receive(&self, rx: &std::sync::mpsc::Receiver<Update>) -> Option<Update> {
        let Some(wait) = self.picker.as_ref().and_then(picker::Picker::wait) else {
            return rx.recv().ok();
        };
        match rx.recv_timeout(wait) {
            Ok(update) => Some(update),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => Some(Update::LimitsTick),
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => None,
        }
    }

    fn interact(&mut self, rx: &std::sync::mpsc::Receiver<Update>) -> Result<()> {
        self.paint()?;
        for _ in 0..u64::MAX {
            let Some(event) = self.receive(rx) else { break };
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
        let (draft, history) = self.restore_pane(id)?;
        self.panes.push(Pane {
            id,
            provider: t.provider,
            project: t.project,
            status: t.status,
            draft,
            history,
            reply: String::new(),
            request: None,
            cancel: None,
        });
        self.active = self.panes.len().saturating_sub(1);
        Ok(())
    }
    fn create(&mut self, delegate: bool) -> Result<()> {
        ensure!(
            self.panes.len() < grid::MAX_PANES,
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
            Update::LimitsTick => (),
            Update::Input(Ok(event)) if self.exit == Exit::Open => self.input(event)?,
            Update::Input(Err(e)) => {
                self.stop();
                self.exit = Exit::Disconnected;
                self.notice = e.to_string();
            }
            Update::Permission(id, request) => {
                if let Some(p) = self.panes.iter_mut().find(|p| p.id == id) {
                    p.request = request;
                }
            }
            Update::Text(id, s) => {
                if let Some(p) = self.panes.iter_mut().find(|p| p.id == id) {
                    p.reply.push_str(&s);
                }
            }
            Update::Done(id, result, unsaved, report) => {
                if let Some(p) = self.panes.iter_mut().find(|p| p.id == id) {
                    p.cancel = None;
                    p.request = None;
                    p.restore_prompt(unsaved, &result);
                    p.history.reload(&self.store, id)?;
                    p.reply = report.unwrap_or_default();
                }
                result?;
            }
            Update::Input(_) => {}
        }
        Ok(())
    }
    fn resize_hint(&self, (w, h): (u16, u16)) -> Option<&'static str> {
        if self.picker.is_some() {
            (w < 10 || h < 5).then_some("Resize to 10x5 or press Esc")
        } else {
            (w < 8 || h < 4).then_some("Resize to 8x4 or quit with Ctrl+Q")
        }
    }

    fn input(&mut self, event: Event) -> Result<()> {
        let size = terminal::size()?;
        if self.resize_hint(size).is_some() {
            if let Event::Key(key) = event
                && key.kind == KeyEventKind::Press
            {
                let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
                match key.code {
                    KeyCode::Esc => self.picker = None,
                    KeyCode::Char('q') if ctrl && self.picker.is_none() => self.stop(),
                    KeyCode::Char('c')
                        if ctrl
                            && let Some(cancel) =
                                self.panes.get(self.active).and_then(|p| p.cancel.as_ref()) =>
                    {
                        cancel.store(true, Ordering::Release);
                    }
                    _ => (),
                }
            }
            return Ok(());
        }
        match event {
            Event::Key(key) if key.kind == KeyEventKind::Press => {
                self.notice.clear();
                self.handle(key)?;
            }
            Event::Paste(text) => {
                if let Some(picker) = &mut self.picker {
                    return picker.paste(&text);
                }
                let pane = self.panes.get_mut(self.active).context("Select a pane")?;
                ensure!(
                    text.len().saturating_add(pane.draft.len()) <= omarchycode::MAX_PROMPT_BYTES,
                    "Paste exceeds 128 KiB"
                );
                pane.draft.push_str(&text);
            }
            Event::Mouse(mouse) if self.picker.is_none() => self.mouse(mouse, size)?,
            _ => (),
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
    fn close_pane(&mut self) -> Result<()> {
        let p = self.panes.get(self.active).context("Select a pane")?;
        ensure!(
            p.cancel.is_none() && p.draft.is_empty(),
            "Stop or clear the pane first"
        );
        if self.panes.len() == 1 {
            self.stop();
        } else {
            self.panes.remove(self.active);
            self.active = self.active.saturating_sub(1);
            self.persist()?;
        }
        Ok(())
    }

    fn next_pane(&mut self) {
        self.active = self
            .active
            .saturating_add(1)
            .checked_rem(self.panes.len())
            .unwrap_or_default();
    }
    fn handle(&mut self, key: KeyEvent) -> Result<()> {
        if self.picker.is_some() {
            return self.picker_key(key);
        }
        if self.prefix {
            self.prefix = false;
            return self.leader(key.code);
        }
        let p = self.panes.get_mut(self.active).context("Select a pane")?;
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            KeyCode::Char(answer @ ('y' | 'n')) if key.modifiers == KeyModifiers::ALT => {
                p.decide(&self.store, answer == 'y')?;
            }
            KeyCode::Char('b') if ctrl => self.prefix = true,
            KeyCode::Char('z') if ctrl => self.zoom = !self.zoom,
            KeyCode::PageUp => p.history.scroll(&self.store, p.id, true)?,
            KeyCode::PageDown => p.history.scroll(&self.store, p.id, false)?,
            KeyCode::End => p.history.latest(&self.store, p.id)?,
            KeyCode::Home => p.history.home(),
            KeyCode::Tab => self.next_pane(),
            KeyCode::Char('q') if ctrl => self.stop(),
            KeyCode::Char('c') if ctrl => {
                if let Some(token) = &p.cancel {
                    token.store(true, Ordering::Release);
                } else {
                    p.draft.clear();
                }
            }
            KeyCode::Char('w') if ctrl => self.close_pane()?,
            KeyCode::Char('n' | 'd') if ctrl => self.create(key.code == KeyCode::Char('d'))?,
            KeyCode::Char('r') if ctrl => self.reload()?,
            KeyCode::Char(c @ ('k' | 'p' | 'e' | 'l')) if ctrl => self.open_picker(c)?,
            KeyCode::Backspace => {
                p.draft.pop();
            }
            KeyCode::Char(c)
                if !ctrl
                    && p.draft.len().saturating_add(c.len_utf8())
                        <= omarchycode::MAX_PROMPT_BYTES =>
            {
                p.draft.push(c);
            }
            KeyCode::Enter if p.cancel.is_none() && !p.draft.trim().is_empty() => {
                ensure!(
                    p.draft.len() <= omarchycode::MAX_PROMPT_BYTES,
                    "Shorten the recovered draft to 128 KiB before sending"
                );
                p.history.latest(&self.store, p.id)?;
                if !p.reply.is_empty() {
                    p.history.reload(&self.store, p.id)?;
                }
                p.send(self.store.clone(), self.tx.clone());
            }
            _ => {}
        }
        Ok(())
    }
    fn reload(&mut self) -> Result<()> {
        self.colors = omarchycode::palette(&self.store.settings()?.theme);
        for pane in &mut self.panes {
            pane.status = self.store.thread_by_id(pane.id)?.status;
            pane.history.reload(&self.store, pane.id)?;
        }
        Ok(())
    }
    fn leader(&mut self, code: KeyCode) -> Result<()> {
        match code {
            KeyCode::Left | KeyCode::Right | KeyCode::Up | KeyCode::Down | KeyCode::Char('0') => {
                self.notice = self.grid.resize(code);
            }

            KeyCode::PageUp | KeyCode::PageDown => {
                let pane = self.panes.get_mut(self.active).context("Select a pane")?;
                pane.history
                    .page(&self.store, pane.id, code == KeyCode::PageUp)?;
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
            KeyCode::Char('o') => self.next_pane(),
            _ => {}
        }
        Ok(())
    }
    fn mouse(&mut self, mouse: event::MouseEvent, size: (u16, u16)) -> Result<()> {
        if !matches!(
            mouse.kind,
            MouseEventKind::Up(MouseButton::Left)
                | MouseEventKind::ScrollUp
                | MouseEventKind::ScrollDown
        ) {
            return Ok(());
        }
        for (position, rect) in self.geometry(size)? {
            if mouse.column >= rect.x
                && mouse.column < rect.x.saturating_add(rect.w)
                && mouse.row >= rect.y
                && mouse.row < rect.y.saturating_add(rect.h)
            {
                if mouse.kind == MouseEventKind::Up(MouseButton::Left) {
                    self.active = position;
                } else if let Some(p) = self.panes.get_mut(position) {
                    p.history
                        .scroll(&self.store, p.id, mouse.kind == MouseEventKind::ScrollUp)?;
                }
                break;
            }
        }
        Ok(())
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
        if let Some(hint) = self.resize_hint((w, h)) {
            queue!(out, Print(clip(hint, w)))?;
            return Ok(out.flush()?);
        }
        for (position, rect) in self
            .geometry((w, h))?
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
            picker.draw(&mut out, (w, h), self.colors, &self.store)?;
        }
        let hint = if let Some(request) =
            self.panes.get(self.active).and_then(|p| p.request.as_ref())
            && self.picker.is_none()
        {
            &permission_hint(request, w).unwrap_or_else(|| {
                " Alt+N deny   Review the full request with pbraincode permission THREAD".into()
            })
        } else if !self.notice.is_empty() {
            &self.notice
        } else if let Some(picker) = &self.picker {
            picker.hint()
        } else if self.prefix {
            "  % split   1-4 select   o next   z zoom   Arrows resize   0 reset   PgUp/PgDn history   Esc cancel"
        } else {
            " ^B panes   ^K commands   ^E edit   ^P prompts   ^L limits   Tab switch   ^N split   ^D delegate   ^Z zoom   ^C stop   ^Q quit   /brain help   /github help"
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
fn permission_hint(request: &omarchycode::Permission, width: u16) -> Option<String> {
    let hint = format!(" Alt+N deny   {}   Alt+Y allow once", request.what);
    (clip(&hint, width) == hint).then_some(hint)
}

impl Pane {
    fn restore_prompt(&mut self, unsaved: Option<String>, result: &omarchycode::Result<()>) {
        if let Some(mut previous) = unsaved {
            if !self.draft.is_empty() {
                previous.push('\n');
                previous.push_str(&self.draft);
            }
            self.draft = previous;
        }
        self.status = match result {
            Ok(()) => "idle",
            Err(omarchycode::Error::Stopped) => "stopped",
            Err(_) => "failed",
        }
        .into();
    }

    fn decide(&mut self, store: &Store, allow: bool) -> Result<()> {
        if let Some(pending) = &self.request {
            let (width, _) = terminal::size()?;
            ensure!(
                !allow || permission_hint(pending, width).is_some(),
                "Use the CLI to review the full request"
            );
            store.decide(self.id, &pending.ticket, allow)?;
            self.request = None;
        }
        Ok(())
    }

    fn send(&mut self, store: Store, tx: SyncSender<Update>) {
        let token = Arc::new(AtomicBool::new(false));
        self.cancel = Some(token.clone());
        let id = self.id;
        let prompt = std::mem::take(&mut self.draft);
        self.reply = format!("\nYou   {prompt}\n{}   ", self.provider);
        thread::spawn(move || {
            if let Some(report) = store.local_command(id, &prompt) {
                let _sent = tx.send(Update::Done(id, Ok(()), None, Some(report)));
                return;
            }
            let mut saved = false;
            let result = store.run_notified(
                id,
                &prompt,
                &token,
                (
                    |_| saved = true,
                    |s| {
                        let event = match s {
                            omarchycode::Output::Permission(req) => {
                                Update::Permission(id, req.cloned())
                            }
                            _ => Update::Text(id, s.display()),
                        };
                        if tx.send(event).is_err() {
                            token.store(true, Ordering::Release);
                        }
                    },
                ),
            );
            let _delivered = tx.send(Update::Done(id, result, (!saved).then_some(prompt), None));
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
        debug_assert!(h >= 3 && w >= 6);
        let status = if self.cancel.is_some() {
            "working"
        } else {
            self.status.as_str()
        };
        let title = format!(
            " {}  /  {}   {status}{}",
            self.provider,
            self.id,
            self.history.label()
        );
        let color = rgb(if active { colors.accent } else { colors.muted });
        queue!(
            out,
            cursor::MoveTo(x, y),
            SetForegroundColor(color),
            Print(clip(&title, w)),
            SetForegroundColor(rgb(colors.text))
        )?;
        let count = usize::from(h.saturating_sub(2));
        let lines = self.history.lines(&self.reply, w, count)?;
        for (i, line) in lines.iter().enumerate() {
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
