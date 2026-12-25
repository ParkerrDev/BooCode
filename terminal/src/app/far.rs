//! Threads that are on a paired computer. The agent works there, beside its
//! files, and here is a copy that follows it.
use super::{
    App, Event, Tx,
    desk::Slot,
    live::{FOLLOW, LEAVE, Live, Runs, STOP, Update},
    run::{Done, Failure, Told},
};
use crate::{
    act::{Act, Over},
    over::{Row, Sheet},
};
use anyhow::{Context, Result};
use omarchycode::{
    Permission, Store, Tool, ToolState,
    access::Wants,
    away::{Guest, Origin},
    choices::Choice,
    seat::{Doubt, Waiting},
};
use omarchycode_remote::{Choose, Errand, Far, Heard, Said, Stand, SyncProfile, Unsure, Way, Wish};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{
        Arc,
        atomic::{AtomicU8, Ordering},
    },
    time::{Duration, Instant},
};

/// How often an open thread is compared with the one it copies.
const PULSE: Duration = Duration::from_secs(4);
/// The same while the window is behind others, or nobody answered.
const SLOW: Duration = Duration::from_secs(20);
/// How often computers tell each other what they work on.
const LISTS: Duration = Duration::from_secs(30);

#[derive(Default)]
pub struct State {
    /// When a copy is looked at next.
    due: BTreeMap<i64, Instant>,
    asking: BTreeSet<i64>,
    /// Copies whose computer does not answer. It is said once.
    silent: BTreeSet<i64>,
    lists: Option<Instant>,
    trading: bool,
    /// Some computer is paired with this one.
    pub paired: bool,
}

impl State {
    pub fn look_again(&mut self, id: i64) {
        self.due.remove(&id);
    }

    /// Nothing without a paired computer, so the loop can sleep.
    pub fn wait(&self, slots: &[Slot], present: bool) -> Option<Duration> {
        let now = Instant::now();
        let copies = slots.iter().filter(|s| watched(s));
        let copies = copies.filter(|s| !self.asking.contains(&s.id())).map(|s| {
            let due = self.due.get(&s.id());
            due.map_or(Duration::ZERO, |at| at.saturating_duration_since(now))
        });
        let trades = self.paired && present && !self.trading;
        let lists = trades.then(|| {
            let passed = self.lists.map_or(LISTS, |at| at.elapsed());
            LISTS.saturating_sub(passed)
        });
        copies.chain(lists).min()
    }
}

/// A copy with nobody listening to its agent.
fn watched(slot: &Slot) -> bool {
    slot.origin.is_some() && slot.live.is_none()
}

fn visit(store: &Store, device: &str) -> Result<Far> {
    let known = omarchycode_remote::computers(store.directory())?;
    let known = known.into_iter().find(|c| c.id == device);
    let known = known.context("This computer is not paired with it. Pair them again.")?;
    SyncProfile::inspect(&known.path).and_then(|p| p.visit())
}

pub fn reach(store: &Store, copy: i64) -> Result<(Far, Origin)> {
    let at = store.origin(copy)?.context("This thread is not a copy")?;
    Ok((visit(store, &at.device)?, at))
}

fn told(heard: &Heard<'_>) -> Option<Told> {
    Some(Told::Update(match heard {
        Heard::Began(turn) => {
            return Some(Told::Started {
                source: None,
                turn: (*turn).to_owned(),
            });
        }
        Heard::Text(words) => Update::Text((*words).to_owned()),
        Heard::Note(words) => Update::Note((*words).to_owned()),
        Heard::Tool(number, name, done) => {
            let state = if *done {
                ToolState::Completed
            } else {
                ToolState::Running
            };
            let mut tool = Tool::new(name, state);
            tool.number = *number;
            Update::Tool(tool)
        }
        Heard::Ask(ask) => Update::Ask(ask.map(|r| Permission {
            ticket: r.ticket.clone(),
            what: r.what.clone(),
            wants: Wants::Tool,
        })),
        Heard::Copied => return None,
    }))
}

