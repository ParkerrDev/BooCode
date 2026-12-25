use crate::extensions::Event;
use crate::keep::Gate;
use crate::lab::{Lab, Past, Trick};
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
    /// The agent's own list of steps, whole, whenever it changes.
    Plan(&'a [crate::tasks::Step]),
    /// Tokens the first model request of the turn carried, reported once.
    Context(u64),
    /// What the provider reported the whole turn used, per model. A later report replaces it.
    Usage(&'a [crate::statistics::ModelUsage]),
    /// Progress of the turn's model requests, for measuring them.
    Meter(&'a crate::meter::Meter),
}

impl Output<'_> {
    #[must_use]
    pub fn display(self) -> String {
        match self {
            Self::Text(text) | Self::Preview(text) => text.to_owned(),
            Self::Confirmed(_)
            | Self::Permission(_)
            | Self::Context(_)
            | Self::Plan(_)
            | Self::Usage(_)
            | Self::Meter(_) => String::new(),
            Self::Progress(message) => format!("{message}\n"),
            Self::Tool(tool) => tool.display(),
        }
    }
}

/// Where a password in the person's own message is said to be.
const MESSAGE: &str = "a message";

/// What the provider reported about a turn's tokens.
struct Reported {
    first: Option<crate::FirstRequest>,
    usage: Option<Vec<crate::statistics::ModelUsage>>,
    meters: crate::meter::Meters,
}

impl Reported {
    fn new() -> Self {
        Self {
            first: None,
            usage: None,
            meters: crate::meter::Meters::new(std::time::Instant::now()),
        }
    }

    fn observe(&mut self, event: Output<'_>, lean: bool) {
        match event {
            Output::Context(tokens) => {
                self.first
                    .get_or_insert(crate::FirstRequest { tokens, lean });
            }
            Output::Usage(rows) => self.usage = Some(rows.to_vec()),
            Output::Meter(event) => self.meters.observe(event, std::time::Instant::now()),
            _ => (),
        }
    }
}

/// What the provider remembers when a turn starts.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Session {
    /// The session it saved for this thread.
    Resume,
    /// Nothing. The request carries the history it needs.
    New,
}

/// The words of one turn, with everything BooCode adds to them.
struct Words {
    text: String,
    /// What a provider that still has the conversation gets.
    resumed: String,
    command: Option<String>,
    shared: crate::Shared,
}

pub(crate) struct Request {
    pub files: Option<crate::files::TurnFiles>,
    pub delegated: bool,
    pub session: Session,
    pub link_pulls: bool,
    pub lean: bool,
    pub reach: crate::harness::Reach,
    /// A skill or command that has to start the prompt's last part.
    pub command: Option<String>,
    /// Gives the agent BooCode's own tools.
    pub control: Option<crate::mcp::Attachment>,
    /// The agent's own tools that stay off.
    pub without: crate::tools::Withheld,
    pub profile: Profile,
    pub roots: Vec<String>,
    pub text: String,
    pub thread: i64,
    pub watch: Option<crate::turn::Watch>,
    /// Seconds it may take, when that is not the usual.
    pub patience: Option<u64>,
    /// Checks what goes to the model and what comes back for saved passwords.
    pub gate: Gate,
}

impl Request {
    /// The agent's own list of steps is shown as the thread's tasks.
    pub(crate) fn planned(&self) -> bool {
        self.watch.as_ref().is_some_and(|w| w.planned)
    }

