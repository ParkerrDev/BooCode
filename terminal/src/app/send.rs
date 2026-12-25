//! Sending, queueing and stopping. A message is on disk before a provider can
//! see it, one that was not taken comes back, and a queue holds still as soon
//! as something went wrong.
use super::{
    App, Exit,
    desk::{MOST_TURNS, Slot},
    live::{Live, Runs, Update},
    run::{self, Done, Failure, Told},
};
use crate::model::{Page, Pane, Write};
use anyhow::{Context, Result, ensure};
use omarchycode::{Citation, local_prompt, seat::Waiting};

/// What stands in for words when only files are sent.
const FILES_ONLY: &str = "Review the attached files.";

/// The message in the box, with the quotes above it.
fn compose(slot: &Slot, pane: &Pane) -> Result<Waiting> {
    let mut prompt = Citation::prefix(&slot.quotes)?;
    let typed = &pane.write.text;
    let bare = typed.trim().is_empty() && !slot.files.is_empty() && slot.quotes.is_empty();
    prompt.push_str(if bare { FILES_ONLY } else { typed });
    Ok(Waiting {
        prompt,
        files: slot.files.clone(),
        quotes: slot.quotes.clone(),
        empty_draft: bare.then(|| typed.clone()),
        ..Waiting::default()
    })
}

fn empty(slot: &Slot, pane: &Pane) -> bool {
    pane.write.text.trim().is_empty() && slot.files.is_empty() && slot.quotes.is_empty()
}

fn clear(slot: &mut Slot, pane: &mut Pane) {
    drop(crate::write::take(pane));
    slot.files.clear();
    slot.quotes.clear();
}

/// Puts a message that was not sent where the person finds it: in the box when
/// that is empty, otherwise in front of the queue.
pub fn recover(slot: &mut Slot, pane: &mut Pane, item: Waiting) {
    slot.outbox.pause();
    if pane.write.text.is_empty() && slot.files.is_empty() && slot.quotes.is_empty() {
        let prefix = Citation::prefix(&item.quotes).unwrap_or_default();
        let bare = item.prompt.strip_prefix(&prefix);
        let quoted = bare.is_some();
        let text = bare.map_or_else(|| item.prompt.clone(), str::to_owned);
        let text = item.empty_draft.unwrap_or(text);
        pane.write = Write {
            at: text.len(),
            text,
            ..Write::default()
        };
        slot.files = item.files;
        slot.quotes = if quoted { item.quotes } else { Vec::new() };
    } else {
        slot.outbox.put_back(item);
    }
}

/// Puts the text of a skill in the box, if nothing was written meanwhile.
fn load((slot, pane): (&Slot, &mut Pane), text: String, cancelled: bool) -> &'static str {
    if cancelled || !empty(slot, pane) {
        return "Draft changed or request cancelled. No skill inserted.";
    }
    pane.write = Write {
        at: text.len(),
        text,
        ..Write::default()
    };
    "Skill loaded. Add a request and review before sending."
}

impl App {
    /// Sends what is in the box, now or after the turn that runs.
    pub fn send(&mut self) -> Result<()> {
        let (slot, pane) = self.active()?;
        if slot.editing.is_some() {
            return self.finish_edit();
        }
        if empty(slot, pane) {
            return Ok(());
        }
        if slot.live.is_some() || slot.outbox.next().is_some() {
            return self.enqueue();
        }
        self.submit()
    }

    /// Stops the agent for the message in the box, or for the first that
    /// waits, and sends it as soon as the agent has ended.
    pub fn send_now(&mut self) -> Result<()> {
        let (slot, pane) = self.active()?;
        if slot.editing.is_some() {
            return self.finish_edit();
        }
        let written = !empty(slot, pane);
        if slot.live.is_none() && slot.outbox.next().is_none() {
            ensure!(
                written || slot.outbox.is_empty(),
                "It may have arrived. Choose Send again to send it twice."
            );
            return if written { self.submit() } else { Ok(()) };
        }
        if written {
            self.enqueue()?;
        }
        let (slot, _) = self.active()?;
        let count = slot.outbox.items().len();
        ensure!(count > 0, "Write a message first");
        let first = slot.outbox.next();
        let at = if written {
            count.saturating_sub(1)
        } else {
            first.context("Write a message first")?
        };
        self.waiting(at, crate::act::Waiting::Now)
    }

    pub fn enqueue(&mut self) -> Result<()> {
        let store = self.store.clone();
        let (slot, pane) = self.active()?;
        let mut item = compose(slot, pane)?;
        run::check(&item)?;
        ensure!(
            !local_prompt(&item.prompt),
            "Local commands cannot be queued"
        );
        if slot.origin.is_none() {
            item.delivery = Some(store.delivery_target(slot.id(), &slot.thread.provider)?);
        }
        let busy = slot.live.as_ref().is_some_and(|l| !l.stopping);
        slot.outbox.add(item, busy)?;
        clear(slot, pane);
        self.save_queue()
    }

