//! What is behind the panes: which thread, what is unsent in it, and where
//! that is kept.
use super::{
    App, Exit,
    args::Args,
    live::{Live, Runs},
    load::Loaded,
    page::{self, Leaf},
    queue::Outbox,
    revise::Editing,
    saved::{Kept, Location, MAX_PANES, Shape},
};
use crate::model::{Card, Focus, Page, Pane, PaneKey, State, Write};
use anyhow::{Context, Result, ensure};
use omarchycode::{
    Citation, DraftFile, MAX_FILES, Permission, Reach, Store, Thread,
    away::Origin,
    names,
    seat::{MAX_WAITING, Place, Seat, Unsent},
    threads::Mark,
};
use std::collections::BTreeSet;

/// Agents of this window that can work at once.
pub const MOST_TURNS: usize = 16;

pub struct Slot {
    pub thread: Thread,
    /// Where it really is, when it is on another computer.
    pub origin: Option<Origin>,
    pub files: Vec<DraftFile>,
    pub quotes: Vec<Citation>,
    organizer: bool,
    pub outbox: Outbox,
    pub live: Option<Live>,
    /// Entries that come from the store. What the turn says stands below.
    pub base: usize,
    pub pages: usize,
    pub cursors: Vec<i64>,
    pub last_prompt: Option<i64>,
    /// The turn that ended last, so a slow read does not bring it back.
    pub over: Option<String>,
    pub ask: Option<Permission>,
    pub reach: Reach,
    /// Nothing when another terminal has the thread.
    pub seat: Option<Seat>,
    pub editing: Option<Editing>,
    /// What a local command answered. It is in no store.
    pub report: Option<String>,
    /// How far up the last scroll upwards began.
    pub reached: Option<usize>,
}

impl Slot {
    pub fn id(&self) -> i64 {
        self.thread.id
    }

    /// An agent of this window works on it, here or on another computer.
    pub fn ours(&self) -> bool {
        self.live.as_ref().is_some_and(|l| !l.outside())
    }

    /// What is unsent, whether or not a message is being changed.
    pub fn unsent(&self, pane: &Pane) -> Unsent {
        let draft = self.editing.as_ref().map(|e| &e.before);
        // One on its way elsewhere is only safe once it arrived.
        let leaving = self.live.as_ref().and_then(Live::leaving);
        let queue = leaving.into_iter().chain(self.outbox.items());
        Unsent {
            draft: draft.map_or_else(|| pane.write.text.clone(), |w| w.text.clone()),
            files: self.files.clone(),
            quotes: self.quotes.clone(),
            organizer: self.organizer,
            queue: queue.take(MAX_WAITING).cloned().collect(),
            running: false,
        }
    }

    /// Puts what was unsent back in the pane.
    pub fn fill(&mut self, pane: &mut Pane, unsent: Unsent) {
        pane.write = Write {
            at: unsent.draft.len(),
            text: unsent.draft,
            ..Write::default()
        };
        self.files = unsent.files;
        self.quotes = unsent.quotes;
        self.organizer = unsent.organizer;
        self.outbox = Outbox::new(unsent.queue, unsent.running);
    }

    fn at(&self, pane: &Pane) -> Location {
        // Only as far back as the person reads.
        let back = self.cursors.iter().take(self.pages.saturating_sub(1));
        let mut newer: std::collections::VecDeque<i64> = back.copied().collect();
        let before = if pane.back == 0 {
            newer.clear();
            None
        } else {
            newer.pop_back()
        };
        Location::new(before, newer, pane.back)
    }

    /// What this window's own file keeps of it.
    fn kept(&self, pane: &Pane) -> Kept {
        Kept {
            unsent: self.seat.is_none().then(|| self.unsent(pane)),
            at: self.at(pane),
        }
    }
}

pub fn effort_name(level: &str) -> String {
    if level == "xhigh" {
        return "Extra high".into();
    }
    let mut chars = level.chars();
    chars.next().map_or_else(String::new, |c| {
        format!("{}{}", c.to_uppercase(), chars.as_str())
    })
}

fn blank_card(thread: &Thread) -> Card {
    Card {
        id: thread.id,
        title: thread.title.clone(),
        agent: thread.provider.clone(),
        parent: thread.parent,
        ..Card::default()
    }
}

