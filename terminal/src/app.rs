//! The state, the store and the loop.
mod acts;
mod args;
mod board;
mod changes;
mod choose;
mod clock;
mod desk;
mod far;
mod fill;
mod follow;
mod ground;
mod hover;
mod keys;
mod lay;
mod live;
mod load;
mod messages;
mod mouse;
mod page;
mod pages;
mod queue;
mod revise;
mod run;
mod sample;
mod saved;
mod select;
mod send;
mod sheets;
mod steps;
mod term;
#[cfg(test)]
mod tests;
mod versions;
mod view;
mod watch;

use crate::draw::{Canvas, Look};
use anyhow::{Result, bail, ensure};
use board::Board;
use crossterm::{clipboard::CopyToClipboard, queue, terminal};
use desk::Slot;
use load::{Loaded, Loader};
use omarchycode::{DraftSave, Store};
use saved::Saved;
use std::{
    io::{self, IsTerminal as _, Write},
    sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel},
    time::{Duration, Instant},
};
use view::View;

/// Something for the loop to do. Everything that waits for the disk or for
/// another computer runs beside it and comes back as one of these.
pub enum Event {
    Input(io::Result<crossterm::event::Event>),
    /// The system asks the program to end.
    Ended,
    /// Another window changed the store.
    Changed,
    /// The desktop asks for a thread that is open here.
    Wanted,
    Loaded(Loaded),
    Told(i64, run::Told),
    Then(Then),
}

pub type Tx = SyncSender<Event>;
pub type Then = Box<dyn FnOnce(&mut App) -> Result<()> + Send>;

/// How long a closing window waits for messages that just left.
const PARTING: Duration = Duration::from_secs(3);
/// The spinners move this often.
const BEAT: Duration = Duration::from_millis(100);
/// Frames are not closer together than this, however fast an agent writes.
const FRAME: Duration = Duration::from_millis(16);

/// From the first sign of a change, and from the last one.
const NEWS: [Duration; 2] = [Duration::from_millis(20), Duration::from_millis(400)];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Exit {
    Open,
    Requested,
    /// The window is gone. There is nobody to ask any more.
    Disconnected,
}

pub struct App {
    store: Store,
    tx: Tx,
    view: View,
    /// What is behind each pane, in the same order.
    slots: Vec<Slot>,
    /// Threads without a pane that still have something to do.
    parked: Vec<(Slot, crate::model::Pane)>,
    saved: Saved,
    drafts: DraftSave,
    loader: Loader,
    board: Board,
    far: far::State,
    choose: choose::State,
    versions: versions::State,
    seat: Option<omarchycode::seat::Seat>,
    /// What the terminal has behind the window.
    ground: ground::Ground,
    /// The last turn when the palette was opened, for taking it back.
    point: Option<omarchycode::RewindPoint>,
    /// Since when it waits for messages that just left, before it ends.
    parting: Option<Instant>,
    /// What the box with the messages was filled for.
    reading: messages::Reading,
    exit: Exit,
    last_key: u32,
    /// Goes to the terminal's clipboard with the next frame.
    clipboard: Option<String>,
    esc: Option<Instant>,
    quit: Option<Instant>,
    looked: Option<Instant>,
    /// When to read again after another window changed something. Its first
    /// sign comes a moment before the change can be read.
    news: [Option<Instant>; 2],
    beat: Instant,
    minute: Instant,
    /// The terminal has the focus. One that cannot say so always has it.
    present: bool,
    bell: bool,
    /// Enter was pressed before the rows of the box were there: the first is
    /// chosen when they come.
    early: bool,
}

pub fn run(args: &[String]) -> Result<()> {
    let args = args::parse(args)?;
    if args.help {
        let mut out = io::stdout().lock();
        writeln!(out, "{}", args::USAGE)?;
        return Ok(());
    }
    // Before anything is opened or written.
    ensure!(
        io::stdin().is_terminal() && io::stdout().is_terminal(),
        "This runs in a terminal. Start it in one, without a pipe."
    );
    if let Some(name) = &args.sample {
        return sample::run(name);
    }
    let (tx, rx) = sync_channel(256);
    let store = Store::open()?;
    let mut app = App::new(&store, tx.clone())?;
    app.restore(&args)?;
    store.monitor_actions();
    // Without a watcher it still works, and says so.
    let watched = watch::watch(&store, tx.clone());
    let bell = match &watched {
        Ok((_, bell)) => bell.clone(),
        Err(error) => {
            app.view
                .say(format!("Other windows are not followed. {error}"));
            watch::Bell::default()
        }
    };
    let term = term::Term::enter()?;
    app.stand_on(ground::Ground::ask(&tx))?;
    term::heed(tx.clone())?;
    term::listen(tx);
    let result = app.interact(&rx, &bell);
    drop(term);
    result
}

