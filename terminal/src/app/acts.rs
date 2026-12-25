//! Carries out what the parts ask for.
use super::{App, clock, desk};
use crate::{
    act::{Act, Waiting},
    model::{Entry, Focus, Page},
    rail, write,
};
use anyhow::{Context, Result, ensure};
use crossterm::event::{KeyEvent, KeyModifiers};
use omarchycode::{
    Reach,
    seat::{self, Place, Seat},
    threads::Mark,
};
use std::{
    path::Path,
    process::{Command, Stdio},
};

impl App {
    pub fn act(&mut self, act: Act) -> Result<()> {
        if matches!(act, Act::Scroll(lines) if lines > 0) && self.at_top() {
            return self.older();
        }
        let before = self.view.screen.active;
        let rest = self.view.act(act);
        if self.view.screen.active != before {
            if let Ok(id) = self.active_id() {
                self.seen(id);
            }
            self.changed_pane();
        }
        let Some(act) = rest else { return Ok(()) };
        self.threads(act)
    }

    /// Scrolling up changed nothing the last time, and there is more.
    fn at_top(&mut self) -> bool {
        let Ok((slot, pane)) = self.active() else {
            return false;
        };
        let same = pane.back > 0 && slot.reached.replace(pane.back) == Some(pane.back);
        same && pane.older
    }

    fn older(&mut self) -> Result<()> {
        let (slot, _) = self.active()?;
        slot.reached = None;
        ensure!(
            slot.pages < super::page::MOST,
            "Search the messages with ctrl+f to find older ones"
        );
        slot.pages = slot.pages.saturating_add(1);
        let (id, pages) = (slot.id(), slot.pages);
        self.loader.leaf(id, pages);
        Ok(())
    }

    /// Threads and panes.
    fn threads(&mut self, act: Act) -> Result<()> {
        match act {
            Act::Quit => self.stop_all(),
            Act::Page(page) => self.open_page(page),
            Act::File(at) => self.open_page_at(Page::Changes, at),
            Act::Days(days) => self.read_usage(days),
            Act::Press(code) => {
                let key = KeyEvent::new(code, KeyModifiers::NONE);
                // A button never presses another one.
                return match self.view.route(key) {
                    Some(Act::Press(_)) | None => Ok(()),
                    Some(act) => self.act(act),
                };
            }
            Act::Open { thread, beside } => return self.open_any_thread(thread, beside),
            Act::New { project } => return self.create(project, false),
            Act::ClosePane(key) => return self.close_pane(Some(key)),
            Act::Step { back } => return self.step(back),
            Act::Start { provider, delegate } => return self.start_with(&provider, delegate),
            Act::Begin {
                device,
                project,
                provider,
            } => self.begin_there(device, project, provider),
            Act::Computer(Some(device)) => self.look_for_offer(device),
            Act::Computer(None) => return self.create(None, false),
            Act::ToDesktop(thread) => return self.show_in_desktop(thread),
            Act::Fork { message, .. } => return self.fork(message),
            Act::Rewind => return self.rewind(),
            Act::Reload => return self.reload(),
            Act::Over(over) => return self.open_sheet(over),
            other => return self.marks(other),
        }
        Ok(())
    }

    /// What is said about a thread in the list.
    fn marks(&mut self, act: Act) -> Result<()> {
        match act {
            Act::Rename { thread, title } => {
                self.own(thread)?;
                self.store.rename_thread(thread, &title)?;
            }
            Act::Settle(thread) => {
                let settled = self.card(thread).is_some_and(|c| c.settled);
                self.mark(thread, Mark::Settle(!settled))?;
                self.view.say(if settled {
                    "In the list again"
                } else {
                    "Settled"
                });
            }
            Act::Snooze { thread, until } => {
                let wake = until.parse::<i64>().ok();
                ensure!(wake.is_some() || until.is_empty(), "Choose another time");
                self.mark(thread, Mark::Snooze(wake))?;
                self.view.say(match wake {
                    Some(at) => format!("Back in {}", clock::wakes(clock::unix(), Some(at))),
                    None => "Snoozed".to_owned(),
                });
            }
            Act::Unread(thread) => self.mark(thread, Mark::Unread(true))?,
            Act::Archive(thread) => {
                self.mark(thread, Mark::Archive(true))?;
                self.view.say("Archived. Find it again with ctrl+k.");
            }
            Act::Pin(_) => self.view.say("BooCode has no pinned threads yet"),
            Act::Reference { thread, link } => return self.copy_reference(thread, link),
            Act::Folder(folder) => return self.set_folder(folder),
            Act::Theme(theme) => {
                let settings = omarchycode::Settings {
                    theme,
                    ..self.store.settings()?
                };
                self.store.save_settings(&settings)?;
            }
            other => return self.chat(other),
        }
        self.reload()
    }

