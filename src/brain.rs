mod attempts;
mod commands;
mod decisions;
mod intent;
mod learning;
mod menu;
mod naming;
mod reduction;
pub mod skills;
mod suggest;
use crate::{
    Result, Store, check,
    rpc::{self, invalid, string},
};
pub use attempts::FailedCounts;
pub use decisions::PickHistory;
pub use intent::ActionMatch;
pub use learning::{CountLesson, Teach};
pub(crate) use reduction::may_observe;
use rusqlite::params;
use serde_json::{Value, json};
pub use suggest::{CountReview, Suggestion};
use tokio::process::Command;

#[derive(Clone, Debug)]
pub enum Brain {
    Observe(String, String),
    ObserveTotal(String, String, String),
    ObserveMatching(String, String),
    Menu(Vec<String>),
    Suggest(String),
    Consult(String),
    Pick(String, u8),
    Run(String),
    Explain(String),
    Actions,
    History,
    Stats,
    Undo(u64),
    Memory(String),
    Skills(String),
    Learn(String, String, String, Option<u64>),
    Verify(u64),
    Optimize(u64),
    Feedback(String),
    Inspect(u64),
    Correct(u64),
    Forget(u64),
    Export(String, u64, String),
    Import(String, Value),
}

impl Brain {
    fn observing(&self) -> bool {
        matches!(
            self,
            Self::Observe(..) | Self::ObserveMatching(..) | Self::ObserveTotal(..)
        )
    }

    fn op(&self) -> &'static str {
        match self {
            Self::Observe(..) | Self::ObserveMatching(..) | Self::ObserveTotal(..) => "observe",
            Self::Menu(_) => "menu",
            Self::Suggest(_) => "suggest",
            Self::Consult(_) => "consult",
            Self::Pick(..) => "pick",
            Self::Run(_) => "run",
            Self::Explain(_) => "explain",
            Self::Actions => "actions",
            Self::History => "history",
            Self::Stats => "stats",
            Self::Undo(_) => "undo",
            Self::Memory(_) => "memory",
            Self::Skills(_) => "skills",
            Self::Learn(..) => "learn",
            Self::Verify(_) => "verify",
            Self::Optimize(_) => "optimize",
            Self::Feedback(_) => "feedback",
            Self::Inspect(_) => "inspect",
            Self::Correct(_) => "correct",
            Self::Forget(_) => "forget",
            Self::Export(..) => "export",
            Self::Import(..) => "import",
        }
    }
}

const POLICY: [&str; 4] = ["PBRAIN_RECORD", "BS_RECORD", "PBRAIN_LEARN", "BS_LEARN"];

fn policy(action: &Brain) -> Result<()> {
    if action.observing()
        || matches!(
            action,
            Brain::Optimize(_)
                | Brain::Learn(..)
                | Brain::Verify(_)
                | Brain::Import(..)
                | Brain::Feedback(_)
        )
    {
        learning_policy()?;
    }
    Ok(())
}

fn learning_policy() -> Result<()> {
    for key in POLICY {
        if let Ok(value) = std::env::var(key)
            && matches!(
                value.trim().to_ascii_lowercase().as_str(),
                "off" | "no" | "0" | "false"
            )
        {
            return Err(invalid(&format!("Recording or learning disabled by {key}")));
        }
    }
    Ok(())
}

fn command(root: &str) -> Result<Command> {
    let engine = std::env::current_exe()?
        .canonicalize()?
        .with_file_name("pbraincode-engine");
    let mut cmd = if engine.try_exists()? {
        Command::new(engine)
    } else {
        Command::new("pbrain")
    };
    cmd.current_dir(root).env_clear();
    for key in [
        "HOME",
        "PATH",
        "LANG",
        "TMPDIR",
        "XDG_DATA_HOME",
        "XDG_STATE_HOME",
        "XDG_CONFIG_HOME",
        "XDG_CACHE_HOME",
        "PBRAIN_HOME",
        "PBRAIN_STATE",
        "PBRAIN_DB",
    ]
    .into_iter()
    .chain(POLICY)
    {
        if let Some(value) = std::env::var_os(key) {
            cmd.env(key, value);
        }
    }
    Ok(cmd)
}

struct Scope {
    thread: i64,
    root: String,
    provider: String,
    id: String,
    last_message: i64,
    review: Option<[u8; 32]>,
    failures: FailedCounts,
}