/// A message on its way there, or only listening when there is none. Nothing
/// leaves before [`go`].
pub fn ready(store: &Store, id: i64, input: Option<Waiting>) -> Live {
    let mut live = Live::new(Runs::There(Arc::new(AtomicU8::new(FOLLOW))));
    live.sent = input.as_ref().map(|i| {
        let files = i.files.iter().map(|f| f.name.clone());
        (i.prompt.clone(), files.collect())
    });
    live.away = input.map(|mut item| {
        // This is what the disk has of it until it is known to be there, so a
        // crash never makes it look unsent.
        item.doubt = Some(Doubt {
            after: store.copied_to(id).ok().flatten().unwrap_or_default(),
            why: "The window was closed before it answered.".into(),
        });
        (Way::default(), item)
    });
    live
}

/// Sends it, once it is on disk.
pub fn go(store: Store, tx: Tx, id: i64, live: &Live) {
    let Runs::There(wish) = live.runs.clone() else {
        return;
    };
    let errand = live.away.clone();
    std::thread::spawn(move || {
        let done = work(&store, &tx, id, (errand, &wish));
        let _heard = tx.send(Event::Told(id, Told::Done(Box::new(done))));
    });
}

type Sent = Option<(Way, Waiting)>;

fn work(store: &Store, tx: &Tx, id: i64, (input, wish): (Sent, &AtomicU8)) -> Done {
    let result = converse(store, tx, id, (input.as_ref(), wish));
    let stopped = wish.load(Ordering::Acquire) == STOP;
    let unsure = result
        .as_ref()
        .err()
        .and_then(|e| e.downcast_ref::<Unsure>());
    let unsure = unsure.cloned();
    let mut done = Done::new(match result {
        Ok(said) if said.failed && stopped => Err(Failure::Stopped),
        Ok(said) if said.failed && input.is_some() => Err(Failure::Other(
            "The agent there ended with an error.".to_owned(),
        )),
        Ok(_) => Ok(()),
        Err(_) if unsure.is_some() => Err(Failure::Other(
            "Your message may have arrived. It waits above the box.".to_owned(),
        )),
        Err(error) => Err(Failure::Other(format!("{error:#}"))),
    });
    let Some((way, mut item)) = input else {
        return done;
    };
    let kept = item.doubt.take();
    match way.stand() {
        Stand::Arrived => {}
        // Sent twice is worse than asked once, so only the person sends it
        // again.
        Stand::Sending => {
            let told = unsure.map(|Unsure { after, why }| Doubt { after, why });
            done.doubtful = told.or(kept).map(|doubt| (item, doubt));
        }
        Stand::Waiting | Stand::Here => done.unsent = Some(item),
    }
    done
}

fn converse(
    store: &Store,
    tx: &Tx,
    id: i64,
    (input, wish): (Option<&(Way, Waiting)>, &AtomicU8),
) -> Result<Said> {
    let errand = input.map(|(way, input)| {
        let files = input.files.iter();
        let files = files.map(|f| Ok((f.name.clone(), f.content(store)?)));
        Ok::<_, omarchycode::Error>(Errand {
            prompt: input.prompt.clone(),
            files: files.collect::<omarchycode::Result<_>>()?,
            way: way.clone(),
        })
    });
    let errand = errand.transpose()?;
    let (far, _) = reach(store, id)?;
    let wishes = || match wish.load(Ordering::Acquire) {
        STOP => Wish::Stop,
        LEAVE => Wish::Leave,
        _ => Wish::Follow,
    };
    far.converse((store, id), errand.as_ref(), wishes, |heard| {
        let told = told(&heard);
        let event = told.map_or(Event::Changed, |told| Event::Told(id, told));
        if tx.send(event).is_err() {
            // Nobody listens any more. The agent works on.
            wish.store(LEAVE, Ordering::Release);
        }
    })
}

impl App {
    /// Keeps open copies and the lists of threads in step.
    pub fn look_away(&mut self) {
        self.far.paired = !self.board.computers.is_empty();
        let open: Vec<i64> = self
            .slots
            .iter()
            .filter(|s| watched(s))
            .map(Slot::id)
            .collect();
        self.far.due.retain(|id, _| open.contains(id));
        let now = Instant::now();
        for id in open {
            let due = self.far.due.get(&id).copied();
            if !self.far.asking.contains(&id) && due.is_none_or(|at| at <= now) {
                self.look_at(id, due.is_none());
            }
        }
        self.trade_lists();
    }

