//! Input to kern/send/freeze.py. Insert the private methods at the marked
//! boundaries and run them with one pane, no filesystem store and no workers.
use anyhow::{Context, Result, ensure};
use omarchycode::{DeliveryTarget, SEND_GRACE};
use serde::{Deserialize, Serialize};
use std::{collections::VecDeque, fmt::Write, fs, path::Path, time::Duration};

fn destination(after: i64) -> DeliveryTarget {
    let mut target = DeliveryTarget::Bound {
        route: [7; 32],
        after: None,
    };
    if after != 0 {
        target.follow(None, &after.to_string());
    }
    target
}

#[derive(Default)]
struct Trace {
    input: String,
    result: String,
}

impl Trace {
    fn event(&mut self, action: &str, text: &str) -> Result<()> {
        writeln!(self.input, "{action} {}", text.len())?;
        self.input.push_str(text);
        Ok(())
    }

    fn state(&mut self, running: bool, count: usize, seconds: u64) -> Result<()> {
        writeln!(self.result, "{} {count} {seconds}", u8::from(running))?;
        Ok(())
    }

    fn body(&mut self, text: &str) -> Result<()> {
        writeln!(self.result, "{}", text.len())?;
        self.result.push_str(text);
        Ok(())
    }

    fn finish(&self, root: &Path, client: &str) -> Result<()> {
        fs::write(root.join(format!("{client}.in")), &self.input)?;
        fs::write(root.join(format!("{client}.out")), &self.result)?;
        Ok(())
    }
}

#[derive(Clone, Default)]
struct Store(i64);
impl Store {
    fn delivery_target(&self, id: i64, _: &str) -> Result<DeliveryTarget> {
        ensure!(id == 41);
        Ok(destination(self.0))
    }
}

mod unsend {
    pub const GRACE: std::time::Duration = omarchycode::SEND_GRACE;
}

mod work {
    #[derive(Default)]
    pub struct Live {
        pub turn: Option<String>,
    }
    impl Live {
        pub fn new() -> Self {
            Self::default()
        }
    }
}

pub mod desktop {
    use super::*;
    use crate::work::Live;
    use omarchycode::Citation;
    use std::collections::BTreeMap;
    use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
    use std::time::Instant;
    // @queue@
    // @ops@
    // @edit@
    // @revise@

    #[derive(Clone, Default, Serialize, Deserialize)]
    pub struct Submission {
        prompt: String,
        delivery: Option<DeliveryTarget>,
        #[serde(skip)]
        awaiting: Option<std::thread::ThreadId>,
        files: Vec<omarchycode::DraftFile>,
        quotes: Vec<Citation>,
        organizer: bool,
    }
    impl Submission {
        fn local(&self) -> bool {
            omarchycode::local_prompt(&self.prompt)
        }
    }

