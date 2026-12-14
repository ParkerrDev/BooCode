mod grid;
mod hold;
mod outbox;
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
use outbox::{Outbox, Pending};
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
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

struct Pane {
    status: String,
    id: i64,
    provider: String,
    project: i64,
    draft: String,
    hold: Option<hold::Hold>,
    files: Vec<omarchycode::DraftFile>,
    outbox: Outbox,
    history: Transcript,
    reply: String,
    request: Option<omarchycode::Permission>,
    cancel: Option<Arc<AtomicBool>>,
    started: Option<String>,
}
struct Desk {
    grid: grid::Grid,
    draft_save: omarchycode::DraftSave,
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

fn skill_draft(store: &Store, id: i64, prompt: &str) -> Option<Update> {
    let words: Vec<_> = prompt.split_whitespace().take(7).collect();
    let ["/brain", "skill", "use", name, rev, "--consent"] = words.as_slice() else {
        return None;
    };
    let op = omarchycode::skills::Op::parse(&["use", name, rev]).ok()?;
    Some(match store.project_skills(id, &op, true) {
        Ok(page) => match page.draft {
            Some(text) => Update::SkillDraft(id, text),
            None => Update::Done(id, Ok(()), None, Some(page.notice)),
        },
        Err(e) => Update::Done(id, Ok(()), None, Some(e.to_string())),
    })
}

enum Update {
    Input(io::Result<Event>),
    LimitsTick,
    Text(i64, String),
    SkillDraft(i64, String),
    Permission(i64, Option<omarchycode::Permission>),
    Started(i64, Option<omarchycode::DeliveryTarget>, String),
    Done(
        i64,
        omarchycode::Result<()>,
        Option<Pending>,
        Option<String>,
    ),
}

pub fn run(store: &Store, args: &[String]) -> Result<()> {
    ensure!(
        args.len() <= grid::MAX_PANES,
        "Open up to four threads at once"
    );
    let (tx, rx) = sync_channel(128);
    let mut desk = Desk::new(store, tx.clone())?;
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
    fn new(store: &Store, tx: SyncSender<Update>) -> Result<Self> {
        Ok(Self {
            grid: grid::Grid::load(store)?,
            draft_save: omarchycode::DraftSave::default(),
            picker: None,
            zoom: false,
            colors: omarchycode::terminal_palette(&store.settings()?.theme),
            prefix: false,
            panes: vec![],
            active: 0,
            store: store.clone(),
            tx,
            notice: String::new(),
            exit: Exit::Open,
        })
    }

    fn receive(&self, rx: &std::sync::mpsc::Receiver<Update>) -> Option<Update> {
        let Some(wait) = self.next_wake() else {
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
            self.release_due();
            self.save_due_draft();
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
        let (entry, history) = self.restore_pane(id)?;
        self.panes.push(Pane {
            id,
            provider: t.provider,
            project: t.project,
            status: t.status,
            draft: entry.draft,
            hold: None,
            files: entry.files,
            outbox: entry.outbox,
            history,
            reply: String::new(),
            request: None,
            cancel: None,
            started: None,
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
            Update::SkillDraft(id, text) => {
                let ready = self.panes.iter().find(|p| p.id == id).is_some_and(|p| {
                    p.draft.is_empty()
                        && p.files.is_empty()
                        && p.cancel
                            .as_ref()
                            .is_some_and(|flag| !flag.load(Ordering::Acquire))
                });
                let mut report = "Skill loaded. Add a request and review before sending.".into();
                if ready && let Some(pane) = self.panes.iter_mut().find(|p| p.id == id) {
                    pane.draft = text;
                } else {
                    report = "Draft changed or request cancelled. No skill inserted.".into();
                }
                self.finish_turn(id, Ok(()), None, Some(report))?;
                self.save()?;
            }
            Update::Text(id, s) => {
                if let Some(p) = self.panes.iter_mut().find(|p| p.id == id) {
                    p.reply.push_str(&s);
                }
            }
            Update::Started(id, source, turn) => {
                let Some(pane) = self.panes.iter_mut().find(|p| p.id == id) else {
                    return Ok(());
                };
                let changed = pane.outbox.follow(source.as_ref(), &turn);
                pane.started = Some(turn);
                if changed && let Err(error) = self.save() {
                    if let Some(p) = self.panes.iter_mut().find(|p| p.id == id) {
                        p.outbox.pause();
                    }
                    return Err(error.context("Queue paused. Changes are only in this terminal"));
                }
            }
            Update::Done(id, result, unsaved, report) => {
                self.finish_turn(id, result, unsaved, report)?;
            }
            Update::Input(_) => {}
        }
        Ok(())
    }
    fn finish_turn(
        &mut self,
        id: i64,
        result: omarchycode::Result<()>,
        unsaved: Option<Pending>,
        report: Option<String>,
    ) -> Result<()> {
        let recovered = unsaved.is_some();
        if let Some(p) = self.panes.iter_mut().find(|p| p.id == id) {
            p.started = None;
            let cancelled = p.cancel.take().is_some_and(|t| t.load(Ordering::Acquire));
            let allowed = !cancelled
                && report.is_none()
                && self.exit == Exit::Open
                && self.picker.is_none()
                && result.is_ok();
            p.request = None;
            p.restore_prompt(unsaved, &result);
            p.outbox.finished(allowed)?;
            p.history.reload(&self.store, id)?;
            p.reply = report.unwrap_or_default();
        }
        if recovered {
            self.save()
                .context("Recovered draft is only in this terminal")?;
        }
        // A late stop belongs to its pane. Keep the active command's warning visible.
        if matches!(result, Err(omarchycode::Error::Stopped))
            && (self.picker.is_some() || self.panes.get(self.active).is_none_or(|p| p.id != id))
        {
            return Ok(());
        }
        result?;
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
        if matches!(event, Event::Resize(..))
            && let Some(menu) = &mut self.picker
        {
            menu.invalidate();
        }
        if self.resize_hint(size).is_some() {
            if let Event::Key(key) = event
                && key.kind == KeyEventKind::Press
            {
                let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
                match key.code {
                    KeyCode::Esc if self.picker.is_some() => self.picker = None,
                    KeyCode::Esc if self.queue_key(key)? => (),
                    KeyCode::Esc => self.escape_turn(),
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
                pane.hold = None;
                pane.draft.push_str(&text);
                self.draft_save.edited();
            }
            Event::Mouse(mouse) if self.picker.is_none() => self.mouse(mouse, size)?,
            _ => (),
        }
        Ok(())
    }

    fn stop(&mut self) {
        self.exit = Exit::Requested;
        for p in self.panes.iter_mut().take(grid::MAX_PANES) {
            p.hold = None;
            p.outbox.pause();
            if let Some(token) = &p.cancel {
                token.store(true, Ordering::Release);
            }
        }
    }
    fn close_pane(&mut self) -> Result<()> {
        let p = self.panes.get(self.active).context("Select a pane")?;
        ensure!(
            p.cancel.is_none() && p.draft.is_empty() && p.files.is_empty() && p.outbox.is_empty(),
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
        if self.queue_key(key)? {
            return Ok(());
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
            KeyCode::Esc => self.escape_turn(),
            KeyCode::Char('c') if ctrl => self.stop_or_clear()?,
            KeyCode::Char('u') if ctrl => self.clear_draft()?,
            KeyCode::Char('t') if ctrl => self.open_picker('a')?,
            KeyCode::Char('w') if ctrl => self.close_pane()?,
            KeyCode::Char('n' | 'd') if ctrl => self.create(key.code == KeyCode::Char('d'))?,
            KeyCode::Char('r') if ctrl => self.reload()?,
            KeyCode::Char(c @ ('k' | 'p' | 'e' | 'l')) if ctrl => self.open_picker(c)?,
            KeyCode::Backspace => {
                p.hold = None;
                if p.draft.pop().is_some() {
                    self.draft_save.edited();
                }
            }
            KeyCode::Char(c)
                if !ctrl
                    && p.draft.len().saturating_add(c.len_utf8())
                        <= omarchycode::MAX_PROMPT_BYTES =>
            {
                p.hold = None;
                p.draft.push(c);
                self.draft_save.edited();
            }
            KeyCode::Enter if p.cancel.is_none() && !p.draft.trim().is_empty() => {
                self.submit_draft()?;
            }
            _ => {}
        }
        Ok(())
    }
    fn reload(&mut self) -> Result<()> {
        self.colors = omarchycode::terminal_palette(&self.store.settings()?.theme);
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
        if let Some(hint) = self.resize_hint((w, h)) {
            queue!(
                out,
                cursor::MoveTo(0, 0),
                SetBackgroundColor(rgb(self.colors.background)),
                SetForegroundColor(rgb(self.colors.text)),
                Clear(ClearType::All),
                Print(clip(hint, w))
            )?;
            if let Some(menu) = &mut self.picker {
                menu.invalidate();
            }
            return Ok(out.flush()?);
        }
        if let Some(picker) = &mut self.picker {
            if let Err(error) = picker.refresh(&self.store) {
                self.notice = error.to_string();
            }
            let hint = if self.notice.is_empty() {
                picker.hint()
            } else {
                &self.notice
            };
            if picker.draw_list(&mut out, (w, h), self.colors, hint)? {
                return Ok(out.flush()?);
            }
            picker.draw(&mut out, (w, h), self.colors, &self.store)?;
        } else {
            queue!(
                out,
                cursor::MoveTo(0, 0),
                SetBackgroundColor(rgb(self.colors.background)),
                SetForegroundColor(rgb(self.colors.text)),
                Clear(ClearType::All)
            )?;
            for (position, rect) in self.geometry((w, h))? {
                if let Some(pane) = self.panes.get_mut(position) {
                    pane.draw(&mut out, rect, position == self.active, self.colors)?;
                }
            }
        }
        let hint = self.hint(w);
        queue!(
            out,
            cursor::MoveTo(0, h.saturating_sub(1)),
            Print(fit(&hint, w))
        )?;
        out.flush()?;
        Ok(())
    }

    fn hint(&self, w: u16) -> String {
        let active = self.panes.get(self.active);
        let hint = if let Some(request) =
            self.panes.get(self.active).and_then(|p| p.request.as_ref())
            && self.picker.is_none()
        {
            &permission_hint(request, w).unwrap_or_else(|| {
                " Alt+N deny   Review the full request with tasto permission THREAD".into()
            })
        } else if self.picker.is_none()
            && self
                .panes
                .get(self.active)
                .is_some_and(|p| p.hold.is_some())
        {
            " Esc undo send   Enter send now   Typing cancels send"
        } else if !self.notice.is_empty() {
            &self.notice
        } else if let Some(picker) = &self.picker {
            picker.hint()
        } else if self.prefix {
            "  % split   1-4 select   o next   z zoom   Arrows resize   0 reset   PgUp/PgDn history   Esc cancel"
        } else if let Some(pane) = active.filter(|p| !p.outbox.is_empty()) {
            pane.outbox.hint()
        } else if active.is_some_and(|p| p.cancel.is_some()) {
            " Enter queue follow-up   ^T attach   ^C stop   Tab switch   ^Q quit"
        } else {
            " ^B panes   ^K commands   ^T attach   ^E edit   ^P prompts   ^L limits   Tab switch   ^N split   ^D delegate   ^Z zoom   ^C stop   ^Q quit   /brain help   /github help"
        };
        hint.to_string()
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
    fn restore_prompt(&mut self, unsaved: Option<Pending>, result: &omarchycode::Result<()>) {
        if let Some(previous) = unsaved {
            self.recover(previous);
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

    fn send_input(&mut self, store: Store, tx: SyncSender<Update>, input: Pending) {
        let Pending {
            prompt,
            files,
            target,
        } = input;
        let token = Arc::new(AtomicBool::new(false));
        self.cancel = Some(token.clone());
        let id = self.id;
        self.history.reset_reply();
        self.reply = format!("\nYou   {prompt}\n{}   ", self.provider);
        thread::spawn(move || {
            if let Some(event) = skill_draft(&store, id, &prompt) {
                let _sent = tx.send(event);
                return;
            }
            if let Some(report) = store.local_command(id, &prompt) {
                let _sent = tx.send(Update::Done(id, Ok(()), None, Some(report)));
                return;
            }
            let mut saved = false;
            let result = store.run_for(
                (id, target.as_ref()),
                (&prompt, &files, &[]),
                &token,
                (
                    |turn| {
                        saved = true;
                        let _sent = tx.send(Update::Started(id, target.clone(), turn));
                    },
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
            let _delivered = tx.send(Update::Done(
                id,
                result,
                (!saved).then_some(Pending {
                    prompt,
                    target,
                    files,
                }),
                None,
            ));
        });
    }
    fn title(&self) -> String {
        let status = if self.hold.is_some() {
            "sending soon"
        } else if self.cancel.is_some() {
            "working"
        } else {
            self.status.as_str()
        };
        format!(
            " {}  /  {}   {status}{}{}",
            self.provider,
            self.id,
            self.history.label(),
            if self.files.is_empty() {
                String::new()
            } else {
                format!("   {} attached", self.files.len())
            }
        )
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
        let title = self.title();
        let color = rgb(if active { colors.accent } else { colors.muted });
        queue!(
            out,
            cursor::MoveTo(x, y),
            SetForegroundColor(color),
            Print(clip(&title, w)),
            SetForegroundColor(rgb(colors.text))
        )?;
        let preview = self.outbox.preview(w);
        let draft = draft_rows(&self.draft, w, h, active);
        let start = h.saturating_sub(u16::try_from(draft.len())?);
        let count =
            usize::from(start.saturating_sub(1)).saturating_sub(usize::from(preview.is_some()));
        let lines = self.history.lines(&self.reply, w, count)?;
        for (i, line) in lines.iter().enumerate() {
            let offset = u16::try_from(i)?;
            queue!(
                out,
                cursor::MoveTo(x, y.saturating_add(1).saturating_add(offset)),
                Print(line)
            )?;
        }
        if let Some(line) = preview {
            queue!(
                out,
                cursor::MoveTo(x, y.saturating_add(start.saturating_sub(1))),
                SetForegroundColor(color),
                Print(line)
            )?;
        }
        queue!(out, SetForegroundColor(color))?;
        for (i, line) in draft.into_iter().enumerate() {
            let row = y.saturating_add(start).saturating_add(u16::try_from(i)?);
            queue!(out, cursor::MoveTo(x, row), Print(line))?;
        }
        queue!(out, SetForegroundColor(rgb(colors.text)))?;
        Ok(())
    }
}

fn draft_rows(draft: &str, width: u16, height: u16, active: bool) -> Vec<String> {
    let rows = wrap("", draft, width.saturating_sub(4));
    let limit = usize::from((height / 2).clamp(1, 10));
    let first = rows.len().saturating_sub(limit);
    let last = rows.len().saturating_sub(1);
    rows.into_iter()
        .enumerate()
        .skip(first)
        .take(limit)
        .map(|(i, line)| {
            let prefix = if i == first && i > 0 {
                "…"
            } else if i == last {
                ">"
            } else {
                "│"
            };
            let cursor = if active && i == last { "▏" } else { "" };
            format!("{prefix} {line}{cursor}")
        })
        .collect()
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
/// The items of a key hint (separated by three spaces) that fit in `width`
/// columns, whole and in their order. The way out (quit, Esc) is placed
/// first so it stays on screen in a narrow terminal. A hint that is not a
/// list of items is clipped.
fn fit(hint: &str, width: u16) -> String {
    let budget = usize::from(width);
    if hint.width() <= budget {
        return hint.to_owned();
    }
    let items: Vec<&str> = hint
        .trim_start()
        .split("   ")
        .filter(|item| !item.is_empty())
        .take(64)
        .collect();
    let exit = items
        .iter()
        .rposition(|item| item.contains("quit") || item.starts_with("Esc"));
    // One leading space, then three between items: each item costs its
    // width plus three, and the whole line two less than the sum.
    let mut left = budget.saturating_add(2);
    let mut keep = vec![false; items.len()];
    let order = exit
        .into_iter()
        .chain((0..items.len()).filter(|i| Some(*i) != exit));
    for i in order {
        let cost = items
            .get(i)
            .map_or(usize::MAX, |item| item.width().saturating_add(3));
        match (left.checked_sub(cost), keep.get_mut(i)) {
            (Some(rest), Some(slot)) => {
                *slot = true;
                left = rest;
            }
            _ if Some(i) == exit => {}
            _ => break,
        }
    }
    let kept: Vec<&str> = items
        .iter()
        .zip(&keep)
        .filter_map(|(item, k)| k.then_some(*item))
        .collect();
    if items.len() < 2 || kept.is_empty() {
        return clip(hint, width);
    }
    format!(" {}", kept.join("   "))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn late_stop_keeps_the_active_panes_warning() -> Result<()> {
        let dir = tempfile::tempdir()?;
        std::fs::write(
            dir.path().join("providers.json"),
            r#"[{"name":"Echo","command":"cat"}]"#,
        )?;
        let (tx, _rx) = sync_channel(8);
        let mut desk = Desk::new(&Store::at(dir.path())?, tx)?;
        desk.create(false)?;
        desk.create(false)?;
        desk.notice = "The conversation changed.".into();
        let stopped = |id| Update::Done(id, Err(omarchycode::Error::Stopped), None, None);
        desk.apply(stopped(1))?;
        assert_eq!(desk.panes.first().context("first pane")?.status, "stopped");
        assert_eq!(desk.notice, "The conversation changed.");
        desk.open_picker('k')?;
        desk.apply(stopped(2))?;
        assert_eq!(desk.notice, "The conversation changed.");
        desk.picker = None;
        assert!(desk.apply(stopped(2)).is_err());
        Ok(())
    }

    #[test]
    fn key_hints_keep_whole_words_and_the_way_out_at_80_columns() -> Result<()> {
        let dir = tempfile::tempdir()?;
        std::fs::write(
            dir.path().join("providers.json"),
            r#"[{"name":"Echo","command":"cat"}]"#,
        )?;
        let (tx, _rx) = sync_channel(8);
        let mut desk = Desk::new(&Store::at(dir.path())?, tx)?;
        desk.create(false)?;
        let mut hints = vec![desk.hint(80)];
        desk.prefix = true;
        hints.push(desk.hint(80));
        desk.prefix = false;
        desk.open_picker('k')?;
        hints.push(desk.hint(80));
        for hint in hints {
            let line = fit(&hint, 80);
            assert!(line.width() <= 80, "{line}");
            let shown: Vec<&str> = line.trim_start().split("   ").collect();
            for item in &shown {
                assert!(hint.contains(item), "cut item {item:?} in {line:?}");
            }
            if hint.contains("quit") || hint.contains("Esc") {
                assert!(
                    shown
                        .iter()
                        .any(|i| i.contains("quit") || i.starts_with("Esc")),
                    "no way out in {line:?}"
                );
            }
        }
        let default = fit(
            &Desk::new(&Store::at(dir.path())?, sync_channel(1).0)?.hint(80),
            80,
        );
        assert!(default.starts_with(" ^B panes   ^K commands"), "{default}");
        assert!(default.ends_with("^Q quit"), "{default}");
        assert_eq!(fit(" A note with no items at all", 10), " A note wi");
        Ok(())
    }
}