impl App {
    /// Finds a thread among the panes and among those without one.
    pub fn slot(&mut self, id: i64) -> Option<(&mut Slot, &mut Pane)> {
        if let Some(at) = self.slots.iter().position(|s| s.id() == id) {
            let pane = self.view.screen.panes.get_mut(at)?;
            return self.slots.get_mut(at).map(|slot| (slot, pane));
        }
        let found = self.parked.iter_mut().find(|(slot, _)| slot.id() == id);
        found.map(|(slot, pane)| (slot, pane))
    }

    pub fn active(&mut self) -> Result<(&mut Slot, &mut Pane)> {
        let at = self.view.screen.active;
        let slot = self.slots.get_mut(at);
        slot.zip(self.view.screen.panes.get_mut(at))
            .context("Open a thread first")
    }

    pub fn active_id(&self) -> Result<i64> {
        let slot = self.slots.get(self.view.screen.active);
        slot.map(Slot::id).context("Open a thread first")
    }

    pub fn all(&self) -> impl Iterator<Item = (&Slot, &Pane)> {
        let shown = self.slots.iter().zip(&self.view.screen.panes);
        shown.chain(self.parked.iter().map(|(slot, pane)| (slot, pane)))
    }

    /// Agents that end when this window does.
    pub fn running_here(&self) -> usize {
        self.all()
            .filter(|(s, _)| s.live.as_ref().is_some_and(Live::here))
            .count()
    }

    /// Opens what was asked for, or what the last window had open.
    pub fn restore(&mut self, args: &Args) -> Result<()> {
        let asked = !args.threads.is_empty();
        let ids = if asked {
            let ids = args.threads.iter().map(|a| self.store.thread_argument(a));
            ids.collect::<omarchycode::Result<Vec<i64>>>()?
        } else if self.saved.primary() && !self.left_unsent() {
            self.store.layout()?
        } else {
            self.saved.order().to_vec()
        };
        if ids.is_empty() {
            self.open_any()?;
        }
        for id in ids.into_iter().take(MAX_PANES) {
            if let Err(error) = self.attach(id) {
                if asked {
                    return Err(error.context(format!("Cannot open thread {id}")));
                }
                self.view
                    .say(format!("Cannot restore thread {id}. {error}"));
            }
        }
        ensure!(
            !self.slots.is_empty(),
            "{}. Pass a thread ID to open another pane",
            self.view.notice
        );
        let shape = self.saved.shape();
        self.view.wish.columns = shape.columns;
        self.view.wish.rows = shape.rows;
        self.view.screen.rail.recent = shape.recent;
        if !asked && let Some(at) = self.slots.iter().position(|s| s.id() == shape.focus) {
            self.view.screen.active = at;
            self.view.wish.zoom = shape.zoom && self.slots.len() > 1;
        }
        if args.page != Page::Threads {
            self.open_page(args.page);
        }
        self.reload()?;
        self.changed_pane();
        self.save()?;
        if asked { self.persist() } else { Ok(()) }
    }

    /// A pane of the last window has something unsent, so that one opens again.
    fn left_unsent(&self) -> bool {
        let left = |id: &i64| match self.store.unsent(*id) {
            Ok(unsent) => unsent.is_some_and(|unsent| !unsent.is_empty()),
            Err(_) => true,
        };
        self.saved.written() || self.saved.order().iter().any(left)
    }

    /// The thread used last, or a new one when there is none.
    fn open_any(&mut self) -> Result<()> {
        let snapshot = self.store.snapshot()?;
        let copies = self.store.copies()?.threads;
        let mut own = snapshot.threads.iter();
        match own.find(|t| !copies.contains_key(&t.id)) {
            Some(thread) => self.attach(thread.id),
            None => self.create(None, true),
        }
    }

    /// Reads a thread and gives it what was unsent in it.
    fn make(&mut self, id: i64) -> Result<(Slot, Pane)> {
        let thread = self.store.thread_by_id(id)?;
        let origin = self.store.origin(id)?;
        let (seat, unsent, at) = self.unsent_of(id)?;
        self.last_key = self.last_key.saturating_add(1);
        let mut pane = Pane {
            key: PaneKey(self.last_key),
            thread: id,
            card: blank_card(&thread),
            back: at.offset,
            ..Pane::default()
        };
        let mut slot = Slot {
            thread,
            origin,
            files: Vec::new(),
            quotes: Vec::new(),
            organizer: false,
            outbox: Outbox::default(),
            live: None,
            base: 0,
            pages: at.pages(),
            cursors: Vec::new(),
            last_prompt: None,
            over: None,
            ask: None,
            reach: Reach::default(),
            seat,
            editing: None,
            report: None,
            reached: None,
        };
        slot.fill(&mut pane, unsent);
        Ok((slot, pane))
    }