    // @hold@
    // @dispatch@
    pub struct Tx;
    impl Tx {
        fn wake_after(&mut self, _: Duration) {}
    }
    #[derive(Default)]
    struct TextEdit {
        text: String,
    }
    impl TextEdit {
        fn new(text: String) -> Self {
            Self { text }
        }
        fn clear(&mut self) {
            self.text.clear();
        }
    }
    #[derive(Default)]
    struct Data {
        workspace: Option<u128>,
    }
    #[derive(Default)]
    struct Target {
        thread: Option<i64>,
    }
    #[derive(Default)]
    pub struct Pane {
        draft: TextEdit,
        target: Target,
        provider: String,
        number: u8,
        files: Vec<omarchycode::DraftFile>,
        quotes: Vec<Citation>,
        organizer: bool,
        queue: Queue,
    }
    impl Pane {
        fn composing(&self) -> bool {
            !self.draft.text.is_empty()
        }
        fn recover_input(&mut self, input: Submission, _: Option<u128>) {
            self.draft.text = input.prompt;
        }
    }
    #[derive(Default)]
    struct Pending {
        quit: bool,
        write: bool,
    }
    struct Handle;
    impl Handle {
        fn thread(&self) -> std::thread::Thread {
            std::thread::current()
        }
    }
    struct Job {
        input: Submission,
        hold: Option<Hold>,
        released: Receiver<()>,
        handle: Handle,
        live: Live,
    }
    impl Job {
        fn stopping(&self) -> bool {
            false
        }
    }
    struct Worker;
    impl Worker {
        fn run(&self, id: i64, input: Submission) -> Result<Job> {
            ensure!(id == 41);
            let (sender, released) = sync_channel(1);
            Ok(Job {
                input,
                hold: Some(Hold::new(sender)),
                released,
                handle: Handle,
                live: Live::default(),
            })
        }
    }
    #[derive(Default)]
    struct Find;
    impl Find {
        fn invalidate(&mut self, _: i64) {}
    }
    #[derive(Default)]
    pub struct Studio {
        active: Pane,
        jobs: BTreeMap<i64, Job>,
        worker: Option<Worker>,
        store: Option<Store>,
        data: Data,
        pending: Pending,
        panel: Option<()>,
        note: Option<String>,
        expanded: bool,
        find: Find,
        editing: TextEdit,
    }
    impl Studio {
        fn panes(&self) -> impl Iterator<Item = &Pane> {
            std::iter::once(&self.active)
        }
        fn pane(&self, n: u8) -> Option<&Pane> {
            (n == 1).then_some(&self.active)
        }
        fn pane_mut(&mut self, n: u8) -> Option<&mut Pane> {
            (n == 1).then_some(&mut self.active)
        }
        fn save_workspace(&self) -> Result<()> {
            ensure!(self.store.is_some());
            Ok(())
        }
        fn save_queue(&mut self) {}
        fn save_hold(&mut self, _: i64) {}
        fn focus_pane(&mut self, _: u8, _: &mut Tx) {}
        fn begin_queue_edit(&mut self, _: u8, _: i64, _: usize, _: &mut Tx) {}
        // @enqueue@
        // @advance@
        // @restore@
        // @prepare@
        // @replace@

        fn capture(&self, trace: &mut Trace) -> Result<()> {
            let q = &self.active.queue;
            q.validate(self.active.target.thread)?;
            let job = self.jobs.get(&41);
            let seconds = job.and_then(|j| j.hold.as_ref()).map_or(0, |h| h.seconds);
            trace.state(q.running, q.items.len(), seconds)?;
            trace.body(&self.active.draft.text)?;
            trace.body(job.map_or("", |j| j.input.prompt.as_str()))?;
            for item in q.items.iter().take(WITH_RECOVERY) {
                trace.body(&item.prompt)?;
            }
            Ok(())
        }

        fn submit(&mut self) -> Result<()> {
            let input = Submission {
                prompt: self.active.draft.text.clone(),
                ..Submission::default()
            };
            omarchycode::validate_body(&input.prompt)?;
            if self.jobs.is_empty() {
                self.jobs.insert(41, Worker.run(41, input)?);
                self.active.draft.clear();
            } else {
                self.queue_followup(input);
            }
            Ok(())
        }

        fn action(&mut self, op: &str, text: &str, elapsed: u64) -> Result<()> {
            let version = self.active.queue.version;
            match op {
                "edit" => text.clone_into(&mut self.active.draft.text),
                "start" => self.submit()?,
                "tick" => {
                    let h = self
                        .jobs
                        .get_mut(&41)
                        .and_then(|j| j.hold.as_mut())
                        .context("hold")?;
                    let at = h
                        .started
                        .checked_add(Duration::from_millis(elapsed))
                        .context("clock")?;
                    h.tick(
                        SEND_GRACE.saturating_sub(at.duration_since(h.started)),
                        &mut Tx,
                    );
                }
                "release" => {
                    let job = self.jobs.get_mut(&41).context("job")?;
                    ensure!(job.dispatch());
                    job.released.try_recv()?;
                    ensure!(!job.dispatch());
                }
                "cancel" => self.restore_held(1),
                "ack" => {
                    self.jobs.get_mut(&41).context("job")?.live.turn = Some("1".into());
                    self.follow_started(41, "1");
                    for row in self.active.queue.items.iter().take(LIMIT) {
                        row.delivery
                            .as_ref()
                            .context("target")?
                            .verify(&destination(1))?;
                    }
                    self.store = Some(Store(1));
                }
                "done" => {
                    let job = self.jobs.remove(&41).context("job")?;
                    self.advance_queue(41, job.live.turn.is_some(), &mut Tx);
                }
                "amend" => {
                    let (edit, _) = self.prepare_queue_edit(1, 41, 0)?;
                    text.clone_into(&mut self.editing.text);
                    self.replace_queued_text(edit)?;
                }
                "later" => self.queue_input(41, version, Input::Later(0), &mut Tx),
                "withdraw" => self.queue_input(41, version, Input::Withdraw(0), &mut Tx),
                "resume" => self.queue_input(41, version, Input::Resume, &mut Tx),
                "saved" | "now" => (),
                _ => anyhow::bail!("unknown desktop action"),
            }
            Ok(())
        }
    }

