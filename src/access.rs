//! How far agents go with the person's `sudo` password, which they never see.
//!
//! A thread kept to its project has no `sudo` at all. With full access each
//! command waits for the person's yes. With sudo access it just runs. Every
//! agent gets there the same two ways: the root tools of `BooCode`'s own MCP
//! server, and plain `sudo` in its shell, which is a script of ours that comes
//! first on its `PATH`. Both end here, in a process of their own, and ask
//! through the workspace: the app that runs the turn shows the question.
use crate::{Error, Reach, Result, Store, Target, check, rpc::invalid};
use boocode_sudo::{mcp, secret, setup, shim};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde_json::Value;
use std::{
    cell::Cell,
    io::Write,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use zeroize::Zeroizing;

/// How long a question about a command stays open.
const PATIENCE: Duration = Duration::from_mins(10);
const LOOK: Duration = Duration::from_millis(150);

/// What a question in a thread is about.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Wants {
    /// A tool of the agent's own.
    #[default]
    Tool,
    /// A command that runs as root.
    Sudo,
    /// The same, with no password saved yet that works.
    Password,
}

impl Wants {
    const fn kind(self) -> i64 {
        match self {
            Self::Tool => 0,
            Self::Sudo => 1,
            Self::Password => 2,
        }
    }

    pub(crate) const fn of(kind: i64) -> Self {
        match kind {
            1 => Self::Sudo,
            2 => Self::Password,
            _ => Self::Tool,
        }
    }
}

/// Whether the person has given `BooCode` a password to use.
#[must_use]
pub fn password_saved() -> bool {
    setup::saved()
}

/// Save the password a person typed, once `sudo` has said it is right.
/// # Errors
/// Reports a password `sudo` rejects and a keyring that cannot keep it.
pub fn save_password(typed: &Zeroizing<String>) -> Result<()> {
    let mut bytes = typed.as_bytes().to_vec();
    setup::save(&mut bytes).map_err(|e| match e {
        setup::Error::Rejected => invalid("sudo did not take that password. Try it again."),
        setup::Error::Secret(secret::Error::Blank) => invalid("Type your password first."),
        other => Error::Invalid(other.to_string()),
    })
}

/// Destroy the saved password. The next command that needs it asks again.
pub fn forget_password() {
    let mut said = boocode_sudo::report::Report::default();
    setup::revoke(&["settings".into()], &mut said);
}

impl Reach {
    const fn word(self) -> &'static str {
        match self {
            Self::Project => "project",
            Self::Computer => "computer",
            Self::Sudo => "sudo",
        }
    }

    fn of(word: &str) -> Self {
        match word {
            "project" => Self::Project,
            "sudo" => Self::Sudo,
            _ => Self::Computer,
        }
    }
}

impl Store {
    /// The access level in force for a thread: its own, the one of the thread
    /// it came from, or the default.
    /// # Errors
    /// Returns storage errors.
    pub fn thread_reach(&self, thread: i64) -> Result<Reach> {
        Self::thread_reach_in(&self.db()?, thread)
    }