impl Store {
    fn brain_scope(&self, thread: i64) -> Result<Scope> {
        self.count_scope(thread, true)
    }

    fn count_scope(&self, thread: i64, idle: bool) -> Result<Scope> {
        let db = self.writer()?;
        let current = Self::stored_thread(&db, thread)?;
        check(
            !idle || current.status == "idle",
            "Choose an idle conversation",
        )?;
        let roots = Self::context_roots(&db, current.project, thread)?;
        let root = roots
            .into_iter()
            .next()
            .ok_or_else(|| invalid("No project folder"))?;
        let (id, last_message) = db.query_row(
            "SELECT lower(hex(randomblob(16))),coalesce(max(id),0) FROM messages WHERE thread=?",
            [thread],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        Ok(Scope {
            thread,
            root,
            provider: current.provider,
            id,
            last_message,
            review: None,
            failures: FailedCounts::read(&db, thread)?,
        })
    }

    fn observe(&self, scope: &Scope, task: &reduction::Task<'_>) -> Result<Value> {
        let observation = task.example(&scope.root, &scope.provider)?;
        let text = string(&observation, "text")?;
        let answer = string(&observation, "answer")?;
        self.write(|db| {
            self.check_learning(db, scope)?;
            let (message, ask, reply): (i64, String, String) = db
                .query_row(
                    "SELECT a.id,q.body,a.body FROM messages a
                 JOIN count_evidence e ON e.message=a.id JOIN messages q ON q.id=e.prompt
                 WHERE a.thread=?1 AND a.id=(SELECT max(id) FROM messages WHERE thread=?1)
                 AND q.thread=a.thread AND e.root=?2 AND e.provider=?3
                 AND NOT EXISTS(SELECT 1 FROM message_versions WHERE message IN (q.id,a.id))",
                    params![scope.thread, scope.root, scope.provider],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .map_err(|_| {
                    invalid(
                        "Use a new, unedited count from a non-BrainShell provider in this folder",
                    )
                })?;
            check(
                message == scope.last_message
                    && reduction::request_matches(&ask, text)
                    && reply.trim() == answer,
                "The request or provider answer did not match the file",
            )?;
            let n = db.execute(
                "UPDATE count_evidence SET request=? WHERE message=? AND request IS NULL",
                params![scope.id, message],
            )?;
            check(
                n == 1,
                "Example already submitted. Review pbrain history before trying a new turn",
            )?;
            Ok(())
        })?;
        Ok(observation)
    }

    fn brain_request(&self, scope: &Scope, action: &Brain) -> Result<Value> {
        let mut body = match action {
            Brain::Run(text) | Brain::Explain(text) => {
                crate::validate_body(text)?;
                if matches!(action, Brain::Run(_)) {
                    self.import_prompts(std::slice::from_ref(text))?;
                }
                json!({"text":text})
            }
            _ => match action.teaching()? {
                Some(task) => self.observe(scope, &task)?,
                None => action.fields()?,
            },
        };
        let fields = body
            .as_object_mut()
            .ok_or_else(|| invalid("Invalid request"))?;
        fields.insert("version".into(), json!(1));
        fields.insert("id".into(), json!(scope.id));
        fields.insert("op".into(), json!(action.op()));
        fields.insert("consent".into(), json!(true));
        Ok(body)
    }

    /// Explicitly share a typed request with the installed project-local pbrain CLI.
    /// # Errors
    /// Rejects absent consent, incompatible servers, stale evidence or unverified results.
    pub fn brain(&self, thread: i64, action: &Brain, consent: bool) -> Result<Value> {
        check(
            consent,
            "Explicit consent required. Review the project and add --consent",
        )?;
        policy(action)?;
        let _guard = self.lock(thread)?;
        let scope = self.brain_scope(thread)?;
        if action.observing()
            || matches!(
                action,
                Brain::Undo(_) | Brain::Forget(_) | Brain::Correct(_)
            )
        {
            self.stop_learning(thread)?;
        }
        let data = self.brain_in(&scope, action)?;
        self.tell_brain(thread, action, &data, &commands::report(action, &data));
        Ok(data)
    }

    fn brain_in(&self, scope: &Scope, action: &Brain) -> Result<Value> {
        if let Some(result) = naming::named(self, scope, action) {
            return result;
        }

        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        runtime.block_on(async {
            match action {
                Brain::Run(text) if reduction::canonical(text).is_some() => {
                    rpc::protocol(command(&scope.root)?, &["actions", "run"]).await?;
                    self.run_count(scope, text, None).await
                }
                Brain::Menu(parts) => self.menu(scope, parts).await,
                Brain::Suggest(text) => self.suggest_count(scope, text, false).await,
                Brain::Consult(text) => self.suggest_count(scope, text, true).await,
                Brain::Pick(id, number) => self.pick(scope, id, *number).await,
                _ => {
                    rpc::protocol(command(&scope.root)?, &[action.op()]).await?;
                    self.call_brain(scope, action).await
                }
            }
        })
    }

    async fn call_brain(&self, scope: &Scope, action: &Brain) -> Result<Value> {
        let body = self.brain_request(scope, action)?;
        let mut cmd = command(&scope.root)?;
        cmd.arg("rpc");
        let output = rpc::exchange(cmd, Some(&body)).await?;
        let mut response = rpc::event(output.trim(), &scope.id)?;
        check(
            string(&response, "type")? == "result",
            "Missing terminal pbrain result",
        )?;
        let mut data = response
            .get_mut("data")
            .filter(|v| v.is_object())
            .ok_or_else(|| invalid("Missing pbrain data"))?
            .take();
        validate_result(action, &data)?;
        if matches!(action, Brain::Actions | Brain::History) {
            let db = self.db()?;
            let project = Self::stored_thread(&db, scope.thread)?.project;
            let local =
                naming::catalog(&db, project, &scope.root, matches!(action, Brain::History))?;
            if !local.is_empty() {
                let rows = data
                    .get_mut(action.op())
                    .and_then(Value::as_array_mut)
                    .ok_or_else(|| invalid("Invalid Action list"))?;
                let values = local
                    .iter()
                    .map(serde_json::to_value)
                    .collect::<serde_json::Result<Vec<_>>>()?;
                rows.splice(..0, values);
            }
        }
        Ok(data)
    }
}

fn validate_result(action: &Brain, data: &Value) -> Result<()> {
    let observed = action.observing();
    if observed || matches!(action, Brain::Run(_)) {
        check(
            !string(data, "action")?.is_empty()
                && data.get("revision").and_then(Value::as_u64).is_some(),
            "Missing action identity",
        )?;
    }
    match action {
        _ if observed => check(
            data.get("verified") == Some(&Value::Bool(true))
                && matches!(string(data, "status")?, "active" | "candidate"),
            "Observation was not verified",
        ),
        Brain::Run(_) => check(
            !string(data, "text")?.is_empty()
                && ["inference", "tokens"]
                    .iter()
                    .all(|k| data.get(k).and_then(Value::as_u64) == Some(0)),
            "Reuse did not establish zero inference and tokens",
        ),
        Brain::Feedback(_) => check(
            data.get("recorded") == Some(&Value::Bool(true)),
            "Feedback was not recorded",
        ),
        Brain::Optimize(n) => commands::measurement(*n, data),
        Brain::Export(name, _, scope) => {
            let record = data
                .get("bundle")
                .ok_or_else(|| invalid("Missing bundle"))?;
            commands::bundle(record, scope)?;
            check(
                string(record, "name")? == name
                    && data.as_object().is_some_and(|obj| obj.len() == 1),
                "Unexpected exported record",
            )
        }
        Brain::Import(_, bundle) => check(
            string(data, "name")? == string(bundle, "name")?
                && data.get("revision").and_then(Value::as_u64).is_some()
                && (string(data, "status")? == "staged"
                    || data.get("duplicate") == Some(&Value::Bool(true))),
            "Record was not staged",
        ),
        _ => Ok(()),
    }
}

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize, PartialEq, Eq)]
pub struct ActionRevision {
    pub action: String,
    pub revision: u64,
    pub status: String,
    #[serde(default)]
    pub created: Option<i64>,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
}

