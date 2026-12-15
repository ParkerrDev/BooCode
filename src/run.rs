use crate::lock::Lock;
use crate::{Error, Profile, Result, Store, provider, store::validate};
use rusqlite::{Connection, OptionalExtension, params};
use std::{fs::File, sync::atomic::AtomicBool};

/// Bind a queued message to its thread and resolved settings without
/// persisting a copy of the provider's arguments or home in the outbox.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(untagged)]
pub enum DeliveryTarget {
    Bound {
        route: [u8; 32],
        after: Option<[u8; 32]>,
    },
    // Older sessions can be edited, but must not silently pick up a newer turn.
    Legacy([u8; 32]),
}

impl DeliveryTarget {
    pub(crate) fn new(
        db: &Connection,
        thread: i64,
        project: i64,
        profile: &Profile,
        roots: &[String],
    ) -> Result<Self> {
        let revision: i64 = db.query_row(
            "SELECT coalesce((SELECT version FROM context_versions WHERE thread=?1),0)",
            [thread],
            |r| r.get(0),
        )?;
        let bytes = serde_json::to_vec(&(thread, project, profile, roots, revision))?;
        let turn: Option<String> = db
            .query_row(
                "SELECT turn FROM reply_turns WHERE thread=?1 AND prompt=
                 (SELECT max(id) FROM messages WHERE thread=?1 AND role='user')",
                [thread],
                |r| r.get(0),
            )
            .optional()?;
        Ok(Self::Bound {
            route: *blake3::hash(&bytes).as_bytes(),
            after: turn.as_deref().map(Self::digest),
        })
    }

    fn digest(turn: &str) -> [u8; 32] {
        *blake3::hash(turn.as_bytes()).as_bytes()
    }

    /// Check the route and the last accepted turn before committing a follow-up.
    /// # Errors
    /// The queue needs review after a switch, an intervening turn or an old save.
    pub fn verify(&self, current: &Self) -> Result<()> {
        let (
            Self::Bound { route, after },
            Self::Bound {
                route: now,
                after: latest,
            },
        ) = (self, current)
        else {
            return Err(Error::Invalid(
                "Withdraw this older draft and review it before sending".into(),
            ));
        };
        crate::check(
            route == now,
            "Destination changed or a message was edited. Review the thread and provider.",
        )?;
        crate::check(
            after == latest,
            "Another turn was sent. Review the conversation before resending.",
        )
    }

    /// Advance only siblings of the send acknowledged by this client.
    pub fn follow(&mut self, source: Option<&Self>, turn: &str) {
        if let Self::Bound { after, .. } = self
            && source.is_none_or(|t| matches!(t, Self::Bound { after: old, .. } if old == after))
        {
            *after = Some(Self::digest(turn));
        }
    }
}

impl Store {
    /// Capture the destination shown when the user queues a follow-up.
    /// # Errors
    /// Rejects stale providers, missing threads and invalid settings.
    pub fn delivery_target(&self, id: i64, provider: &str) -> Result<DeliveryTarget> {
        let mut db = self.db()?;
        let tx = db.transaction()?;
        self.delivery_in(&tx, id, Some(provider))
    }

    pub(crate) fn delivery_in(
        &self,
        db: &Connection,
        id: i64,
        expected: Option<&str>,
    ) -> Result<DeliveryTarget> {
        let t = Self::stored_thread(db, id)?;
        crate::check(
            expected.is_none_or(|name| t.provider == name),
            "Provider changed. Refresh the thread.",
        )?;
        let profile = self.turn_profile(db, id, &t.provider)?;
        let roots = Self::scope(db, t.project, t.folder.as_deref())?;
        DeliveryTarget::new(db, id, t.project, &profile, &roots)
    }
}