    pub(crate) fn thread_reach_in(db: &Connection, thread: i64) -> Result<Reach> {
        let own: Option<String> = db.query_row(
            "SELECT coalesce((SELECT reach FROM thread_access WHERE thread=?1),
              (SELECT a.reach FROM thread_access a JOIN threads t ON t.parent=a.thread
               WHERE t.id=?1))",
            [thread],
            |r| r.get(0),
        )?;
        own.map_or_else(|| Self::reach_in(db), |word| Ok(Reach::of(&word)))
    }

    /// Give one thread a level of its own, or the default again.
    /// # Errors
    /// Rejects a missing thread.
    pub fn set_thread_reach(&self, thread: i64, reach: Option<Reach>) -> Result<()> {
        self.write(|db| {
            match reach {
                Some(reach) => db.execute(
                    "INSERT INTO thread_access(thread,reach) VALUES(?,?)
                     ON CONFLICT(thread) DO UPDATE SET reach=excluded.reach",
                    params![thread, reach.word()],
                )?,
                None => db.execute("DELETE FROM thread_access WHERE thread=?", [thread])?,
            };
            Ok(())
        })
    }

    /// The same for the thread a pane shows, or the one a blank pane starts.
    /// # Errors
    /// Rejects a parent of another project.
    pub fn choose_reach(&self, target: Target, provider: &str, reach: Reach) -> Result<i64> {
        let id = match target.thread {
            Some(id) => id,
            None => {
                self.write(|db| Self::create_thread(db, target.project, provider, target.parent))?
            }
        };
        self.set_thread_reach(id, Some(reach))?;
        Ok(id)
    }

    /// The folder with the `sudo` that agents find first.
    pub(crate) fn shims(&self) -> Result<Option<PathBuf>> {
        let program = std::env::current_exe()?
            .canonicalize()?
            .with_file_name("omarchycode");
        if !program.is_file() {
            return Ok(None);
        }
        let folder = self.directory().join("agents").join("bin");
        std::fs::create_dir_all(&folder)?;
        write_program(&folder.join("sudo"), &script(&program, self.directory()))?;
        Ok(Some(folder))
    }

    fn put_question(&self, thread: i64, what: &str, wants: Wants) -> Result<Option<String>> {
        let what: String = what.chars().take(2_000).collect();
        self.write(|db| {
            check(
                db.query_row(
                    "SELECT EXISTS(SELECT 1 FROM live_turns WHERE thread=? AND stopping=0)",
                    [thread],
                    |r| r.get(0),
                )?,
                "Nobody can be asked: this thread is not running in BooCode",
            )?;
            forget_gone(db, thread)?;
            let ticket: Option<String> = db
                .query_row(
                    "INSERT INTO bs_permissions(thread,what) VALUES(?,?)
                     ON CONFLICT DO NOTHING RETURNING ticket",
                    params![thread, what],
                    |r| r.get(0),
                )
                .optional()?;
            if let Some(ticket) = &ticket {
                db.execute(
                    "INSERT INTO sudo_questions(ticket,pid,kind) VALUES(?,?,?)",
                    params![ticket, std::process::id(), wants.kind()],
                )?;
            }
            Ok(ticket)
        })
    }

    /// Put a question to the person in the thread and wait for the answer.
    /// # Errors
    /// Reports a thread that no longer runs. No answer is a no.
    fn question(&self, thread: i64, what: &str, wants: Wants) -> Result<bool> {
        let until = Instant::now()
            .checked_add(PATIENCE)
            .unwrap_or_else(Instant::now);
        let mut ticket = None;
        // Bounded by PATIENCE: each pass sleeps for LOOK.
        while Instant::now() < until {
            if ticket.is_none() {
                // Another question of this thread may still be open.
                ticket = self.put_question(thread, what, wants)?;
            }
            if let Some(ticket) = &ticket {
                let answer: Option<Option<bool>> = self
                    .db()?
                    .query_row(
                        "SELECT decision FROM bs_permissions WHERE ticket=?",
                        [ticket],
                        |r| r.get(0),
                    )
                    .optional()?;
                match answer {
                    // The turn ended, and its questions with it.
                    None => return Ok(false),
                    Some(None) => {}
                    Some(Some(allowed)) => {
                        self.withdraw(ticket)?;
                        return Ok(allowed);
                    }
                }
            }
            std::thread::sleep(LOOK);
        }
        if let Some(ticket) = ticket {
            self.withdraw(&ticket)?;
        }
        Ok(false)
    }

    fn withdraw(&self, ticket: &str) -> Result<()> {
        self.change("DELETE FROM bs_permissions WHERE ticket=?", [ticket])
            .map(drop)
    }
}