impl ActionRevision {
    /// Display a compact number while retaining the full revision for commands.
    #[must_use]
    pub fn label(&self) -> String {
        match self.revision.checked_sub(naming::BASE) {
            Some(index) if self.format.is_some() => format!("n{}", index.saturating_add(1)),
            _ => format!("r{}", self.revision),
        }
    }
}

#[derive(Debug, Default)]
pub struct ActionLog {
    pub actions: Vec<ActionRevision>,
    pub history: Vec<ActionRevision>,
}

async fn records(root: &str, op: &str, id: &str) -> Result<Vec<ActionRevision>> {
    let mut cmd = command(root)?;
    cmd.arg("rpc");
    let request = json!({"version":1,"id":id,"op":op});
    let output = rpc::exchange(cmd, Some(&request)).await?;
    let mut reply = rpc::event(output.trim(), id)?;
    check(string(&reply, "type")? == "result", "Missing action result")?;
    let items = reply
        .get_mut("data")
        .and_then(|data| data.get_mut(op))
        .filter(|list| list.as_array().is_some_and(|a| a.len() <= 4096))
        .ok_or_else(|| invalid("Invalid action list"))?;
    let mut rows: Vec<ActionRevision> = serde_json::from_value(items.take())?;
    for row in &rows {
        for value in [
            Some(&row.action),
            Some(&row.status),
            row.source.as_ref(),
            row.author.as_ref(),
        ]
        .into_iter()
        .flatten()
        {
            check(
                value.len() <= 512 && !value.chars().any(char::is_control),
                "Invalid action metadata",
            )?;
        }
    }
    rows.sort_by_key(|r| std::cmp::Reverse(r.revision));
    Ok(rows)
}