    /// A change to the queue that is not on disk holds it.
    pub fn save_queue(&mut self) -> Result<()> {
        self.save().map_err(|error| {
            if let Ok((slot, _)) = self.active() {
                slot.outbox.pause();
            }
            error.context("Queue paused. Changes are only in this terminal")
        })
    }

    pub fn submit(&mut self) -> Result<()> {
        let running = self.all().filter(|(s, _)| s.ours()).count();
        ensure!(
            running < MOST_TURNS,
            "Stop a running agent before starting another"
        );
        let store = self.store.clone();
        let (slot, pane) = self.active()?;
        let id = slot.id();
        ensure!(
            slot.outbox.items().len() < omarchycode::seat::MAX_WAITING,
            "Send or remove what waits first"
        );
        let mut item = compose(slot, pane)?;
        run::check(&item)?;
        pane.back = 0;
        if local_prompt(&item.prompt) {
            clear(slot, pane);
            return self.launch(id, item);
        }
        if slot.origin.is_none() {
            item.delivery = Some(store.delivery_target(id, &slot.thread.provider)?);
        }
        // The draft is on disk before the provider can see it.
        self.save().context("Not sent. Could not save the draft.")?;
        let (slot, pane) = self.active()?;
        clear(slot, pane);
        if slot.origin.is_some() {
            return self.launch(id, item);
        }
        if let Err(error) = self.save() {
            let (slot, pane) = self.active()?;
            recover(slot, pane, item);
            return Err(error.context("Not sent. Could not update the session."));
        }
        self.launch(id, item)
    }

    /// Starts the turn, here or on the computer the thread is on.
    pub fn launch(&mut self, id: i64, item: Waiting) -> Result<()> {
        let (store, tx) = (self.store.clone(), self.tx.clone());
        let (slot, _) = self.slot(id).context("This thread is not open")?;
        slot.report = None;
        slot.over = None;
        if slot.origin.is_some() && !local_prompt(&item.prompt) {
            self.launch_there(id, item)?;
        } else {
            slot.live = Some(run::send(store, tx, id, item));
        }
        self.fill_cards();
        Ok(())
    }

    /// The disk has the message as one that may have arrived before it leaves.
    fn launch_there(&mut self, id: i64, item: Waiting) -> Result<()> {
        let (store, tx) = (self.store.clone(), self.tx.clone());
        let (slot, _) = self.slot(id).context("This thread is not open")?;
        slot.live = Some(super::far::ready(&store, id, Some(item.clone())));
        let saved = self.save();
        let (slot, pane) = self.slot(id).context("This thread is not open")?;
        if let Err(error) = saved {
            slot.live = None;
            recover(slot, pane, item);
            return Err(error.context("Not sent. Could not update the session."));
        }
        if let Some(live) = &slot.live {
            super::far::go(store, tx, id, live);
        }
        Ok(())
    }

    pub fn told(&mut self, id: i64, told: Told) -> Result<()> {
        match told {
            Told::Started { source, turn } => return self.started(id, source.as_ref(), turn),
            Told::Done(done) => return self.finish(id, *done),
            Told::Update(update) => {
                self.bell |= matches!(update, Update::Ask(Some(_)));
                let asks = matches!(update, Update::Ask(_));
                if let Some((slot, _)) = self.slot(id)
                    && let Some(live) = &mut slot.live
                {
                    live.update(update);
                }
                if asks {
                    self.fill_cards();
                }
            }
        }
        Ok(())
    }

    fn started(
        &mut self,
        id: i64,
        source: Option<&omarchycode::DeliveryTarget>,
        turn: String,
    ) -> Result<()> {
        let Some((slot, _)) = self.slot(id) else {
            return Ok(());
        };
        let waits = !turn.is_empty() && slot.outbox.follow(source, &turn);
        if let Some(live) = &mut slot.live {
            live.turn = (!turn.is_empty()).then_some(turn);
        }
        let pages = slot.pages;
        self.loader.leaf(id, pages);
        self.loader.board(self.written());
        if waits && let Err(error) = self.save() {
            if let Some((slot, _)) = self.slot(id) {
                slot.outbox.pause();
            }
            return Err(error.context("Queue paused. Changes are only in this terminal"));
        }
        Ok(())
    }