/// What this computer is called.
fn computer() -> String {
    let url = omarchycode_remote::local_name().unwrap_or_default();
    let host = url.strip_prefix("https://").unwrap_or(&url);
    let host = host.strip_suffix(".local").unwrap_or(host);
    if host.is_empty() {
        "This computer"
    } else {
        host
    }
    .to_owned()
}

/// Where the pointer went, when that is all that happened.
fn pointer(event: &Event) -> Option<(u16, u16)> {
    use crossterm::event::{Event::Mouse, MouseEventKind::Moved};
    match event {
        Event::Input(Ok(Mouse(m))) if m.kind == Moved => Some((m.column, m.row)),
        _ => None,
    }
}

/// What a person writes shows at once, not with the next frame.
fn written(event: &Event) -> bool {
    use crossterm::event::Event::{Key, Paste};
    matches!(event, Event::Input(Ok(Key(_) | Paste(_))))
}

impl App {
    fn new(store: &Store, tx: Tx) -> Result<Self> {
        let look = Look::new(omarchycode::palette(&store.settings()?.theme));
        let saved = Saved::load(store)?;
        let now = Instant::now();
        let mut view = View::new(look);
        view.screen.rail.computer = computer();
        Ok(Self {
            loader: Loader::start(store.clone(), tx.clone()),
            store: store.clone(),
            tx,
            view,
            slots: Vec::new(),
            parked: Vec::new(),
            saved,
            drafts: DraftSave::default(),
            board: Board::default(),
            far: far::State::default(),
            choose: choose::State::default(),
            versions: versions::State::default(),
            seat: None,
            ground: ground::Ground::default(),
            point: None,
            parting: None,
            reading: messages::Reading::default(),
            exit: Exit::Open,
            last_key: 0,
            clipboard: None,
            esc: None,
            quit: None,
            looked: None,
            news: [None; 2],
            beat: now,
            minute: now,
            present: true,
            bell: false,
            early: false,
        })
    }

    /// Colors that fit what the terminal has behind them.
    fn stand_on(&mut self, ground: ground::Ground) -> Result<()> {
        let theme = omarchycode::palette(&self.store.settings()?.theme);
        self.ground = ground;
        self.view.look = ground.look(theme);
        Ok(())
    }

    /// When the loop has to look around although nothing happened. Without
    /// anything that runs or waits it sleeps until the times need new words.
    fn wait(&self) -> Duration {
        let now = Instant::now();
        let until = |at: Instant, every: Duration| {
            let passed = now.saturating_duration_since(at);
            every.saturating_sub(passed)
        };
        let mut wait = until(self.minute, Duration::from_mins(1));
        if self.busy() {
            wait = wait.min(until(self.beat, BEAT));
        }
        if let Some(draft) = self.drafts.wait() {
            wait = wait.min(draft);
        }
        for (at, rest) in self.news.iter().zip(NEWS) {
            wait = wait.min(at.map_or(wait, |at| until(at, rest)));
        }
        for at in [self.esc, self.quit].into_iter().flatten() {
            wait = wait.min(until(at, keys::TWICE));
        }
        if let Some(next) = self.far.wait(&self.slots, self.present) {
            wait = wait.min(next);
        }
        wait.min(self.look_wait())
    }

    /// Something moves on the screen.
    fn busy(&self) -> bool {
        use crate::model::State::Working;
        let cards = &self.view.screen.rail.cards;
        cards.iter().any(|c| c.state == Working) || self.slots.iter().any(|s| s.live.is_some())
    }

    fn interact(&mut self, rx: &Receiver<Event>, bell: &watch::Bell) -> Result<()> {
        self.view.resize(terminal::size()?);
        let mut painted = self.paint(None)?;
        let mut drawn = Instant::now();
        let mut stale = false;
        loop {
            let rest = FRAME.saturating_sub(drawn.elapsed());
            let wait = if stale { rest } else { self.wait() };
            let first = match rx.recv_timeout(wait) {
                Ok(event) => Some(event),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => bail!("The window's events ended"),
            };
            let mut hurry = false;
            for event in first.into_iter().chain(rx.try_iter()).take(256) {
                hurry |= written(&event);
                if matches!(event, Event::Changed) {
                    bell.heard();
                }
                if let Some(at) = pointer(&event) {
                    stale |= self.exit == Exit::Open && self.view.moved(at);
                    continue;
                }
                stale = true;
                if let Err(error) = self.hear(event) {
                    self.view.say(error.to_string());
                }
            }
            stale |= self.tick();
            if self.exit != Exit::Open && self.leave()? {
                return Ok(());
            }
            if stale && (hurry || drawn.elapsed() >= FRAME) {
                painted = self.paint(painted)?;
                drawn = Instant::now();
                stale = false;
            }
        }
    }