    /// The place of a thread, what is unsent in it, and how far up the person
    /// was.
    fn unsent_of(&mut self, id: i64) -> Result<(Option<Seat>, Unsent, Location)> {
        // Sitting first keeps anyone else from writing what is read next.
        let mut seat = self.store.sit(Place::Thread(id))?;
        let mut unsent = None;
        if seat.is_some() {
            match self.store.unsent(id) {
                Ok(found) => unsent = found,
                Err(error) => {
                    seat = None;
                    self.view
                        .say(format!("The saved draft cannot be read. {error}"));
                }
            }
        }
        let kept = self.saved.take(id);
        let at = kept.at.clone();
        // Another window's draft goes first, and this one's comes back later.
        let unsent = if let Some(shared) = unsent {
            if kept.unsent.is_some() {
                self.saved.keep(id, kept);
            }
            shared
        } else {
            // The file of this window lets go of it with the next save.
            self.drafts.edited();
            kept.unsent.unwrap_or_default()
        };
        if let Some(seat) = &seat {
            seat.save(&unsent)?;
        }
        Ok((seat, unsent, at))
    }

    /// Opens a thread in a pane of its own.
    pub fn attach(&mut self, id: i64) -> Result<()> {
        ensure!(
            self.slots.len() < MAX_PANES,
            "Four panes open. Close one with alt+w."
        );
        let at = self.slots.len();
        let (slot, pane) = self.bring(id)?;
        self.slots.push(slot);
        self.view.screen.panes.push(pane);
        self.view.screen.active = at;
        self.view.wish.zoom = false;
        self.opened(id);
        Ok(())
    }

    /// The thread, from where it was left in this window or from the store.
    fn bring(&mut self, id: i64) -> Result<(Slot, Pane)> {
        ensure!(!self.slots.iter().any(|s| s.id() == id), "Already open");
        if let Some(at) = self.parked.iter().position(|(s, _)| s.id() == id) {
            return Ok(self.parked.remove(at));
        }
        let (mut slot, mut pane) = self.make(id)?;
        let mut calls = page::Calls::default();
        let leaf = page::read(&self.store, id, slot.pages, &mut calls)?;
        self.apply(&mut slot, &mut pane, leaf);
        Ok((slot, pane))
    }

    fn opened(&mut self, id: i64) {
        self.view.settle();
        self.far.look_again(id);
        self.seen(id);
        self.changed_pane();
        self.loader.beside(id);
    }

    /// The person has a thread in front of them.
    pub fn seen(&mut self, id: i64) {
        // A thread that nobody has to read is not worth a word.
        let _read = self.store.mark_thread(id, Mark::Unread(false));
    }

    /// Opens a thread in the pane in use, or beside it.
    pub fn open(&mut self, id: i64, beside: bool) -> Result<()> {
        if self.view.screen.page != Page::Threads {
            self.close_page();
        }
        self.view.screen.focus = Focus::Write;
        self.view.wish.called = None;
        if let Some(at) = self.slots.iter().position(|s| s.id() == id) {
            self.view.screen.active = at;
            self.seen(id);
            self.changed_pane();
            return Ok(());
        }
        if beside || self.slots.is_empty() {
            self.attach(id)?;
            return self.persist();
        }
        let at = self.view.screen.active;
        self.save()?;
        let (slot, pane) = self.bring(id)?;
        let old = self.slots.get_mut(at).context("Missing pane")?;
        let old_pane = self.view.screen.panes.get_mut(at).context("Missing pane")?;
        let old = std::mem::replace(old, slot);
        let old_pane = std::mem::replace(old_pane, pane);
        self.put_away(old, old_pane);
        self.opened(id);
        self.persist()
    }

    /// A thread leaves its pane. One that still has something to do goes on
    /// without it, everything else is on disk already.
    fn put_away(&mut self, slot: Slot, pane: Pane) {
        if slot.ours() || slot.outbox.running() {
            self.parked.push((slot, pane));
        } else {
            self.drop_slot(slot, &pane);
        }
    }

    fn drop_slot(&mut self, slot: Slot, pane: &Pane) {
        let id = slot.id();
        let empty = slot.unsent(pane).is_empty();
        if slot.seat.is_none() {
            self.saved.keep(id, slot.kept(pane));
        }
        drop(slot);
        if empty && let Err(error) = self.store.discard_blank(id) {
            self.view.say(error.to_string());
        }
    }