impl Store {
    /// Read project action metadata on explicit navigation, without sharing conversation content.
    /// # Errors
    /// Refuses unregistered or replaced roots and malformed or incompatible runtime responses.
    pub fn action_log(&self, project: i64, root: &str) -> Result<ActionLog> {
        let db = self.writer()?;
        Self::scope(&db, project, Some(root))?;
        crate::folder::verify_root(&db, project, root)?;
        let nonce: String = db.query_row("SELECT lower(hex(randomblob(16)))", [], |r| r.get(0))?;
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        runtime.block_on(async {
            rpc::protocol(command(root)?, &["actions", "history"]).await?;
            let mut actions = naming::catalog(&db, project, root, false)?;
            let mut history = naming::catalog(&db, project, root, true)?;
            actions.extend(records(root, "actions", &format!("{nonce}-a")).await?);
            history.extend(records(root, "history", &format!("{nonce}-h")).await?);
            crate::folder::verify_root(&db, project, root)?;
            Ok(ActionLog { actions, history })
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionEvidence {
    pub operation: String,
    pub examples: usize,
    pub reads: Vec<String>,
}

fn evidence(data: &Value, item: &ActionRevision) -> Result<ActionEvidence> {
    check(
        string(data, "name")? == item.action
            && data.get("revision").and_then(Value::as_u64) == Some(item.revision),
        "Action changed. Refresh its history.",
    )?;
    let body = data.get("body").ok_or_else(|| invalid("No action body"))?;
    let operation = string(body, "op")?;
    check(
        operation.len() <= 128 && !operation.chars().any(char::is_control),
        "Invalid operation label",
    )?;
    let examples = body
        .get("samples")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    let reads = body
        .pointer("/shape/nodes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .take(32)
        .filter_map(|node| node.get("reduce")?.as_str())
        .filter(|r| matches!(*r, "lines" | "words" | "bytes"))
        .map(str::to_owned)
        .collect();
    Ok(ActionEvidence {
        operation: operation.into(),
        examples,
        reads,
    })
}

impl Store {
    /// Read the typed shape of a single revision without exporting its training inputs.
    /// # Errors
    /// Fails for a changed project root, missing runtime, or mismatched record.
    pub fn action_evidence(
        &self,
        project: i64,
        root: &str,
        item: &ActionRevision,
    ) -> Result<ActionEvidence> {
        let db = self.writer()?;
        Self::scope(&db, project, Some(root))?;
        crate::folder::verify_root(&db, project, root)?;
        if item.revision >= naming::BASE {
            return naming::inspect(&db, project, root, item);
        }
        let id: String = db.query_row("SELECT lower(hex(randomblob(16)))", [], |r| r.get(0))?;
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        runtime.block_on(async {
            rpc::protocol(command(root)?, &["inspect"]).await?;
            let mut cmd = command(root)?;
            cmd.arg("rpc");
            let body = json!({"version":1,"id":id,"op":"inspect","revision":item.revision});
            let output = rpc::exchange(cmd, Some(&body)).await?;
            let reply = rpc::event(output.trim(), &id)?;
            check(
                string(&reply, "type")? == "result",
                "Missing inspection result",
            )?;
            crate::folder::verify_root(&db, project, root)?;
            evidence(
                reply
                    .get("data")
                    .ok_or_else(|| invalid("Missing action detail"))?,
                item,
            )
        })
    }
}