    /// Compares one copy with its thread. The first look also asks what it
    /// runs on there.
    fn look_at(&mut self, id: i64, first: bool) {
        self.far.asking.insert(id);
        let doubtful = self.slot(id).map(|(slot, _)| slot.outbox.doubtful());
        self.errand(move |store| {
            let said = reach(store, id).and_then(|(far, at)| {
                let said = far.follow(store, id)?;
                if first || said.changed > 0 {
                    far.dress(store, id, at.thread)?;
                }
                Ok(said)
            });
            let there = |(doubt, prompt): &(Doubt, String)| {
                said.is_ok() && store.arrived(id, doubt.after, prompt).unwrap_or(false)
            };
            let found: Vec<_> = doubtful.into_iter().flatten().filter(there).collect();
            Box::new(move |app| {
                app.heard(id, said);
                app.found_there(id, &found)
            })
        });
    }

    /// Drops messages that did arrive after all.
    fn found_there(&mut self, id: i64, found: &[(Doubt, String)]) -> Result<()> {
        let slot = self.slot(id);
        if slot.is_some_and(|(slot, _)| slot.outbox.found(found)) {
            self.save_queue()?;
        }
        Ok(())
    }

    /// Whether a message leaves for another computer and nobody knows more.
    pub fn on_the_way(&self) -> bool {
        self.all()
            .any(|(s, _)| s.live.as_ref().is_some_and(|l| l.leaving().is_some()))
    }

    /// This window goes on without the message that is on its way. One that
    /// did not leave comes back, any other stays in sight as it may be there.
    pub fn part_with(&mut self, id: i64) {
        let Some((slot, pane)) = self.slot(id) else {
            return;
        };
        let away = slot.live.as_mut().and_then(|live| live.away.take());
        let Some((way, mut item)) = away.filter(|(way, _)| way.stand() != Stand::Arrived) else {
            return;
        };
        let doubt = item.doubt.take();
        if way.hold() {
            super::send::recover(slot, pane, item);
        } else if let Some(doubt) = doubt
            && way.stand() != Stand::Arrived
        {
            slot.outbox.doubt(item, doubt);
        }
    }

    /// Where a message may have gone, in words for the line under it.
    pub fn doubt_words(computer: Option<&str>, doubt: &Doubt) -> String {
        let name = computer.unwrap_or("the other computer");
        format!("It may have arrived on {name}. {}", doubt.why)
    }

    fn heard(&mut self, id: i64, said: Result<Said>) {
        self.far.asking.remove(&id);
        let slow = !self.present || said.is_err();
        let next = Instant::now().checked_add(if slow { SLOW } else { PULSE });
        self.far.due.extend(next.map(|at| (id, at)));
        let (store, tx) = (self.store.clone(), self.tx.clone());
        match said {
            Ok(said) => {
                self.far.silent.remove(&id);
                if let Some((slot, _)) = self.slot(id) {
                    if said.running && slot.live.is_none() {
                        let live = ready(&store, id, None);
                        go(store, tx, id, &live);
                        slot.live = Some(live);
                    }
                    let pages = slot.pages;
                    if said.changed > 0 || said.running {
                        self.loader.leaf(id, pages);
                    }
                }
            }
            Err(error) => {
                if self.far.silent.insert(id) {
                    self.view.say(error.to_string());
                }
            }
        }
    }

    fn trade_lists(&mut self) {
        let rested = self.far.lists.is_none_or(|at| at.elapsed() >= LISTS);
        if !self.far.paired || !self.present || self.far.trading || !rested {
            return;
        }
        self.far.trading = true;
        self.far.lists = Some(Instant::now());
        self.errand(|store| {
            let all = omarchycode_remote::computers(store.directory()).unwrap_or_default();
            for computer in all.iter().take(32) {
                // One that is off is asked again the next time.
                let _off = SyncProfile::inspect(&computer.path).and_then(|p| p.trade_lists(store));
            }
            Box::new(|app| {
                app.far.trading = false;
                app.far.lists = Some(Instant::now());
                Ok(())
            })
        });
    }