/// Drop a question whose process is gone: its answer would reach nobody.
fn forget_gone(db: &Connection, thread: i64) -> Result<()> {
    let asked: Option<(String, u32)> = db
        .query_row(
            "SELECT ticket,pid FROM bs_permissions JOIN sudo_questions USING(ticket) WHERE thread=?",
            [thread],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    if let Some((ticket, pid)) = asked
        && !alive(pid)
    {
        db.execute("DELETE FROM bs_permissions WHERE ticket=?", [ticket])?;
    }
    Ok(())
}

fn alive(pid: u32) -> bool {
    i32::try_from(pid)
        .ok()
        .and_then(rustix::process::Pid::from_raw)
        .is_some_and(|pid| rustix::process::test_kill_process(pid).is_ok())
}

/// Questions other processes put to the person about a running turn.
#[derive(Default)]
pub(crate) struct Outside {
    /// The question that is open now.
    pub(crate) shown: Option<crate::Permission>,
}

impl Outside {
    /// Look again. True when a question came or went since the last look.
    pub(crate) fn look(&mut self, watch: &crate::turn::Watch) -> bool {
        let now: Option<(crate::Permission, u32)> = watch
            .db
            .prepare_cached(
                "SELECT ticket,what,kind,pid FROM bs_permissions JOIN sudo_questions USING(ticket)
                 WHERE thread=? AND decision IS NULL",
            )
            .and_then(|mut q| {
                q.query_row([watch.id], |r| {
                    let permission = crate::Permission {
                        ticket: r.get(0)?,
                        what: r.get(1)?,
                        wants: Wants::of(r.get(2)?),
                    };
                    Ok((permission, r.get(3)?))
                })
            })
            .ok();
        let now = now.and_then(|(permission, pid)| {
            if alive(pid) {
                return Some(permission);
            }
            // The next look or the next question tries again.
            let _ = watch.write(|db| forget_gone(db, watch.id));
            None
        });
        let ticket = |p: &Option<crate::Permission>| p.as_ref().map(|p| p.ticket.clone());
        let changed = ticket(&now) != ticket(&self.shown);
        self.shown = now;
        changed
    }
}

/// One agent, on its way to `sudo`.
pub struct Root<'a> {
    store: &'a Store,
    thread: Option<i64>,
}

impl<'a> Root<'a> {
    #[must_use]
    pub fn new(store: &'a Store, thread: Option<i64>) -> Self {
        Self { store, thread }
    }

    /// The level in force. An agent outside a thread has nobody to ask.
    fn reach(&self) -> Result<Reach> {
        self.thread
            .map_or(Ok(Reach::Project), |id| self.store.thread_reach(id))
    }

    /// Whether the agent has the root tools.
    #[must_use]
    pub fn offered(&self) -> bool {
        self.reach().is_ok_and(Reach::free)
    }

    /// Whether `name` is one of the root tools.
    #[must_use]
    pub fn knows(name: &str) -> bool {
        mcp::offered()
            .iter()
            .any(|t| t.get("name").and_then(Value::as_str) == Some(name))
    }

    fn ask(&self, what: &str, wants: Wants) -> std::result::Result<(), String> {
        let thread = self
            .thread
            .ok_or("Nobody can be asked: this agent does not run in a BooCode thread")?;
        match self.store.question(thread, what, wants) {
            Ok(true) if wants != Wants::Password || password_saved() => Ok(()),
            Ok(true) => Err("The password was not saved, so nothing ran.".into()),
            Ok(false) => Err(
                "The person did not allow this command, so nothing ran. Do not try it another \
                 way: say what it was for and let them decide."
                    .into(),
            ),
            Err(error) => Err(error.to_string()),
        }
    }

    /// Whether this command may run now. Saving the password is a yes too.
    fn approve(&self, asked: &Cell<bool>, what: &str, reason: Option<&str>) -> Verdict {
        if asked.get() {
            return Ok(());
        }
        match self.reach().map_err(|e| e.to_string())? {
            Reach::Project => Err("This thread has no root access.".into()),
            Reach::Computer => self.ask(&worded(what, reason), Wants::Sudo),
            Reach::Sudo => Ok(()),
        }
    }

    /// Get a password first where none is saved. True when that was asked.
    fn ready(&self, what: &str) -> std::result::Result<bool, String> {
        if password_saved() {
            return Ok(false);
        }
        self.ask(what, Wants::Password).map(|()| true)
    }