    fn freeze_excerpts(root: &Path) -> Result<()> {
        let spaces = "\t\n\u{b}\u{c}\r \u{85}\u{a0}\u{1680}\u{2000}\u{2001}\u{2002}\u{2003}\u{2004}\u{2005}\u{2006}\u{2007}\u{2008}\u{2009}\u{200a}\u{2028}\u{2029}\u{202f}\u{205f}\u{3000}";
        let cases = [
            "\u{2000}\u{1c}A\u{7f}\u{9f}\nZ\u{a0}".to_owned(),
            "🦀".repeat(141),
            format!("{spaces}text{spaces}"),
            format!("{}{}", "x".repeat(139), " ".repeat(512)),
            format!("{}{}z", "x".repeat(139), " ".repeat(512)),
            format!("{}e\u{301}", "a".repeat(139)),
            format!("{}\u{85}b", "a".repeat(139)),
            "a\u{200b}ב\u{feff}👩‍💻".to_owned(),
        ];
        let rows = cases.map(|prompt| {
            let input = Submission {
                prompt,
                ..Submission::default()
            };
            let shown = preview(&input);
            (input.prompt, shown)
        });
        fs::write(
            root.join("excerpts.json"),
            serde_json::to_vec_pretty(&rows)?,
        )?;
        Ok(())
    }

    pub(super) fn run(root: &Path) -> Result<()> {
        freeze_excerpts(root)?;
        let mut app = Studio {
            store: Some(Store(0)),
            worker: Some(Worker),
            ..Studio::default()
        };
        app.active.target.thread = Some(41);
        app.active.number = 1;
        let mut trace = Trace::default();
        let events = [
            ("edit 0", "first 夏🦀\rline\n"),
            ("start 10", ""),
            ("saved 500", ""),
            ("tick 1499", ""),
            ("tick 1500", ""),
            ("tick 2501", ""),
            ("now 2600", ""),
            ("release 2601", ""),
            ("edit 2602", "third"),
            ("start 2602", ""),
            ("edit 2602", "second"),
            ("start 2602", ""),
            ("later 2603", ""),
            ("ack 2610", ""),
            ("edit 2620", "keep e\u{301}"),
            ("done 2630", ""),
            ("saved 2631", ""),
            ("amend 2632", "amended\t🧑‍💻"),
            ("resume 2633", ""),
            ("saved 2634", ""),
            ("cancel 2635", ""),
            ("withdraw 2636", ""),
            ("edit 2637", ""),
            ("withdraw 2638", ""),
            ("resume 2639", ""),
            ("saved 2640", ""),
            ("cancel 2641", ""),
        ];
        for (action, text) in events {
            let (op, time) = action.split_once(' ').context("event")?;
            app.action(op, text, time.parse::<u64>()?.saturating_sub(500))?;
            trace.event(action, text)?;
            app.capture(&mut trace)?;
        }
        trace.finish(root, "desktop")
    }
}