    /// Lets go of parked threads that are done.
    pub fn sweep(&mut self) {
        if self.parked.is_empty() || self.save().is_err() {
            return;
        }
        let parked = std::mem::take(&mut self.parked);
        for (slot, pane) in parked {
            self.put_away(slot, pane);
        }
    }

    /// A new thread in this project, or in the one of the pane in use.
    pub fn create(&mut self, project: Option<i64>, beside: bool) -> Result<()> {
        let snapshot = self.store.snapshot()?;
        let current = self.slots.get(self.view.screen.active);
        let current = current.filter(|s| s.origin.is_none());
        let project = project
            .or_else(|| current.map(|s| s.thread.project))
            .or_else(|| snapshot.projects.first().map(|p| p.id))
            .unwrap_or(1);
        let settled = self.store.settings()?.provider;
        let known = |name: &String| snapshot.providers.iter().any(|p| p.name == *name);
        let provider = settled
            .filter(known)
            .or_else(|| current.map(|s| s.thread.provider.clone()).filter(known))
            .or_else(|| snapshot.providers.first().map(|p| p.name.clone()))
            .context("Enable a provider")?;
        self.start(project, &provider, None, beside)
    }

    pub fn start(
        &mut self,
        project: i64,
        provider: &str,
        parent: Option<i64>,
        beside: bool,
    ) -> Result<()> {
        ensure!(
            !beside || self.slots.len() < MAX_PANES,
            "Four panes open. Close one with alt+w."
        );
        let id = self.store.thread(project, provider, parent)?;
        self.open(id, beside)
    }

    pub fn close_pane(&mut self, key: Option<PaneKey>) -> Result<()> {
        if let Some(key) = key {
            let mut panes = self.view.screen.panes.iter();
            self.view.screen.active = panes.position(|p| p.key == key).context("Missing pane")?;
        }
        if self.slots.len() <= 1 {
            self.stop_all();
            return Ok(());
        }
        // What is unsent stays with the thread.
        self.save()?;
        self.remove(self.view.screen.active);
        self.persist()
    }

    /// Takes a pane away without asking.
    pub fn remove(&mut self, at: usize) {
        if at >= self.slots.len() || at >= self.view.screen.panes.len() {
            return;
        }
        let slot = self.slots.remove(at);
        let pane = self.view.screen.panes.remove(at);
        self.put_away(slot, pane);
        let active = &mut self.view.screen.active;
        if *active >= at {
            *active = active.saturating_sub(1);
        }
        self.view.settle();
        self.changed_pane();
    }

    /// Another thread is in front of the person.
    pub fn changed_pane(&mut self) {
        self.view.selection = None;
        self.view.forget();
        self.clear_aside();
        self.fill_cards();
        if let Ok(id) = self.active_id() {
            self.loader.beside(id);
        }
    }

    /// Remembers which panes are open, for the next window.
    pub fn persist(&self) -> Result<()> {
        if self.saved.primary() {
            let ids: Vec<i64> = self.slots.iter().map(Slot::id).collect();
            self.store.save_layout(&ids)?;
        }
        Ok(())
    }

    /// Everything unsent is on disk when this returns.
    pub fn save(&self) -> Result<()> {
        for (slot, pane) in self.all() {
            if let Some(seat) = &slot.seat {
                let mut unsent = slot.unsent(pane);
                unsent.running = false;
                seat.save(&unsent)?;
            }
        }
        let active = self.slots.get(self.view.screen.active);
        let shape = Shape {
            focus: active.context("No active pane")?.id(),
            zoom: self.view.wish.zoom,
            columns: self.view.wish.columns,
            rows: self.view.wish.rows,
            recent: self.view.screen.rail.recent,
        };
        let panes = self.slots.iter().zip(&self.view.screen.panes);
        let panes = panes.map(|(slot, pane)| (slot.id(), slot.kept(pane)));
        self.saved.save(shape, panes.collect())?;
        self.drafts.saved();
        Ok(())
    }

    /// Saves after a pause in the typing. True when it has something to say.
    pub fn save_due(&mut self) -> bool {
        const WARNING: &str = "Draft changes are only in this terminal. Retrying.";
        if !self.drafts.wait().is_some_and(|wait| wait.is_zero()) {
            return false;
        }
        if let Err(error) = self.save() {
            self.drafts.failed();
            self.view.say(format!("{WARNING} {error}"));
            return true;
        }
        if self.view.notice.starts_with(WARNING) {
            self.view.notice.clear();
            return true;
        }
        false
    }