    /// The message being written and what the agent does.
    fn chat(&mut self, act: Act) -> Result<()> {
        match act {
            // Words were put in the box.
            Act::Redraw => self.edited(),
            // Both wait for a turn that runs, as in the desktop app.
            Act::Send { .. } => return self.send(),
            Act::Now => return self.send_now(),
            Act::Stop => return self.stop(),
            Act::Permission { allow } => return self.answer(allow),
            Act::Trust => return self.trust(),
            Act::Model { provider, model } => return self.choose_model(&provider, model),
            Act::Effort(level) => return self.choose_effort(level),
            Act::Access(word) => return self.choose_access(&word),
            Act::Queued { at, what } => return self.waiting(at, what),
            Act::Hold => return self.hold(),
            Act::Reuse { message } => return self.reuse(message),
            Act::Quote(words) => {
                let (_, pane) = self.active()?;
                let told = write::quote(pane, &words);
                self.view.screen.focus = Focus::Write;
                self.edited();
                self.say(told);
            }
            Act::Attach(path) => return self.attach_path(&path),
            Act::Detach(at) => return self.detach(at),
            other => return self.rest(other),
        }
        Ok(())
    }

    fn rest(&mut self, act: Act) -> Result<()> {
        match act {
            Act::Copy(words) => {
                self.clipboard = Some(words);
                self.view.say("Copied");
            }
            Act::Link(url) => return self.follow_link(&url),
            Act::Older => return self.older(),
            Act::Group(group) => rail::turn(&mut self.view.screen.rail, group),
            Act::Revise(message) => return self.revise(message),
            Act::Undo(message) => return self.undo(message, false),
            Act::Redo(message) => return self.undo(message, true),
            Act::Version(id) => return self.show_version(id),
            Act::Capture => return self.capture(),
            // Everything else was done where it is shown.
            _ => {}
        }
        Ok(())
    }

    fn say(&mut self, act: Option<Act>) {
        if let Some(Act::Say(words)) = act {
            self.view.say(words);
        }
    }

    fn card(&self, thread: i64) -> Option<&crate::model::Card> {
        let listed = self.board.cards.iter().chain(&self.board.threads);
        listed.into_iter().find(|c| c.id == thread)
    }

    /// Threads of other computers are changed there.
    fn own(&self, thread: i64) -> Result<()> {
        ensure!(
            thread > 0 && self.store.origin(thread)?.is_none(),
            "Open BooCode on its own computer to change this"
        );
        Ok(())
    }

    fn mark(&self, thread: i64, mark: Mark) -> Result<()> {
        self.own(thread)?;
        self.store.mark_thread(thread, mark)?;
        Ok(())
    }

    /// The next thread of the list. Settled and snoozed ones are passed.
    fn step(&mut self, back: bool) -> Result<()> {
        let open = self.active_id()?;
        let cards = self.board.cards.iter();
        let ids: Vec<i64> = cards
            .filter(|c| c.id == open || !(c.settled || c.snoozed))
            .map(|c| c.id)
            .collect();
        let at = ids.iter().position(|id| *id == open);
        let next = match (at, back) {
            (None, _) => Some(0),
            (Some(at), true) => at.checked_sub(1),
            (Some(at), false) => at.checked_add(1),
        };
        match next.and_then(|at| ids.get(at)) {
            Some(id) => self.open_any_thread(*id, false),
            None => Ok(()),
        }
    }

    fn start_with(&mut self, provider: &str, delegate: bool) -> Result<()> {
        let (slot, _) = self.active()?;
        ensure!(slot.origin.is_none(), "Start it on that computer");
        let (id, project) = (slot.id(), slot.thread.project);
        let parent = slot.thread.parent;
        self.start(
            project,
            provider,
            delegate.then_some(parent.unwrap_or(id)),
            true,
        )
    }

    fn trust(&mut self) -> Result<()> {
        let (slot, pane) = self.active()?;
        ensure!(slot.origin.is_none(), "Allow that on its own computer");
        ensure!(write::may_allow(pane), "Read all of it before you allow it");
        let id = slot.id();
        self.store.set_thread_reach(id, Some(Reach::Sudo))?;
        self.answer(true)
    }