    /// A turn of this window ended.
    pub fn finish(&mut self, id: i64, done: Done) -> Result<()> {
        let open = self.exit == Exit::Open;
        let active = self.active_id().is_ok_and(|a| a == id);
        self.bell = true;
        let Some((slot, pane)) = self.slot(id) else {
            return Ok(());
        };
        super::follow::show(slot, pane);
        // Its words stay until the store has been read again.
        slot.base = pane.entries.len();
        let live = slot.live.take();
        // What this window went on without is in its queue already.
        let gone = |l: &Live| matches!(l.runs, Runs::There(_)) && l.away.is_none();
        let parted = live.as_ref().is_none_or(gone);
        let cancelled = live.as_ref().is_some_and(|l| l.stopping);
        slot.over = live.and_then(|l| l.turn);
        let good = done.result.is_ok();
        let allowed = !cancelled && done.report.is_none() && open && good;
        slot.report = done.report;
        let note = done.draft.map(|text| load((slot, pane), text, cancelled));
        let unsent = done.unsent.filter(|_| !parted);
        let recovered = unsent.is_some();
        if let Some(item) = unsent {
            recover(slot, pane, item);
        }
        let doubtful = done.doubtful.filter(|_| !parted);
        let unsure = doubtful.is_some();
        if let Some((item, doubt)) = doubtful {
            slot.outbox.doubt(item, doubt);
        }
        slot.outbox.finished(allowed);
        let pages = slot.pages;
        self.loader.leaf(id, pages);
        self.loader.board(self.written());
        if active {
            self.seen(id);
            self.loader.beside(id);
        }
        self.far.look_again(id);
        if recovered || unsure || note.is_some() {
            self.save()
                .context("Recovered draft is only in this terminal")?;
        }
        if let Some(note) = note {
            self.view.say(note);
        }
        self.fill_cards();
        match done.result {
            // A late stop belongs to its pane. The words under the pane in
            // use stay.
            Err(Failure::Stopped) if active && self.view.sheet.is_none() => {
                self.view.say("Stopped");
            }
            Err(Failure::Other(why)) => self.view.say(why),
            Ok(()) | Err(Failure::Stopped) => {}
        }
        Ok(())
    }

    /// Sends each thread's next message once its agent is free.
    pub fn release(&mut self) -> bool {
        // Nothing goes while the person reads something in front of it.
        let covered = self.view.sheet.is_some()
            || self.view.screen.page != Page::Threads
            || !self.view.fits();
        if self.exit != Exit::Open || covered {
            return false;
        }
        let mut ready = Vec::new();
        let shown = self.slots.iter_mut();
        for slot in shown.chain(self.parked.iter_mut().map(|(slot, _)| slot)) {
            if slot.live.is_none() && slot.outbox.due() {
                ready.push(slot.id());
            }
        }
        for id in &ready {
            if let Err(error) = self.dispatch(*id) {
                self.view.say(format!("Queue paused. {error}"));
            }
        }
        !ready.is_empty()
    }

    fn dispatch(&mut self, id: i64) -> Result<()> {
        let store = self.store.clone();
        let (slot, pane) = self.slot(id).context("Missing thread")?;
        let at = slot.outbox.next().context("Empty queue")?;
        let first = slot.outbox.items().get(at).context("Empty queue")?;
        ensure!(
            !first.organizer,
            "Open this thread in the desktop app to organize"
        );
        if slot.origin.is_none() {
            let target = store.delivery_target(id, &slot.thread.provider)?;
            first
                .delivery
                .as_ref()
                .context("Withdraw this older draft and review it before sending")?
                .verify(&target)?;
        }
        pane.back = 0;
        let next = slot.outbox.take(at)?;
        // One for another computer is saved again on its way.
        let there = slot.origin.is_some();
        if !there && let Err(error) = self.save() {
            if let Some((slot, _)) = self.slot(id) {
                slot.outbox.put_back(next);
            }
            return Err(error);
        }
        let (slot, _) = self.slot(id).context("Missing thread")?;
        slot.outbox.go_on();
        self.launch(id, next)
    }

    /// Asks the agent to stop, wherever it runs.
    pub fn stop(&mut self) -> Result<()> {
        let store = self.store.clone();
        let (slot, _) = self.active()?;
        // A message that goes first is the reason for some stops.
        if !slot.outbox.urgent() {
            slot.outbox.pause();
        }
        let id = slot.id();
        let Some(live) = &mut slot.live else {
            return Ok(());
        };
        if matches!(live.runs, Runs::Outside) && !live.stopping {
            store.stop_thread(id)?;
        }
        live.stop();
        self.view.say("Stopping");
        Ok(())
    }

    /// Answers what the agent asks. Only after all of it could be read.
    pub fn answer(&mut self, allow: bool) -> Result<()> {
        let store = self.store.clone();
        let (slot, pane) = self.active()?;
        let Some(asked) = slot.live.as_ref().and_then(|l| l.ask.clone()) else {
            return Ok(());
        };
        ensure!(
            pane.ask.as_ref().is_some_and(|a| a.ticket == asked.ticket),
            "The question changed. Read it again."
        );
        ensure!(
            !allow || crate::write::may_allow(pane),
            "Read all of it before you allow it"
        );
        let id = slot.id();
        if slot.origin.is_some() {
            let turn = slot.live.as_ref().and_then(|l| l.turn.clone());
            let turn = turn.context("Wait a moment for the other computer")?;
            self.decide_there(id, turn, asked.ticket, allow);
            return Ok(());
        }
        store.decide(id, &asked.ticket, allow)?;
        if let Some(live) = &mut slot.live {
            live.ask = None;
        }
        self.fill_cards();
        Ok(())
    }

    /// Whether the agent of the pane in use works.
    pub fn working(&self) -> bool {
        let slot = self.slots.get(self.view.screen.active);
        slot.is_some_and(|s| s.live.as_ref().is_some_and(|l: &Live| !l.stopping))
    }
}