    /// Run one of the root tools and give back its MCP result.
    /// # Errors
    /// Reports a tool this agent does not have.
    pub fn call(&self, name: &str, arguments: &Value) -> Result<Value> {
        check(
            self.offered(),
            "This thread is kept to its project. The person can give it full or sudo access.",
        )?;
        let text = |key: &str| arguments.get(key).and_then(Value::as_str);
        let runs = !matches!(name, "omarchy_commands" | "sudo_status" | "sudo_audit");
        let asked = Cell::new(false);
        if runs && name != "sudo_revoke" {
            let what = worded(text("command").unwrap_or(name), text("reason"));
            asked.set(self.ready(&what).map_err(Error::Invalid)?);
        }
        let rejected = Cell::new(false);
        let caller = mcp::Caller {
            session: self.thread.map(|id| format!("boocode thread {id}")),
            approve: &|what, reason| self.approve(&asked, what, reason),
            rejected: &|| rejected.set(true),
        };
        // Before the password is read, so nothing can look into this process.
        // `boocode sudo doctor` says what this system could not give.
        let _ = boocode_sudo::harden::harden_process();
        let params = serde_json::json!({"name": name, "arguments": arguments});
        let result = mcp::call_tool(&params, &caller);
        if !rejected.get() {
            return Ok(result);
        }
        self.ask(
            "The saved password no longer works. Type the new one.",
            Wants::Password,
        )
        .map_err(Error::Invalid)?;
        Err(invalid(
            "sudo rejected the saved password. The person has just typed the new one: call the \
             tool again.",
        ))
    }

    /// Plain `sudo`, typed by an agent in its shell: the words after it.
    /// # Errors
    /// Says why the command did not run.
    pub fn sudo(
        &self,
        words: &[String],
        out: &mut (impl Write + Send),
        err: &mut (impl Write + Send),
    ) -> std::result::Result<i32, String> {
        check(self.offered(), "this thread has no root access").map_err(|e| e.to_string())?;
        let asked = Cell::new(false);
        if let Ok(shim::Plan::Run {
            never_ask: false, ..
        }) = shim::plan(words)
        {
            let what = format!("sudo {}", shlex::try_join(line(words)).unwrap_or_default());
            asked.set(self.ready(&what)?);
        }
        let caller = mcp::Caller {
            session: self.thread.map(|id| format!("boocode thread {id}")),
            approve: &|what, reason| self.approve(&asked, what, reason),
            rejected: &|| {},
        };
        match shim::run(words, &caller, out, err) {
            Err(shim::Error::Rejected) => {
                self.ask(
                    "The saved password no longer works. Type the new one.",
                    Wants::Password,
                )?;
                asked.set(true);
                shim::run(words, &caller, out, err)
            }
            other => other,
        }
        .map_err(|e| e.to_string())
    }
}

type Verdict = std::result::Result<(), String>;

fn line(words: &[String]) -> impl Iterator<Item = &str> {
    words.iter().map(String::as_str)
}

/// The command, and why the agent says it needs it.
fn worded(what: &str, reason: Option<&str>) -> String {
    match reason.map(str::trim).filter(|r| !r.is_empty()) {
        Some(reason) => format!("{what}\n{reason}"),
        None => what.to_owned(),
    }
}

/// The `sudo` that agents find first. Without a terminal of its own, what the
/// real one remembers is good for this one process and nothing else.
fn script(program: &Path, data: &Path) -> String {
    let quoted = |path: &Path| {
        let text = path.to_string_lossy();
        shlex::try_quote(&text)
            .map_or_else(|_| text.clone().into_owned(), std::borrow::Cow::into_owned)
    };
    format!(
        "#!/bin/sh\n# BooCode's sudo for its agents. It types the password, which they never see.\n\
         PBRAINCODE_HOME={}\nexport PBRAINCODE_HOME\n\
         if command -v setsid >/dev/null 2>&1; then exec setsid -w {program} sudo-run \"$@\"; fi\n\
         exec {program} sudo-run \"$@\"\n",
        quoted(data),
        program = quoted(program),
    )
}

fn write_program(path: &Path, body: &str) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    if std::fs::read_to_string(path).is_ok_and(|now| now == body) {
        return Ok(());
    }
    let mut temp = tempfile::NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))?;
    temp.write_all(body.as_bytes())?;
    temp.as_file()
        .set_permissions(std::fs::Permissions::from_mode(0o755))?;
    temp.persist(path).map_err(|e| Error::Io(e.error))?;
    Ok(())
}

#[cfg(test)]
mod tests;
