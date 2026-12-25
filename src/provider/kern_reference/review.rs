//! Check the live watch, exact turn, single-use decisions and provider replies.
use super::{Error, Ordering, Output, Request, Store, Watch, execute, fixture_store};
use anyhow::{Context, Result, ensure};
use std::{env, fs, io::Write, path::Path, sync::atomic::AtomicBool};

pub(super) const FIXTURE: &[u8] = include_bytes!("../../../kern/provider/review_fixture.py");

const CASES: [&str; 16] = [
    "allow",
    "deny",
    "repeat",
    "title",
    "string",
    "limit",
    "oversize",
    "ambiguous",
    "missing",
    "placeholder",
    "late",
    "invalid",
    "allowonly",
    "cancelled",
    "foreign",
    "stop",
];

// Keep payloads on one line and preserve the trailing space on title-only prompts.
fn payload(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\n', "\\n")
}

struct Review<'a> {
    store: &'a Store,
    thread: i64,
    turn: &'a str,
    case: &'a str,
    previous: Option<String>,
    stopping: bool,
}

impl Review<'_> {
    fn decide(&mut self, permission: &crate::Permission) -> Result<()> {
        let pending = self
            .store
            .permission(self.thread)?
            .context("missing ticket")?;
        let ticket = &permission.ticket;
        ensure!(pending.ticket == *ticket && pending.what == permission.what);
        ensure!(ticket.len() == 32 && ticket.bytes().all(|c| c.is_ascii_hexdigit()));
        let submit =
            |turn, value, allow| self.store.decide_on_turn(self.thread, turn, value, allow);
        ensure!(submit("wrong", ticket, true).is_err());
        ensure!(submit(self.turn, "expired", true).is_err());
        if let Some(old) = &self.previous {
            ensure!(submit(self.turn, old, true).is_err());
        }
        if self.case == "stop" {
            self.stopping = true;
            return Ok(());
        }
        let allow = matches!(
            self.case,
            "allow" | "foreign" | "string" | "limit" | "allowonly"
        ) || (self.case == "repeat" && self.previous.is_none());
        submit(self.turn, ticket, allow)?;
        ensure!(submit(self.turn, ticket, !allow).is_err());
        ensure!(self.store.permission(self.thread)?.is_none());
        self.previous = Some(ticket.clone());
        Ok(())
    }

    fn event(&mut self, trace: &mut fs::File, event: Output<'_>) -> Result<()> {
        match event {
            Output::Permission(Some(p)) => {
                writeln!(
                    trace,
                    "permission TICKET {}:{}|",
                    p.what.len(),
                    payload(&p.what)
                )?;
                self.decide(p)?;
            }
            Output::Permission(None) => {
                ensure!(self.store.permission(self.thread)?.is_none());
                writeln!(trace, "permission-clear TICKET")?;
            }
            Output::Progress(s) => writeln!(trace, "progress {}:{}|", s.len(), payload(s))?,
            Output::Preview(s) => writeln!(trace, "preview {}:{s}", s.len())?,
            Output::Confirmed(s) => writeln!(trace, "confirmed {}:{s}", s.len())?,
            _ => anyhow::bail!("unexpected review event"),
        }
        Ok(())
    }

    fn run(&mut self, req: &Request, trace: &mut fs::File) -> Result<()> {
        let cancel = AtomicBool::new(false);
        let mut written = Ok(());
        let result = execute(req, &cancel, |event| {
            if written.is_ok() {
                written = self.event(trace, event);
            }
            if written.is_err() || self.stopping {
                cancel.store(true, Ordering::Release);
            }
        });
        written?;
        match result {
            Err(Error::Stopped) if self.case == "stop" => writeln!(trace, "stopped")?,
            Ok(_) if self.case != "stop" => writeln!(trace, "idle")?,
            other => anyhow::bail!("unexpected review result for {}: {other:?}", self.case),
        }
        Ok(())
    }
}

pub(super) fn record(dest: &Path) -> Result<()> {
    let root = env::current_dir()?;
    ensure!(env::var_os("PATH").as_deref() == Some(root.as_os_str()));
    ensure!(fs::read(root.join("grok"))? == FIXTURE);
    let store = fixture_store(&root)?;
    let thread = store.thread(1, "Grok", None)?;
    ensure!(thread == 1);
    let folder = dest.join("review");
    fs::create_dir(&folder)?;
    let db = store.writer()?;
    for case in CASES {
        let cwd = root.join(case);
        fs::create_dir(&cwd)?;
        let turn: String = db.query_row(
            "INSERT INTO live_turns(thread) VALUES(?) RETURNING turn",
            [thread],
            |row| row.get(0),
        )?;
        let req = Request {
            files: None,
            delegated: false,
            link_pulls: false,
            session: crate::run::Session::Resume,
            control: None,
            without: crate::tools::Withheld::default(),
            lean: false,
            reach: crate::harness::Reach::Project,
            command: None,
            profile: store.profile("Grok")?,
            roots: vec![cwd.display().to_string()],
            text: "review".into(),
            thread,
            watch: Some(Watch::new(&store, thread, &turn, "review", None)?),
            patience: None,
            gate: crate::keep::Gate::default(),
        };
        let mut review = Review {
            store: &store,
            thread,
            turn: &turn,
            case,
            previous: None,
            stopping: false,
        };
        let mut trace = fs::File::create_new(folder.join(format!("{case}.out")))?;
        review.run(&req, &mut trace)?;
        db.execute("DELETE FROM live_turns WHERE thread=?", [thread])?;
        ensure!(store.permission(thread)?.is_none());
    }
    Ok(())
}