    pub fn edited(&mut self) {
        self.drafts.edited();
    }

    /// Reads the list and every open thread again.
    pub fn reload(&mut self) -> Result<()> {
        let settings = self.store.settings()?;
        self.view.look = self.ground.look(omarchycode::palette(&settings.theme));
        self.loader.board(self.written());
        for slot in self.slots.iter().chain(self.parked.iter().map(|(s, _)| s)) {
            self.loader.leaf(slot.id(), slot.pages);
        }
        Ok(())
    }

    /// Threads with something unsent in this window.
    pub fn written(&self) -> BTreeSet<i64> {
        let all = self.all();
        let written = all.filter(|(slot, pane)| !slot.unsent(pane).is_empty());
        written.map(|(slot, _)| slot.id()).collect()
    }

    pub fn accept(&mut self, loaded: Loaded) -> Result<()> {
        match loaded {
            Loaded::Board(board) => {
                self.board = *board?;
                self.date();
                self.fill_board();
            }
            Loaded::Leaf(id, leaf) => self.accept_leaf(id, leaf)?,
            Loaded::Beside(id, beside) => {
                if self.active_id().is_ok_and(|open| open == id) {
                    self.fill_beside(*beside);
                }
            }
        }
        Ok(())
    }

    fn accept_leaf(&mut self, id: i64, leaf: Result<Box<Leaf>>) -> Result<()> {
        let leaf = match leaf {
            Ok(leaf) => *leaf,
            Err(_) if self.store.thread_deleted(id).unwrap_or(false) => return self.gone(id),
            Err(error) => return Err(error),
        };
        let shown = self.slots.iter().position(|s| s.id() == id);
        // It is taken out for a moment, so the rest can be used beside it.
        if let Some(at) = shown {
            let mut slots = std::mem::take(&mut self.slots);
            let mut panes = std::mem::take(&mut self.view.screen.panes);
            if let Some((slot, pane)) = slots.get_mut(at).zip(panes.get_mut(at)) {
                self.apply(slot, pane, leaf);
            }
            self.slots = slots;
            self.view.screen.panes = panes;
        } else if let Some(at) = self.parked.iter().position(|(s, _)| s.id() == id) {
            let (mut slot, mut pane) = self.parked.remove(at);
            self.apply(&mut slot, &mut pane, leaf);
            self.parked.push((slot, pane));
        }
        self.sweep();
        self.fill_cards();
        Ok(())
    }

    /// Someone deleted a thread that is open here.
    fn gone(&mut self, id: i64) -> Result<()> {
        let Some(at) = self.slots.iter().position(|s| s.id() == id) else {
            self.parked.retain(|(s, _)| s.id() != id);
            return Ok(());
        };
        if self.slots.len() == 1 {
            self.create(None, true)?;
        }
        self.remove(at);
        self.view.say("This thread was deleted");
        self.persist()
    }

    /// Puts what was read in the pane, under what the turn says now.
    fn apply(&mut self, slot: &mut Slot, pane: &mut Pane, leaf: Leaf) {
        let turn = leaf.turn.turn.clone();
        let running = leaf.turn.running() && slot.origin.is_none();
        if running && turn.is_some() && turn == slot.over {
            // Read before that turn ended here. The next read is on its way.
            return;
        }
        self.follow(slot, &leaf);
        if let Some(live) = &mut slot.live
            && running
            && live.turn == turn
        {
            live.sent = None;
        }
        let mut entries = leaf.entries;
        page::keep_open(&pane.entries, &mut entries);
        slot.base = entries.len();
        pane.entries = entries;
        pane.older = leaf.older;
        slot.pages = leaf.pages;
        slot.cursors = leaf.cursors;
        slot.last_prompt = leaf.last_prompt;
        slot.ask = leaf.permission;
        slot.reach = leaf.reach;
        let model = leaf.thread.model.as_deref();
        pane.model = model.map_or_else(|| leaf.thread.provider.clone(), names::model_name);
        pane.effort = leaf.thread.effort.as_deref().map(effort_name);
        pane.access = if slot.origin.is_some() {
            String::new()
        } else {
            crate::over::access_name(leaf.reach).to_owned()
        };
        pane.context = leaf.context;
        slot.thread = leaf.thread;
        super::follow::show(slot, pane);
    }