    fn copy_reference(&mut self, thread: i64, link: bool) -> Result<()> {
        use omarchycode::thread_link::Reference;
        let reference = if link {
            Reference::Thread(self.store.thread_link(thread)?)
        } else {
            self.store.thread_reference(thread)?
        };
        self.clipboard = Some(reference.text());
        self.view.say(reference.copied());
        Ok(())
    }

    fn set_folder(&mut self, folder: Option<String>) -> Result<()> {
        let (slot, _) = self.active()?;
        ensure!(
            slot.live.is_none() && slot.outbox.is_empty(),
            "Finish or withdraw queued work before switching folders"
        );
        let id = slot.id();
        self.store.set_folder(id, folder.as_deref())?;
        self.view
            .say(folder.unwrap_or_else(|| "All project folders".into()));
        self.loader.beside(id);
        self.reload()
    }

    /// A link to a thread opens it here. Everything else goes to the browser.
    fn follow_link(&mut self, url: &str) -> Result<()> {
        if let Some(link) = omarchycode::thread_link::ThreadLink::parse(url) {
            let id = self.store.linked_thread(link)?.id;
            return self.open(id, false);
        }
        ensure!(
            url.starts_with("https://") || url.starts_with("http://"),
            "Only web addresses can be opened"
        );
        let program = if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        detached(Command::new(program).arg(url)).context("Cannot open the browser")
    }

    fn show_in_desktop(&mut self, id: i64) -> Result<()> {
        ensure!(id > 0, "Open it here first");
        if self.slot(id).is_none() {
            let link = self.store.thread_link(id)?.url();
            return open_desktop(&link);
        }
        let (slot, _) = self.slot(id).context("Missing thread")?;
        ensure!(
            !slot.live.as_ref().is_some_and(super::live::Live::here),
            "Its agent runs in this window. Wait for it or stop it first."
        );
        slot.outbox.pause();
        self.save()?;
        let link = self.store.thread_link(id)?.url();
        let (slot, _) = self.slot(id).context("Missing thread")?;
        let shown = slot.seat.take().map_or(Ok(false), Seat::to_desktop);
        let shown = shown
            .map_err(Into::into)
            .and_then(|shown| if shown { Ok(()) } else { open_desktop(&link) });
        if shown.is_ok() {
            self.let_go(id);
        } else if let Some(seat) = self.store.sit(Place::Thread(id))?
            && let Some((slot, _)) = self.slot(id)
        {
            // It stays here after all, with its draft.
            slot.seat = Some(seat);
        }
        shown
    }

    /// Every message of the person and the agent, for the box.
    fn reuse(&mut self, message: i64) -> Result<()> {
        let (_, pane) = self.active()?;
        let body = pane.entries.iter().find_map(|entry| match entry {
            Entry::Said { id, body, .. } | Entry::Reply { id, body } if *id == message => {
                Some(body.clone())
            }
            _ => None,
        });
        let body = body.context("This message has gone")?;
        let told = write::insert(pane, &body);
        self.view.screen.focus = Focus::Write;
        self.edited();
        self.say(told);
        Ok(())
    }

    pub fn clear_draft(&mut self) -> Result<()> {
        let store = self.store.clone();
        let (slot, pane) = self.active()?;
        drop(write::take(pane));
        slot.quotes.clear();
        let files = std::mem::take(&mut slot.files);
        self.edited();
        // The files are only let go of once nothing names them.
        self.save()?;
        for file in &files {
            store.discard_file(file)?;
        }
        Ok(())
    }

    fn detach(&mut self, at: usize) -> Result<()> {
        let store = self.store.clone();
        let (slot, _) = self.active()?;
        if at < slot.files.len() {
            let file = slot.files.remove(at);
            self.edited();
            self.save()?;
            store.discard_file(&file)?;
        } else if let Some(at) = at.checked_sub(slot.files.len())
            && at < slot.quotes.len()
        {
            slot.quotes.remove(at);
            self.edited();
        }
        Ok(())
    }

    fn attach_path(&mut self, value: &str) -> Result<()> {
        ensure!(
            !value.is_empty() && !value.chars().any(char::is_control),
            "Enter a file path"
        );
        let store = self.store.clone();
        let (slot, _) = self.active()?;
        ensure!(slot.editing.is_none(), "Finish the change first");
        let home = value.strip_prefix("~/").zip(std::env::home_dir());
        let path = home.map_or_else(|| value.into(), |(rest, home)| home.join(rest));
        let full = if path.is_absolute() {
            path
        } else {
            let root = desk::root(&store, &slot.thread);
            let root = root.context("Choose a working folder or enter an absolute path")?;
            Path::new(&root).join(path)
        };
        let file = store.stage_file(&full)?;
        self.view.say(format!("Attached {}", file.name));
        self.attach_file(file)
    }