    /// Earlier messages come along with this one, some from before a password
    /// in them was saved.
    fn checked(&mut self) -> Result<()> {
        self.text = self.gate.outgoing(&self.text, "")?.0;
        if let Some(command) = &mut self.command {
            *command = self.gate.outgoing(command, "")?.0;
        }
        Ok(())
    }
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
        let gate = self.gate()?;
        for file in input.1.iter().take(crate::MAX_FILES) {
            if let Some(text) = file.text(&self.db()?)? {
                gate.attached(&file.name, &text)?;
            }
        }
        let asked = self.before_send(Some(thread), input.0)?;
        let (text, taken) = gate.outgoing(&asked, MESSAGE)?;
        // A quote that was changed no longer reads as its source.
        let same = taken.is_empty() && asked == input.0;
        let quotes = if same || text.starts_with(&crate::Citation::prefix(input.2)?) {
            input.2
        } else {
            &[]
        };
        self.run_prepared((thread, &text, (gate, &taken)), cancel, callbacks, |db| {
            self.start(db, thread, (&text, input.1, quotes), target)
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
        let gate = self.gate()?;
        for (name, bytes) in &files {
            if let Some(text) = crate::files::readable(bytes.as_ref()) {
                gate.attached(name, text)?;
            }
        }
        let (text, taken) = gate.outgoing(text, MESSAGE)?;
        self.run_prepared((thread, &text, (gate, &taken)), cancel, callbacks, |db| {
            let selected = files
                .into_iter()
                .map(|(name, bytes)| Self::stage_in(db, &name, bytes.as_ref()))
                .collect::<Result<Vec<_>>>()?;
            self.start(db, thread, (&text, &selected, &[]), Some(target))
        })
    }

    fn run_prepared(
        &self,
        (thread, prompt, (gate, taken)): (i64, &str, (Gate, &[String])),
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
        let (mut request, turn, recovery) = self.write(prepare)?;
        let (on_saved, mut emit) = callbacks;
        on_saved(turn.clone());
        self.fire(Event::TurnStarted, Some(thread));
        if let Some(note) = Gate::told(taken) {
            emit(Output::Progress(&note));
        }
        request.gate = gate;
        let capture = recovery.map(crate::recovery::Plan::begin);
        let mut log = crate::work::Log::new();
        let mut progress = crate::delegation::Progress::default();
        let mut steps = crate::tasks::Mirror::default();
        let mut tail = crate::TailWriter::new(self, thread, &turn);
        let mut reported = Reported::new();
        let mut flushed = std::time::Instant::now();
        let outcome = request.checked().and_then(|()| {
            provider::execute(&request, cancel, |event| {
                reported.observe(event, request.lean);
                log.flush(request.watch.as_ref(), (thread, &turn), &mut flushed);
                let mut clean = None;
                let mut said = None;
                match event {
                    Output::Tool(tool) => clean = request.gate.tool(tool, &mut emit),
                    Output::Confirmed(text) => said = request.gate.reply(text, "", &mut emit),
                    Output::Permission(Some(_)) => self.fire(Event::NeedsYou, Some(thread)),
                    Output::Plan(plan) => self.planned(&request, &mut steps, plan, &mut emit),
                    _ => (),
                }
                let event = match event {
                    Output::Confirmed(text) => Output::Confirmed(said.as_deref().unwrap_or(text)),
                    Output::Tool(tool) => {
                        let Some(row) = log.record(clean.as_ref().unwrap_or(tool)) else {
                            return;
                        };
                        Output::Tool(row)
                    }
                    other => other,
                };
                if request.delegated
                    && let Some(watch) = &request.watch
                {
                    progress.observe(watch, event);
                }
                if let Some(tail) = &mut tail {
                    tail.observe(event);
                }
                emit(event);
            })
        });
        drop(tail);
        self.save_capture(capture, &mut emit);
        self.settle(&request, (&turn, reported, &log), outcome, emit)
    }

    /// Show the agent's own steps as the thread's tasks.
    fn planned(
        &self,
        request: &Request,
        mirror: &mut crate::tasks::Mirror,
        plan: &[crate::tasks::Step],
        emit: &mut impl FnMut(Output<'_>),
    ) {
        let mut plan = plan.to_vec();
        for step in &mut plan {
            if let Some(clean) = request.gate.reply(&step.title, "", emit) {
                step.title = clean;
            }
        }
        // The list is a view. A turn does not fail over it.
        if let Err(error) = self.write(|db| mirror.follow(db, request.thread, &plan)) {
            emit(Output::Progress(&format!(
                "The task list is behind. {error}"
            )));
        }
    }

    /// Store how the turn ended and say so.
    fn settle(
        &self,
        request: &Request,
        (turn, reported, log): (&str, Reported, &crate::work::Log),
        outcome: Result<String>,
        mut emit: impl FnMut(Output<'_>),
    ) -> Result<()> {
        let thread = request.thread;
        self.note_outcome(&request.profile.name, outcome.as_ref().map(|_| ()));
        let (status, role, text) = match &outcome {
            Ok(body) => ("idle", "assistant", body.clone()),
            Err(Error::Stopped) => ("stopped", "error", "Stopped".into()),
            Err(e) => ("failed", "error", e.to_string()),
        };
        let ended = match status {
            "idle" => Event::TurnFinished,
            "stopped" => Event::TurnStopped,
            _ => Event::TurnFailed,
        };
        let clean = request.gate.reply(&text, "a reply", &mut emit);
        let text = clean.unwrap_or(text);
        if let Some(message) = self.finish(request, (turn, reported), log, (status, role, &text))?
            && let Err(error) = self.learn_after_reply(thread, message)
        {
            self.tell_stopped(thread, &error);
            emit(Output::Progress(&format!(
                "Review Action learning. {error}"
            )));
        }
        self.fire(ended, Some(thread));
        if self.counts().is_ok_and(|(_, running)| running == 0) {
            self.fire(Event::AllDone, Some(thread));
        }
        if status != "stopped" {
            self.capture_turn_failures(thread, status, log.failed());
        }
        if request
            .watch
            .as_ref()
            .is_some_and(|w| w.completed.get().is_some())
            && outcome.is_ok()
        {
            emit(Output::Confirmed(&text));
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
            let (text, said) = if role == "assistant" && crate::goal::active(db, thread)? {
                crate::goal::heard(text)
            } else {
                (text.into(), crate::goal::Said::Nothing)
            };
            let text = text.as_ref();
            db.execute(
                "INSERT INTO messages(thread,role,body) VALUES(?,?,?)",
                params![thread, role, text],
            )?;
            let message = db.last_insert_rowid();
            log.save(db, thread, turn, message)?;
            if let Some(first) = reported.first {
                Self::save_first_request(db, message, first)?;
            }
            reported
                .meters
                .save(db, thread, message, std::time::Instant::now())?;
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
            let said = &said;
            // Asked while the goal still counts, so only one of them goes on.
            crate::tasks::settle(db, thread, status, text)?;
            crate::around::settle(db, thread)?;
            crate::goal::settle(db, thread, &crate::goal::Ended { status, said, text })?;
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
        } else {
            profile.apply_start();
        }
        // A thread that moved to an account without the tier keeps running at standard speed.
        if fast && profile.accepts_speed() {
            profile.apply_speed()?;
        }
        Ok(profile)
    }
    /// The experiments and tools a turn gets, and what it is told besides.
    fn given(
        &self,
        db: &Connection,
        (thread, parent): (i64, Option<i64>),
        profile: &Profile,
    ) -> Result<(Lab, Option<crate::mcp::Attachment>, Option<String>)> {
        // A delegated task gets what its thread was asked to pass on.
        let lab = if parent.is_some() {
            Lab::default()
        } else {
            crate::lab::take(db, thread)?
        };
        let control = if lab.has(Trick::Tools) {
            None
        } else {
            self.attachment(db, thread)?
        };
        // Only an agent with our tools can keep a list or answer the others.
        let mut notes = Vec::new();
        if control.is_some() && crate::mcp::reaches(&profile.command) {
            notes.extend(crate::tasks::brief(db, thread, &profile.command)?);
            // What others run is only a help: a turn starts without it too.
            let commands = self
                .commands(std::time::Duration::from_millis(120))
                .unwrap_or_default();
            notes.extend(crate::around::brief(db, thread, &commands)?);
        }
        notes.extend(self.extension_words(db)?);
        let notes = (!notes.is_empty()).then(|| notes.join("\n\n"));
        Ok((lab, control, notes))
    }

    /// What the person asked, with their goal, tasks and earlier messages.
    fn words(
        db: &Connection,
        at: (i64, Option<i64>),
        (profile, root): (&Profile, Option<&String>),
        asked: &str,
        (lab, notes): (&Lab, Option<String>),
    ) -> Result<Words> {
        let spoken =
            root.map(|root| crate::abilities::speak(profile, std::path::Path::new(root), asked));
        let (said, command) = spoken.map_or((asked.to_owned(), None), |s| (s.text, s.command));
        let told = |text: &str| -> Result<String> {
            let text = crate::goal::brief(db, at.0, text)?;
            Ok(notes
                .as_ref()
                .map_or_else(|| text.to_string(), |more| format!("{text}\n\n{more}")))
        };
        let (text, shared) = context(db, at, (&told(&said)?, asked), lab)?;
        Ok(Words {
            text: lab.asking(text),
            resumed: told(asked)?,
            command,
            shared,
        })
    }

    /// Save what the person sent and mark the thread as running.
    fn heard(
        db: &Connection,
        (thread, project): (i64, i64),
        (prompt, selected, quotes): (&str, &[crate::DraftFile], &[crate::Citation]),
        asked: &str,
        shared: crate::Shared,
    ) -> Result<i64> {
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
        Self::title(db, thread, message, asked)?;
        Ok(message)
    }

    fn start(
        &self,
        db: &Connection,
        thread: i64,
        input: (&str, &[crate::DraftFile], &[crate::Citation]),
        target: Option<&DeliveryTarget>,
    ) -> Result<(Request, String, Option<crate::recovery::Plan>)> {
        let (prompt, selected, _) = input;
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
        let asked = crate::goal::begin(db, thread, prompt)?;
        crate::tasks::begin(db, thread, asked)?;
        let (lab, control, notes) = self.given(db, (thread, parent), &profile)?;
        let words = Self::words(
            db,
            (thread, parent),
            (&profile, roots.first()),
            asked,
            (&lab, notes),
        )?;
        let message = Self::heard(db, (thread, project), input, asked, words.shared)?;
        let files = crate::files::TurnFiles::save(db, message, selected)?;
        let turn = crate::work::start(db, thread, message)?;
        let inbox = crate::alerts::inbox::Inbox::open(db, thread)?;
        let text = inbox.as_ref().map(|v| v.include(&words.text));
        let text = text.unwrap_or(words.text);
        let request = Request {
            lean: Self::lean_in(db, &profile.command)?
                || (lab.has(Trick::Lean) && crate::harness::supports(&profile.command)),
            reach: Self::thread_reach_in(db, thread)?,
            command: words.command,
            control,
            without: crate::tools::Withheld::of(db, &profile.command)?,
            session: if lab.on {
                Session::New
            } else {
                Session::Resume
            },
            files,
            link_pulls: true,
            delegated: parent.is_some(),
            watch: Some(crate::turn::Watch::new(
                self,
                thread,
                &turn,
                &words.resumed,
                inbox,
            )?),
            profile,
            roots,
            text,
            thread,
            patience: None,
            gate: Gate::default(),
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

/// The request text, from the prompt with what BooCode adds and the one the
/// person wrote, and how much earlier conversation it carries.
pub(crate) fn context(
    db: &Connection,
    (thread, parent): (i64, Option<i64>),
    (prompt, asked): (&str, &str),
    lab: &Lab,
) -> Result<(String, crate::Shared)> {
    let (most, looked) = if lab.on {
        (HISTORY_BYTES.saturating_mul(4), crate::lab::LOOKED)
    } else {
        (HISTORY_BYTES, 32)
    };
    let mut past = earlier(db, (thread, parent), looked, most)?;
    past.reverse();
    let parts: Vec<String> = if lab.on {
        lab.choose(&past, asked)
    } else {
        past.iter().map(|p| p.text.clone()).collect()
    };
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
    let gone = past.len().saturating_sub(parts.len());
    if parts.is_empty() {
        return Ok((prompt.to_owned(), shared));
    }
    let note = if gone == 0 {
        String::new()
    } else {
        format!("[{gone} earlier messages of thread {thread} are not here]\n")
    };
    Ok((
        format!(
            "Conversation history for context:\n{note}{}\nCurrent request:\n{prompt}",
            parts.concat()
        ),
        shared,
    ))
}

/// Earlier messages, newest first, up to `most` bytes.
fn earlier(
    db: &Connection,
    (thread, parent): (i64, Option<i64>),
    looked: u32,
    most: usize,
) -> Result<Vec<Past>> {
    let mut stmt = db.prepare(
        "SELECT role,substr(body,1,8192),
                CASE WHEN length(body)>32768 THEN substr(body,-24576) ELSE substr(body,8193) END,
                length(body)>32768 FROM messages m
         WHERE role!='error' AND (thread=?1 OR
         (thread=?2 AND id<=(SELECT last_message FROM handoffs WHERE child=?1)
          AND coalesce((SELECT version FROM message_versions WHERE message=m.id),0)
             =coalesce((SELECT version FROM handoff_revisions WHERE child=?1 AND message=m.id),0)))
         ORDER BY id DESC LIMIT ?3",
    )?;
    let mut past = Vec::new();
    let mut bytes = 0usize;
    let mut rows = stmt.query(params![thread, parent, looked])?;
    for _ in 0..looked {
        let Some(row) = rows.next()? else { break };
        let role: String = row.get(0)?;
        let text = history_item(row)?;
        bytes = bytes.saturating_add(text.len());
        if bytes > most {
            break;
        }
        past.push(Past {
            asked: role == "user",
            text,
        });
    }
    Ok(past)
}