#[derive(Clone, Copy)]
pub enum Output<'a> {
    Text(&'a str),
    Preview(&'a str),
    Confirmed(&'a str),
    Progress(&'a str),
    Permission(Option<&'a crate::Permission>),
    Tool(&'a crate::Tool),
    /// Tokens the first model request of the turn carried, reported once.
    Context(u64),
    /// What the provider reported the whole turn used, per model. A later report replaces it.
    Usage(&'a [crate::statistics::ModelUsage]),
}

impl Output<'_> {
    #[must_use]
    pub fn display(self) -> String {
        match self {
            Self::Text(text) | Self::Preview(text) => text.to_owned(),
            Self::Confirmed(_) | Self::Permission(_) | Self::Context(_) | Self::Usage(_) => {
                String::new()
            }
            Self::Progress(message) => format!("{message}\n"),
            Self::Tool(tool) => tool.display(),
        }
    }
}

/// What the provider reported about a turn's tokens.
#[derive(Default)]
struct Reported {
    first: Option<crate::FirstRequest>,
    usage: Option<Vec<crate::statistics::ModelUsage>>,
}

impl Reported {
    fn observe(&mut self, event: Output<'_>, lean: bool) {
        match event {
            Output::Context(tokens) => {
                self.first
                    .get_or_insert(crate::FirstRequest { tokens, lean });
            }
            Output::Usage(rows) => self.usage = Some(rows.to_vec()),
            _ => (),
        }
    }
}

pub(crate) struct Request {
    pub files: Option<crate::files::TurnFiles>,
    pub delegated: bool,
    pub link_pulls: bool,
    pub lean: bool,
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
        self.run_with_files(thread, (prompt, &[]), cancel, callbacks)
    }

    /// Commit a prompt and its selected file snapshots together before launching the provider.
    /// # Errors
    /// Reports missing attachments and the same failures as [`Self::run`].
    pub fn run_with_files(
        &self,
        thread: i64,
        input: (&str, &[crate::DraftFile]),
        cancel: &AtomicBool,
        callbacks: (impl FnOnce(String), impl FnMut(Output<'_>)),
    ) -> Result<()> {
        self.run_with_context(thread, (input.0, input.1, &[]), cancel, callbacks)
    }

    /// Commit source links and file snapshots in the same transaction as the prompt.
    /// # Errors
    /// Rejects invalid quotes, missing files and the same failures as [`Self::run`].
    pub fn run_with_context(
        &self,
        thread: i64,
        input: (&str, &[crate::DraftFile], &[crate::Citation]),
        cancel: &AtomicBool,
        callbacks: (impl FnOnce(String), impl FnMut(Output<'_>)),
    ) -> Result<()> {
        self.run_for((thread, None), input, cancel, callbacks)
    }

    /// Verify a queued destination under the thread lock before saving or calling a provider.
    /// # Errors
    /// Rejects changed destinations and all failures of [`Self::run_with_context`].
    pub fn run_for(
        &self,
        (thread, target): (i64, Option<&DeliveryTarget>),
        input: (&str, &[crate::DraftFile], &[crate::Citation]),
        cancel: &AtomicBool,
        callbacks: (impl FnOnce(String), impl FnMut(Output<'_>)),
    ) -> Result<()> {
        self.run_prepared((thread, input.0), cancel, callbacks, |db| {
            self.start(db, thread, input, target)
        })
    }

    /// Accept snapshots from a controlling client in the prompt transaction.
    /// # Errors
    /// Rejects missing files, invalid bytes, changed destinations and provider failures.
    pub fn run_uploaded(
        &self,
        (thread, target): (i64, &DeliveryTarget),
        (text, files): (&str, Vec<(String, impl AsRef<[u8]>)>),
        cancel: &AtomicBool,
        callbacks: (impl FnOnce(String), impl FnMut(Output<'_>)),
    ) -> Result<()> {
        crate::check(
            (1..=crate::MAX_FILES).contains(&files.len()),
            "Invalid file count",
        )?;
        self.run_prepared((thread, text), cancel, callbacks, |db| {
            let selected = files
                .into_iter()
                .map(|(name, bytes)| Self::stage_in(db, &name, bytes.as_ref()))
                .collect::<Result<Vec<_>>>()?;
            self.start(db, thread, (text, &selected, &[]), Some(target))
        })
    }

    fn run_prepared(
        &self,
        (thread, prompt): (i64, &str),
        cancel: &AtomicBool,
        callbacks: (impl FnOnce(String), impl FnMut(Output<'_>)),
        prepare: impl FnOnce(&Connection) -> Result<(Request, String, Option<crate::recovery::Plan>)>,
    ) -> Result<()> {
        validate(prompt)?;
        crate::check(
            !crate::local_prompt(prompt),
            "Local commands stay on this computer. Use the desktop or terminal composer, or boocode brain or boocode github.",
        )?;
        let _guard = self.lock(thread)?;
        let (request, turn, recovery) = self.write(prepare)?;
        let (on_saved, mut emit) = callbacks;
        on_saved(turn.clone());
        let capture = recovery.map(crate::recovery::Plan::begin);
        let mut log = crate::work::Log::new();
        let mut progress = crate::delegation::Progress::default();
        let mut reported = Reported::default();
        let outcome = provider::execute(&request, cancel, |event| {
            reported.observe(event, request.lean);
            let event = match event {
                Output::Tool(tool) => {
                    let Some(row) = log.record(tool) else { return };
                    Output::Tool(row)
                }
                other => other,
            };
            if request.delegated
                && let Some(watch) = &request.watch
            {
                progress.observe(watch, event);
            }
            emit(event);
        });
        self.save_capture(capture, &mut emit);
        let (status, role, text) = match &outcome {
            Ok(body) => ("idle", "assistant", body.clone()),
            Err(Error::Stopped) => ("stopped", "error", "Stopped".into()),
            Err(e) => ("failed", "error", e.to_string()),
        };
        if let Some(message) =
            self.finish(&request, (&turn, reported), &log, (status, role, &text))?
            && let Err(error) = self.learn_after_reply(thread, message)
        {
            emit(Output::Progress(&format!(
                "Review Action learning. {error}"
            )));
        }
        if status != "stopped" {
            self.capture_turn_failures(thread, status, log.failed());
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

    fn save_capture(
        &self,
        capture: Option<crate::recovery::Started>,
        mut emit: impl FnMut(Output<'_>),
    ) {
        if let Some(snapshot) = capture {
            match snapshot.finish(self) {
                Ok(Some(note)) => emit(Output::Progress(&note)),
                Err(e) => emit(Output::Progress(&format!(
                    "File history could not be saved. {e}"
                ))),
                Ok(None) => (),
            }
        }
    }

    fn finish(
        &self,
        request: &Request,
        (turn, reported): (&str, Reported),
        log: &crate::work::Log,
        result: (&str, &str, &str),
    ) -> Result<Option<i64>> {
        let thread = request.thread;
        let (status, role, text) = result;
        self.write(|db| {
            db.execute(
                "INSERT INTO messages(thread,role,body) VALUES(?,?,?)",
                params![thread, role, text],
            )?;
            let message = db.last_insert_rowid();
            log.save(db, thread, turn, message)?;
            if let Some(first) = reported.first {
                Self::save_first_request(db, message, first)?;
            }
            if role == "assistant" || reported.usage.is_some() {
                let harness = crate::statistics::harness(&request.profile.command);
                let rows = reported.usage.as_deref().unwrap_or_default();
                Self::save_usage(db, message, (&harness, None), rows)?;
            }
            if role == "assistant"
                && let Some(watch) = &request.watch
            {
                watch.save_session(db, message)?;
                if let Some(inbox) = &watch.inbox {
                    inbox.delivered(db)?;
                }
            }
            let review = if role == "assistant" && !log.failed() {
                Self::record_count(db, request, message, text)?
            } else {
                None
            };
            db.execute(
                "UPDATE threads SET status=? WHERE id=?",
                params![status, thread],
            )?;
            Ok(review)
        })
    }
    pub(crate) fn turn_profile(&self, db: &Connection, thread: i64, name: &str) -> Result<Profile> {
        let mut profile = self.profile(name)?;
        let (model, effort, fast): (Option<String>, Option<String>, bool) = db.query_row(
            "SELECT (SELECT model FROM thread_models WHERE thread=?1),(SELECT level FROM thread_effort WHERE thread=?1),
             EXISTS(SELECT 1 FROM thread_speed WHERE thread=?1)",
            [thread],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        if let Some(value) = model {
            profile.apply_model(&value)?;
            if let Some(level) = effort {
                profile.apply_effort(&level)?;
            }
        }
        // A thread that moved to an account without the tier keeps running at standard speed.
        if fast && profile.accepts_speed() {
            profile.apply_speed()?;
        }
        Ok(profile)
    }
    fn start(
        &self,
        db: &Connection,
        thread: i64,
        input: (&str, &[crate::DraftFile], &[crate::Citation]),
        target: Option<&DeliveryTarget>,
    ) -> Result<(Request, String, Option<crate::recovery::Plan>)> {
        let (prompt, selected, quotes) = input;
        let (project, name, parent): (i64, String, Option<i64>) = db.query_row(
            "SELECT project,provider,parent FROM threads WHERE id=?",
            [thread],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        let profile = self.turn_profile(db, thread, &name)?;
        let roots = Self::context_roots(db, project, thread)?;
        if let Some(expected) = target {
            expected.verify(&DeliveryTarget::new(db, thread, project, &profile, &roots)?)?;
        }
        let (text, shared) = context(db, thread, parent, prompt)?;
        db.execute("UPDATE threads SET status='running' WHERE id=?", [thread])?;
        db.execute(
            "INSERT INTO messages(thread,role,body) VALUES(?,'user',?)",
            params![thread, prompt],
        )?;
        let message = db.last_insert_rowid();
        let shared = crate::Shared {
            files: u32::try_from(selected.len()).unwrap_or(u32::MAX),
            ..shared
        };
        crate::handoff::record_send(db, (thread, message), shared)?;
        crate::Citation::save(db, message, project, prompt, quotes)?;
        Self::title(db, thread, message, prompt)?;
        let files = crate::files::TurnFiles::save(db, message, selected)?;
        let turn = crate::work::start(db, thread, message)?;
        let inbox = crate::alerts::inbox::Inbox::open(db, thread)?;
        let text = if let Some(v) = &inbox {
            v.include(&text)
        } else {
            text
        };
        let request = Request {
            lean: Self::lean_in(db, &profile.command)?,
            files,
            link_pulls: true,
            delegated: parent.is_some(),
            watch: Some(crate::turn::Watch::new(self, thread, &turn, prompt, inbox)?),
            profile,
            roots,
            text,
            thread,
        };
        let plan = crate::recovery::Plan::new(db, project, message, &request.roots)?;
        Ok((request, turn, plan))
    }
}

const HISTORY_BYTES: usize = 96 * 1024;
const OMISSION: &str = "\n[Middle of message omitted]\n";

fn history_item(row: &rusqlite::Row<'_>) -> Result<String> {
    let role: String = row.get(0)?;
    let opening: String = row.get(1)?;
    let ending: String = row.get(2)?;
    let shortened: bool = row.get(3)?;
    let mut text = format!("{role}: {opening}");
    let remaining = HISTORY_BYTES.saturating_sub(text.len()).saturating_sub(1);
    if shortened || ending.len() > remaining {
        text.push_str(OMISSION);
        let available = remaining.saturating_sub(OMISSION.len());
        let start = ending.ceil_char_boundary(ending.len().saturating_sub(available));
        text.push_str(ending.get(start..).unwrap_or_default());
    } else {
        text.push_str(&ending);
    }
    text.push('\n');
    Ok(text)
}

/// The request text and how much earlier conversation it carries.
fn context(
    db: &Connection,
    thread: i64,
    parent: Option<i64>,
    prompt: &str,
) -> Result<(String, crate::Shared)> {
    let mut stmt = db.prepare(
        "SELECT role,substr(body,1,8192),
                CASE WHEN length(body)>32768 THEN substr(body,-24576) ELSE substr(body,8193) END,
                length(body)>32768 FROM messages m
         WHERE role!='error' AND (thread=?1 OR
         (thread=?2 AND id<=(SELECT last_message FROM handoffs WHERE child=?1)
          AND coalesce((SELECT version FROM message_versions WHERE message=m.id),0)
             =coalesce((SELECT version FROM handoff_revisions WHERE child=?1 AND message=m.id),0)))
         ORDER BY id DESC LIMIT 32",
    )?;
    let mut parts = Vec::new();
    let mut bytes = 0usize;
    let mut rows = stmt.query(params![thread, parent])?;
    for _ in 0..32 {
        let Some(row) = rows.next()? else { break };
        let item = history_item(row)?;
        bytes = bytes.saturating_add(item.len());
        if bytes > HISTORY_BYTES {
            break;
        }
        parts.push(item);
    }

    let shared = crate::Shared {
        messages: u32::try_from(parts.len()).unwrap_or(u32::MAX),
        bytes: u64::try_from(
            parts
                .iter()
                .fold(0usize, |sum, p| sum.saturating_add(p.len())),
        )
        .unwrap_or(u64::MAX),
        files: 0,
    };
    if parts.is_empty() {
        return Ok((prompt.to_owned(), shared));
    }
    parts.reverse();
    Ok((
        format!(
            "Conversation history for context:\n{}\nCurrent request:\n{prompt}",
            parts.concat()
        ),
        shared,
    ))
}