    /// What time brings. True when the screen has to be drawn again.
    fn tick(&mut self) -> bool {
        let mut changed = false;
        if self.busy() && self.beat.elapsed() >= BEAT {
            self.beat = Instant::now();
            self.view.screen.beat = self.view.screen.beat.wrapping_add(1);
            self.say_times(true);
            changed = true;
        }
        if self.minute.elapsed() >= Duration::from_mins(1) {
            self.minute = Instant::now();
            self.say_times(false);
            changed = true;
        }
        for at in [&mut self.esc, &mut self.quit] {
            if at.take_if(|at| at.elapsed() >= keys::TWICE).is_some() {
                self.view.notice.clear();
                changed = true;
            }
        }
        changed |= self.read_news();
        changed |= self.look_outside();
        self.look_away();
        changed |= self.release();
        changed | self.save_due()
    }

    /// Reads again what another window changed. True when that failed.
    fn read_news(&mut self) -> bool {
        let mut due = false;
        for (at, rest) in self.news.iter_mut().zip(NEWS) {
            due |= at.take_if(|at| at.elapsed() >= rest).is_some();
        }
        let read = if due { self.reload() } else { Ok(()) };
        if let Err(error) = &read {
            self.view.say(error.to_string());
        }
        read.is_err()
    }

    fn hear(&mut self, event: Event) -> Result<()> {
        match event {
            Event::Input(Ok(event)) => {
                if self.exit == Exit::Open {
                    self.input(event)?;
                    self.search_store()?;
                }
            }
            Event::Input(Err(error)) => {
                self.stop_all();
                self.exit = Exit::Disconnected;
                self.view.say(error.to_string());
            }
            Event::Ended => {
                self.stop_all();
                self.exit = Exit::Disconnected;
            }
            Event::Changed => {
                let [soon, last] = &mut self.news;
                let now = Instant::now();
                soon.get_or_insert(now);
                *last = Some(now);
            }
            Event::Wanted => self.wanted()?,
            Event::Loaded(loaded) => self.accept(loaded)?,
            Event::Told(id, told) => self.told(id, told)?,
            Event::Then(then) => then(self)?,
        }
        self.choose_early()
    }

    /// The rows Enter was pressed for are here now.
    fn choose_early(&mut self) -> Result<()> {
        let ready = self.view.sheet.as_ref().filter(|s| self.early && !s.busy);
        let Some(sheet) = ready else { return Ok(()) };
        let act = sheet.chosen().map(|row| row.act.clone());
        self.early = false;
        act.map_or(Ok(()), |act| self.act(act))
    }

    /// Ends once no agent of this window runs and everything is saved. True
    /// when the loop is over.
    fn leave(&mut self) -> Result<bool> {
        if self.running_here() > 0 {
            return Ok(false);
        }
        if self.on_the_way() {
            let since = self.parting.get_or_insert_with(Instant::now);
            if since.elapsed() < PARTING {
                return Ok(false);
            }
        }
        self.parting = None;
        let all: Vec<i64> = self.all().map(|(slot, _)| slot.id()).collect();
        for id in all {
            self.part_with(id);
        }
        match self.save() {
            Ok(()) => Ok(true),
            Err(error) if self.exit == Exit::Disconnected => Err(error),
            Err(error) => {
                self.exit = Exit::Open;
                self.view
                    .say(format!("Session not saved. {error}. Retry Ctrl+Q"));
                Ok(false)
            }
        }
    }

    /// Runs beside the loop. What it returns is done to the state then.
    fn errand(&self, work: impl FnOnce(&Store) -> Then + Send + 'static) {
        let (store, tx) = (self.store.clone(), self.tx.clone());
        std::thread::spawn(move || {
            // A window that closed meanwhile needs no answer.
            let _heard = tx.send(Event::Then(work(&store)));
        });
    }

    /// Draws what changed since the frame before.
    fn paint(&mut self, before: Option<Canvas>) -> Result<Option<Canvas>> {
        if self.exit == Exit::Disconnected {
            return Ok(before);
        }
        self.refresh_tails();
        let size = terminal::size()?;
        self.view.resize(size);
        let canvas = self.view.draw();
        let mut out = io::stdout().lock();
        let same = before.filter(|b| b.area == canvas.area);
        canvas.flush(same.as_ref(), &mut out)?;
        let canvas = canvas.clone();
        if let Some(text) = self.clipboard.take() {
            queue!(out, CopyToClipboard::to_clipboard_from(text))?;
        }
        if std::mem::take(&mut self.bell) && !self.present {
            out.write_all(b"\x07")?;
        }
        out.flush()?;
        Ok(Some(canvas))
    }
}