    /// Puts the words of each running turn under its conversation.
    pub fn refresh_tails(&mut self) {
        let names = &self.board.computers;
        for (slot, pane) in self.slots.iter_mut().zip(&mut self.view.screen.panes) {
            super::follow::show(slot, pane);
            pane.queue = slot.outbox.lines();
            let name = slot.origin.as_ref().and_then(|o| names.get(&o.device));
            pane.doubts = slot.outbox.doubts(name.map(String::as_str));
            pane.held = !pane.queue.is_empty() && !slot.outbox.running();
            let quotes = slot.quotes.iter().map(|q| format!("“{}”", short(&q.text)));
            pane.write.files = slot
                .files
                .iter()
                .map(|f| f.name.clone())
                .chain(quotes)
                .collect();
        }
    }

    pub fn stop_all(&mut self) {
        if self.exit == Exit::Open {
            self.exit = Exit::Requested;
        }
        let shown = self.slots.iter_mut();
        for slot in shown.chain(self.parked.iter_mut().map(|(slot, _)| slot)) {
            slot.outbox.pause();
            if let Some(live) = &mut slot.live {
                match &live.runs {
                    Runs::Here(_) => live.stop(),
                    // The agent there works on without this window. A message
                    // that just left still gets its moment to arrive.
                    Runs::There(wish) if live.leaving().is_none() => {
                        wish.store(super::live::LEAVE, std::sync::atomic::Ordering::Release);
                    }
                    Runs::There(_) | Runs::Outside => {}
                }
            }
        }
    }

    /// The desktop asks for threads that are open here.
    pub fn wanted(&mut self) -> Result<()> {
        if self.seat.as_ref().is_some_and(Seat::wanted) {
            self.close_page();
        }
        let ids: Vec<i64> = self
            .all()
            .filter(|(s, _)| s.seat.as_ref().is_some_and(Seat::wanted))
            .map(|(s, _)| s.id())
            .collect();
        for id in ids {
            self.hand_back(id)?;
        }
        Ok(())
    }

    fn hand_back(&mut self, id: i64) -> Result<()> {
        let Some((slot, _)) = self.slot(id) else {
            return Ok(());
        };
        if slot.live.as_ref().is_some_and(Live::here) {
            // The turn ends with this process, so the thread stays.
            if let Some(seat) = &slot.seat {
                seat.refuse()?;
            }
            return Ok(());
        }
        slot.outbox.pause();
        self.part_with(id);
        self.save()?;
        self.let_go(id);
        Ok(())
    }

    /// Closes the pane of a thread that is somewhere else now.
    pub fn let_go(&mut self, id: i64) {
        if let Some((slot, _)) = self.slot(id) {
            if let Some(live) = &slot.live
                && let Runs::There(wish) = &live.runs
            {
                wish.store(super::live::LEAVE, std::sync::atomic::Ordering::Release);
            }
            slot.live = None;
            slot.seat = None;
            slot.files.clear();
            slot.quotes.clear();
            slot.outbox = Outbox::default();
        }
        if let Some((_, pane)) = self.slot(id) {
            pane.write = Write::default();
        }
        self.parked.retain(|(slot, _)| slot.id() != id);
        let Some(at) = self.slots.iter().position(|s| s.id() == id) else {
            return;
        };
        if self.slots.len() == 1 {
            self.stop_all();
        } else {
            self.remove(at);
        }
    }

    pub fn attach_file(&mut self, file: DraftFile) -> Result<()> {
        let (slot, _) = self.active()?;
        ensure!(slot.files.len() < MAX_FILES, "Too many attached files");
        slot.files.push(file);
        self.edited();
        Ok(())
    }
}

/// The state a card shows while a turn of this window runs.
pub fn state_of(slot: &Slot, stored: State) -> State {
    match &slot.live {
        Some(live) if live.ask.is_some() => State::Waiting,
        Some(_) => State::Working,
        None => stored,
    }
}

pub fn short(text: &str) -> String {
    let line = text.lines().next().unwrap_or_default();
    let mut out: String = line.chars().take(40).collect();
    if out.len() < text.len() {
        out.push('…');
    }
    out
}

/// The folder a thread works in: its own, or its project's first.
pub fn root(store: &Store, thread: &Thread) -> Option<String> {
    let project = || {
        let snapshot = store.snapshot().ok()?;
        let mut all = snapshot.projects.into_iter();
        all.find(|p| p.id == thread.project)?
            .roots
            .into_iter()
            .next()
    };
    thread.folder.clone().or_else(project)
}