    pub fn decide_there(&mut self, id: i64, turn: String, ticket: String, allow: bool) {
        self.errand(move |store| {
            let (sent, asked) = (turn, ticket.clone());
            let done =
                reach(store, id).and_then(|(far, at)| far.decide(at.thread, &sent, &asked, allow));
            Box::new(move |app| {
                done?;
                if let Some((slot, _)) = app.slot(id)
                    && let Some(live) = &mut slot.live
                    && live.ask.as_ref().is_some_and(|a| a.ticket == ticket)
                {
                    live.ask = None;
                }
                app.fill_cards();
                Ok(())
            })
        });
    }

    pub fn choose_there(&mut self, id: i64, choice: &Choice, level: Option<String>) {
        let (provider, model) = (choice.provider.clone(), choice.id.clone());
        let project = self.slot(id).map_or(1, |(slot, _)| slot.thread.project);
        self.errand(move |store| {
            let chosen = reach(store, id).and_then(|(far, at)| {
                far.choose(&Choose {
                    project,
                    thread: Some(at.thread),
                    provider,
                    model: Some(model),
                    level,
                })?;
                far.dress(store, id, at.thread)
            });
            Box::new(move |app| {
                chosen?;
                app.reload()
            })
        });
    }

    /// A thread of the list, which may be on another computer and never
    /// opened here before.
    pub fn open_any_thread(&mut self, id: i64, beside: bool) -> Result<()> {
        if id > 0 {
            return self.open(id, beside);
        }
        let distant = self
            .board
            .distant
            .get(&id)
            .context("This thread has gone")?;
        let thread = &distant.thread;
        let guest = Guest {
            title: thread.title.clone(),
            project: thread.project.clone(),
            provider: thread.provider.clone(),
            loose: thread.loose,
        };
        let copy = self.store.open_copy(&distant.at, &guest)?;
        self.open(copy, beside)
    }

    /// Asks another computer what a thread can start with there.
    pub fn look_for_offer(&mut self, device: String) {
        let mut sheet = Sheet::new(Over::Projects, Vec::new());
        sheet.busy = true;
        self.view.sheet = Some(sheet);
        let wanted = self
            .active()
            .map(|(slot, _)| slot.thread.provider.clone())
            .ok();
        self.errand(move |store| {
            let offer = visit(store, &device).and_then(|far| far.offer());
            Box::new(move |app| {
                let sheet = app.view.sheet.as_mut();
                let Some(sheet) = sheet.filter(|s| s.kind == Over::Projects && s.busy) else {
                    return Ok(());
                };
                sheet.busy = false;
                let offer = match offer {
                    Ok(offer) => offer,
                    Err(error) => {
                        app.view.sheet = None;
                        return Err(error);
                    }
                };
                let same = offer.providers.iter().find(|p| Some(*p) == wanted.as_ref());
                let provider = same.or(offer.providers.first()).cloned();
                let provider =
                    provider.context("It has no agent to start with. Add one in BooCode there.")?;
                let rows = offer.places.into_iter().map(|place| {
                    let name = if place.loose {
                        "No project"
                    } else {
                        &place.name
                    };
                    let act = Act::Begin {
                        device: device.clone(),
                        project: place.id,
                        provider: provider.clone(),
                    };
                    Row::new(name, act)
                });
                sheet.fill(rows.collect());
                Ok(())
            })
        });
    }

    pub fn begin_there(&mut self, device: String, project: i64, provider: String) {
        self.view.say("Starting a thread there");
        self.errand(move |store| {
            let begun = visit(store, &device).and_then(|far| {
                let offer = far.offer()?;
                let mut places = offer.places.into_iter();
                let place = places.find(|p| p.id == project);
                let place = place.context("This project has gone there")?;
                let thread = far.begin(project, &provider)?;
                let guest = Guest {
                    title: "New thread".into(),
                    project: place.name,
                    provider,
                    loose: place.loose,
                };
                Ok(store.open_copy(&Origin { device, thread }, &guest)?)
            });
            Box::new(move |app| {
                app.view.notice.clear();
                app.open(begun?, false)
            })
        });
    }
}
