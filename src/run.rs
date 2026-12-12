use crate::lock::Lock;
use crate::{Error, Profile, Result, Store, provider, store::validate};
use rusqlite::{Connection, params};
use std::{fs::File, sync::atomic::AtomicBool};

#[derive(Clone, Copy)]
pub enum Output<'a> {
    Text(&'a str),
    Preview(&'a str),
    Confirmed(&'a str),
    Progress(&'a str),
    Permission(Option<&'a crate::Permission>),
    Tool { name: &'a str, failed: bool },
}

impl Output<'_> {
    #[must_use]
    pub fn display(self) -> String {
        match self {
            Self::Text(text) | Self::Preview(text) => text.to_owned(),
            Self::Confirmed(_) | Self::Permission(_) => String::new(),
            Self::Progress(message) => format!("{message}\n"),
            Self::Tool { name, failed } => {
                let result = if failed { "failed" } else { "finished" };
                format!("Tool {name} {result}\n")
            }
        }
    }
}

pub(crate) struct Request {
    pub delegated: bool,
    pub profile: Profile,
    pub roots: Vec<String>,
    pub text: String,
    pub thread: i64,
    pub watch: Option<crate::turn::Watch>,
}

impl Store {
    pub(crate) fn lock(&self, id: i64) -> Result<Lock> {
        let lock = File::create(self.directory().join(format!("thread-{id}.lock")))?;
        Lock::acquire(lock).map_err(|e| match e {
            std::fs::TryLockError::WouldBlock => {
                Error::Invalid("Thread already has a running agent".into())
            }
            std::fs::TryLockError::Error(e) => e.into(),
        })
    }
    pub(crate) fn recover(&self, db: &Connection) -> Result<()> {
        let mut stmt = db.prepare("SELECT id FROM threads WHERE status='running' LIMIT 4096")?;
        let ids = stmt
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<Vec<i64>>>()?;
        for id in ids {
            if let Ok(_guard) = self.lock(id) {
                db.execute(
                    "UPDATE threads SET status='stopped' WHERE id=? AND status='running'",
                    [id],
                )?;
            }
        }
        Ok(())
    }
    /// Save a prompt, run its provider and publish the final answer.
    /// Call on a worker thread. Deltas arrive as UTF-8, in order.
    /// # Errors
    /// Returns a busy, validation, storage or provider error. A failed launch retains the prompt.
    pub fn run(
        &self,
        thread: i64,
        prompt: &str,
        cancel: &AtomicBool,
        mut on_text: impl FnMut(&str),
    ) -> Result<()> {
        self.run_notified(
            thread,
            prompt,
            cancel,
            (
                |_| {},
                |event| {
                    if let Output::Text(text) | Output::Confirmed(text) = event {
                        on_text(text);
                    }
                },
            ),
        )
    }

    /// Give the caller the turn ID as soon as its prompt commits.
    /// # Errors
    /// Returns the same failures as [`Self::run`]. No callback is made on a failed save.
    pub fn run_notified(
        &self,
        thread: i64,
        prompt: &str,
        cancel: &AtomicBool,
        callbacks: (impl FnOnce(String), impl FnMut(Output<'_>)),
    ) -> Result<()> {
        validate(prompt)?;
        let _guard = self.lock(thread)?;
        let (request, turn) = self.write(|db| self.start(db, thread, prompt))?;
        let (on_saved, mut emit) = callbacks;
        on_saved(turn.clone());
        let mut tools = Vec::new();
        let mut progress = crate::delegation::Progress::default();
        let outcome = provider::execute(&request, cancel, |event| {
            if request.delegated
                && let Some(watch) = &request.watch
            {
                progress.observe(watch, event);
            }
            if let Output::Tool { name, failed } = event
                && tools.len() < 1024
            {
                tools.push((name.to_owned(), failed));
            }
            emit(event);
        });
        let (status, role, text) = match &outcome {
            Ok(body) => ("idle", "assistant", body.clone()),
            Err(Error::Stopped) => ("stopped", "error", "Stopped".into()),
            Err(e) => ("failed", "error", e.to_string()),
        };
        self.finish(&request, &turn, &tools, (status, role, &text))?;
        if status != "stopped" {
            self.capture_turn_failures(thread, status, &tools);
        }
        if request
            .watch
            .as_ref()
            .is_some_and(|w| w.completed.get().is_some())
            && let Ok(reply) = &outcome
        {
            emit(Output::Confirmed(reply));
        }
        outcome.map(|_| ())
    }

    fn finish(
        &self,
        request: &Request,
        turn: &str,
        tools: &[(String, bool)],
        result: (&str, &str, &str),
    ) -> Result<()> {
        let thread = request.thread;
        let (status, role, text) = result;
        self.write(|db| {
            for (index, (name, failed)) in tools.iter().enumerate() {
                db.execute(
                    "INSERT INTO activity(thread,source,kind,status,title,updated)
                     VALUES(?,?,'tool_call',?,?,strftime('%Y-%m-%dT%H:%M:%fZ','now'))",
                    params![
                        thread,
                        format!("local:{turn}:{index}"),
                        if *failed { "failed" } else { "completed" },
                        name
                    ],
                )?;
            }
            db.execute(
                "INSERT INTO messages(thread,role,body) VALUES(?,?,?)",
                params![thread, role, text],
            )?;
            let message = db.last_insert_rowid();
            if role == "assistant" && let Some(watch)=&request.watch {
                watch.save_session(db,message)?;
                if let Some(inbox)=&watch.inbox { inbox.delivered(db)?; }
            }
            if role == "assistant" && request.profile.command != "bs" {
                db.execute(
                    "INSERT INTO count_evidence(message,prompt,root,provider)
                     SELECT ?1,id,?2,?3 FROM messages WHERE thread=?4 AND role='user' AND body LIKE 'count % in %'
                     AND id=(SELECT max(id) FROM messages WHERE thread=?4 AND role='user')",
                    params![message,request.roots.first(),request.profile.name,thread],
                )?;
            }
            db.execute(
                "UPDATE threads SET status=? WHERE id=?",
                params![status, thread],
            )?;
            Ok(())
        })
    }
    fn start(&self, db: &Connection, thread: i64, prompt: &str) -> Result<(Request, String)> {
        let (project, name, parent): (i64, String, Option<i64>) = db.query_row(
            "SELECT project,provider,parent FROM threads WHERE id=?",
            [thread],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        let mut profile = self.profile(&name)?;
        let model: Option<String> = db.query_row(
            "SELECT (SELECT model FROM thread_models WHERE thread=?)",
            [thread],
            |r| r.get(0),
        )?;
        if let Some(value) = model {
            profile.apply_model(&value)?;
        }
        let roots = Self::context_roots(db, project, thread)?;
        let text = context(db, thread, parent, prompt)?;
        db.execute("UPDATE threads SET status='running' WHERE id=?", [thread])?;
        db.execute(
            "INSERT INTO messages(thread,role,body) VALUES(?,'user',?)",
            params![thread, prompt],
        )?;
        Self::title(db, thread, db.last_insert_rowid(), prompt)?;
        let turn: String = db.query_row(
            "INSERT OR REPLACE INTO live_turns(thread) VALUES(?) RETURNING turn",
            [thread],
            |r| r.get(0),
        )?;
        let inbox = crate::alerts::inbox::Inbox::open(db, thread)?;
        let text = if let Some(v) = &inbox {
            v.include(&text)
        } else {
            text
        };
        let request = Request {
            delegated: parent.is_some(),
            watch: Some(crate::turn::Watch::new(self, thread, &turn, prompt, inbox)?),
            profile,
            roots,
            text,
            thread,
        };
        Ok((request, turn))
    }
}
fn context(db: &Connection, thread: i64, parent: Option<i64>, prompt: &str) -> Result<String> {
    let mut stmt = db.prepare(
        "SELECT role,substr(body,1,32768) FROM messages m
         WHERE role!='error' AND (thread=?1 OR
         (thread=?2 AND id<=(SELECT last_message FROM handoffs WHERE child=?1)
          AND coalesce((SELECT version FROM message_versions WHERE message=m.id),0)
             =coalesce((SELECT version FROM handoff_revisions WHERE child=?1 AND message=m.id),0)))
         ORDER BY id DESC LIMIT 32",
    )?;
    let mut parts = Vec::new();
    let mut bytes = 0usize;
    let mut rows = stmt.query(params![thread, parent])?;
    while let Some(row) = rows.next()? {
        let role: String = row.get(0)?;
        let body: String = row.get(1)?;
        let item = format!("{role}: {body}\n");
        bytes = bytes.saturating_add(item.len());
        if bytes > 98_304 {
            break;
        }
        parts.push(item);
    }

    if parts.is_empty() {
        return Ok(prompt.to_owned());
    }
    parts.reverse();
    Ok(format!(
        "Conversation history for context:\n{}\nCurrent request:\n{prompt}",
        parts.concat()
    ))
}