mod terminal {
    use super::*;
    use omarchycode::{DraftFile, MAX_FILES, local_prompt, validate_body};
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    use std::time::Instant;
    // @outbox@
    // @pane@
    // @terminal_hold@
    // @submit@
    #[derive(Default)]
    struct History;
    impl History {
        fn latest(&mut self, _: &Store, id: i64) -> Result<()> {
            ensure!(id == 41);
            Ok(())
        }
    }
    #[derive(Default)]
    struct Pane {
        id: i64,
        draft: String,
        files: Vec<DraftFile>,
        hold: Option<Hold>,
        outbox: Outbox,
        cancel: Option<Arc<AtomicBool>>,
        history: History,
        provider: String,
        sent: Option<Pending>,
    }
    impl Pane {
        fn send_input(&mut self, _: Store, _: String, input: Pending) {
            self.sent = Some(input);
            self.cancel = Some(Arc::new(AtomicBool::new(false)));
        }
    }
    #[derive(Default)]
    struct Desk {
        panes: Vec<Pane>,
        active: usize,
        store: Store,
        notice: String,
        tx: String,
    }
    impl Desk {
        fn save(&mut self) -> Result<()> {
            ensure!(self.panes.len() == 1);
            Ok(())
        }
        // @escape@
        fn capture(&self, trace: &mut Trace) -> Result<()> {
            let p = self.panes.first().context("pane")?;
            let q = &p.outbox;
            ensure!(q.valid());
            let deadline = p.hold.as_ref().map(|h| h.until).or(q.deadline());
            let seconds = if deadline.is_some() {
                SEND_GRACE.as_secs()
            } else {
                0
            };
            trace.state(q.running, q.items.len(), seconds)?;
            trace.body(&p.draft)?;
            trace.body(p.sent.as_ref().map_or("", |j| j.prompt.as_str()))?;
            for item in q.items.iter().take(LIMIT.saturating_add(1)) {
                trace.body(&item.prompt)?;
            }
            Ok(())
        }

        fn action(&mut self, op: &str, text: &str) -> Result<()> {
            let p = self.panes.first_mut().context("pane")?;
            match op {
                "edit" => {
                    p.hold = None;
                    text.clone_into(&mut p.draft);
                }
                "start" if p.cancel.is_some() || !p.outbox.is_empty() => p.enqueue(&self.store)?,
                "start" | "release" => self.submit_draft()?,
                "cancel" => self.escape_turn(),
                "ack" => {
                    let source = p
                        .sent
                        .as_ref()
                        .and_then(|j| j.target.as_ref())
                        .context("send")?;
                    ensure!(p.outbox.follow(Some(source), "1"));
                    self.store = Store(1);
                }
                "done" => {
                    p.cancel = None;
                    p.sent = None;
                    p.outbox.finished(true)?;
                }
                "earlier" => p.outbox.shift(true, true)?,
                "pause" | "resume" => p.toggle()?,
                "withdraw" => p.withdraw()?,
                "stop" => {
                    p.outbox.pause();
                    self.escape_turn();
                }
                "saved" | "now" => (),
                _ => anyhow::bail!("unknown terminal action"),
            }
            Ok(())
        }
    }

    pub(super) fn run(root: &Path) -> Result<()> {
        let mut app = Desk::default();
        app.panes.push(Pane {
            id: 41,
            ..Pane::default()
        });
        let mut trace = Trace::default();
        let events = [
            ("edit 0", "タブ\t"),
            ("start 1", ""),
            ("saved 1", ""),
            ("edit 2", "changed"),
            ("start 3", ""),
            ("saved 3", ""),
            ("cancel 4", ""),
            ("start 5", ""),
            ("saved 5", ""),
            ("now 6", ""),
            ("release 6", ""),
            ("edit 7", "follow"),
            ("start 8", ""),
            ("edit 9", "next"),
            ("start 10", ""),
            ("earlier 11", ""),
            ("ack 12", ""),
            ("done 13", ""),
            ("pause 14", ""),
            ("resume 15", ""),
            ("withdraw 16", ""),
            ("edit 17", "more"),
            ("start 18", ""),
            ("resume 19", ""),
            ("pause 20", ""),
            ("withdraw 21", ""),
        ];
        for (action, text) in events {
            app.action(action.split_once(' ').context("event")?.0, text)?;
            trace.event(action, text)?;
            app.capture(&mut trace)?;
        }
        trace.finish(root, "terminal")
    }
}

fn main() -> Result<()> {
    let out = std::env::args_os().nth(1).context("output directory")?;
    let root = Path::new(&out);
    fs::create_dir_all(root)?;
    desktop::run(root)?;
    terminal::run(root)
}