    /// A pasted path that names no file is plain text.
    pub fn attach_or_insert(&mut self, path: &str, text: &str) -> Result<()> {
        let home = path.strip_prefix("~/").zip(std::env::home_dir());
        let full = home.map_or_else(|| path.into(), |(rest, home)| home.join(rest));
        if full.is_file() {
            return self.attach_path(path);
        }
        let (_, pane) = self.active()?;
        let told = write::insert(pane, text);
        self.edited();
        self.say(told);
        Ok(())
    }

    /// Changes the line of messages that wait.
    pub fn waiting(&mut self, at: usize, what: Waiting) -> Result<()> {
        let store = self.store.clone();
        let (slot, pane) = self.active()?;
        let before = slot.outbox.items().clone();
        let running = slot.outbox.running();
        match what {
            Waiting::Edit => {
                ensure!(slot.editing.is_none(), "Finish the change first");
                let item = slot.outbox.items().get(at);
                ensure!(
                    item.is_none_or(|item| item.doubt.is_none()),
                    "It may have arrived. Send it again or remove it."
                );
                if !(pane.write.text.is_empty() && slot.files.is_empty() && slot.quotes.is_empty())
                {
                    // The draft stays, and the message its place.
                    return self.reword(at);
                }
                let item: seat::Waiting = slot.outbox.take(at)?;
                super::send::recover(slot, pane, item);
                self.view.screen.focus = Focus::Write;
            }
            Waiting::Drop => {
                let item = slot.outbox.take(at)?;
                if let Err(error) = self.save() {
                    self.active()?.0.outbox.restore(before);
                    return Err(error);
                }
                for file in &item.files {
                    store.discard_file(file)?;
                }
            }
            Waiting::Now => {
                slot.outbox.hurry(at)?;
                if slot.live.is_none() {
                    slot.outbox.arm();
                } else {
                    self.save_queue()?;
                    self.stop()?;
                }
            }
            Waiting::Earlier => slot.outbox.shift(at, true)?,
            Waiting::Later => slot.outbox.shift(at, false)?,
        }
        let (slot, _) = self.active()?;
        if running && what == Waiting::Edit && slot.live.is_some() && !slot.outbox.is_empty() {
            // The others still go after this turn.
            slot.outbox.go_on();
        }
        self.save_queue()?;
        self.fill_queue();
        // The choice goes with the message that moved.
        let moved = match what {
            Waiting::Earlier => at.checked_sub(1),
            Waiting::Later => at.checked_add(1),
            _ => None,
        };
        if let Some((sheet, to)) = self.view.sheet.as_mut().zip(moved) {
            sheet.at = to;
        }
        Ok(())
    }

    fn hold(&mut self) -> Result<()> {
        let (slot, _) = self.active()?;
        ensure!(!slot.outbox.is_empty(), "No messages wait");
        ensure!(
            slot.outbox.next().is_some(),
            "It may have arrived. Send it again or remove it."
        );
        ensure!(slot.editing.is_none(), "Finish the change first");
        let words = if slot.outbox.running() {
            slot.outbox.pause();
            "Queue paused"
        } else if slot.live.is_some() {
            slot.outbox.go_on();
            "The queue goes on after this turn"
        } else {
            slot.outbox.arm();
            "Sending the first message"
        };
        self.view.say(words);
        self.save_queue()
    }

    /// The rows of an open list of waiting messages.
    fn fill_queue(&mut self) {
        self.refresh_tails();
        let pane = self.view.screen.panes.get(self.view.screen.active);
        if let Some(sheet) = &mut self.view.sheet
            && sheet.kind == crate::act::Over::Queue
        {
            match pane.filter(|pane| !pane.queue.is_empty()) {
                Some(pane) => sheet.fill(crate::over::queue(&pane.queue, &pane.doubts).rows),
                None => self.view.sheet = None,
            }
        }
    }
}

/// Starts a program that lives on without this one.
fn detached(command: &mut Command) -> Result<()> {
    let quiet = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut child = quiet.spawn()?;
    std::thread::spawn(move || {
        let _ended = child.wait();
    });
    Ok(())
}

fn open_desktop(link: &str) -> Result<()> {
    let here = std::env::current_exe()?.canonicalize()?;
    let program = here.with_file_name("omarchycode");
    ensure!(program.is_file(), "The desktop app is not installed");
    detached(Command::new(program).args(["open", link])).context("Cannot start the desktop app")
}
