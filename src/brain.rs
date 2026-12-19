mod commands;
use crate::{
    Result, Store, check,
    rpc::{self, invalid, string},
};
use rusqlite::params;
use serde_json::{Value, json};
use std::{
    fs::File,
    io::Read,
    path::{Component, Path},
};
use tokio::process::Command;

#[derive(Clone, Debug)]
pub enum Brain {
    Observe(String, String),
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
    fn op(&self) -> &'static str {
        match self {
            Self::Observe(..) => "observe",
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

fn count(root: &str, kind: &str, file: &str) -> Result<String> {
    check(
        !file.is_empty()
            && file.len() <= 1024
            && file
                .chars()
                .all(|c| c.is_alphanumeric() || "-._/".contains(c)),
        "Choose a project-relative text file",
    )?;
    let mut path = Path::new(root).to_owned();
    for part in Path::new(file).components() {
        let Component::Normal(name) = part else {
            return Err(invalid("Path leaves this project"));
        };
        path.push(name);
        check(
            !path.symlink_metadata()?.is_symlink(),
            "Cannot share a symlink",
        )?;
    }
    check(
        path.is_file() && path.canonicalize()?.starts_with(root),
        "Choose a regular file in this project",
    )?;
    let mut data = String::new();
    File::open(path)?
        .take(8_388_609)
        .read_to_string(&mut data)?;
    check(
        data.len() <= 8_388_608 && !data.contains('\0'),
        "Choose a text file up to 8 MiB",
    )?;
    let value = match kind {
        "lines" => data.lines().count(),
        "words" => data.split_whitespace().count(),
        "bytes" => data.len(),
        _ => return Err(invalid("Choose lines, words or bytes")),
    };
    Ok(value.to_string())
}

const POLICY: [&str; 4] = [
    "ACTIONSHELLENGINE_RECORD",
    "BS_RECORD",
    "ACTIONSHELLENGINE_LEARN",
    "BS_LEARN",
];

fn policy(action: &Brain) -> Result<()> {
    if matches!(
        action,
        Brain::Observe(..)
            | Brain::Optimize(_)
            | Brain::Learn(..)
            | Brain::Verify(_)
            | Brain::Import(..)
            | Brain::Feedback(_)
    ) {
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
    }
    Ok(())
}

fn command(root: &str) -> Result<Command> {
    let engine = std::env::current_exe()?
        .canonicalize()?
        .with_file_name("boocode-engine");
    let mut cmd = if engine.try_exists()? {
        Command::new(engine)
    } else {
        Command::new("actionshellengine")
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
        "ACTIONSHELLENGINE_HOME",
        "ACTIONSHELLENGINE_STATE",
        "ACTIONSHELLENGINE_DB",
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
}

impl Store {
    fn brain_scope(&self, thread: i64) -> Result<Scope> {
        let current = self.thread_by_id(thread)?;
        check(current.status == "idle", "Choose an idle conversation")?;
        let db = self.db()?;
        let roots = Self::context_roots(&db, current.project, thread)?;
        let root = roots
            .into_iter()
            .next()
            .ok_or_else(|| invalid("No project folder"))?;
        let id = db.query_row("SELECT lower(hex(randomblob(16)))", [], |r| r.get(0))?;
        Ok(Scope {
            thread,
            root,
            provider: current.provider,
            id,
        })
    }

    fn observe(&self, scope: &Scope, kind: &str, file: &str) -> Result<Value> {
        let answer = count(&scope.root, kind, file)?;
        let text = format!("count {kind} in {file}");
        self.write(|db| {
            let (message,ask,reply):(i64,String,String)=db.query_row(
                "SELECT a.id,q.body,a.body FROM messages a
                 JOIN count_evidence e ON e.message=a.id JOIN messages q ON q.id=e.prompt
                 WHERE a.thread=?1 AND a.id=(SELECT max(id) FROM messages WHERE thread=?1)
                 AND q.thread=a.thread AND e.root=?2 AND e.provider=?3
                 AND NOT EXISTS(SELECT 1 FROM message_versions WHERE message IN (q.id,a.id))",
                params![scope.thread,scope.root,scope.provider], |r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))
            ).map_err(|_|invalid("Use a new, unedited count from a non-ActionShell provider in this folder"))?;
            check(ask==text && reply.trim()==answer,"The request or provider answer did not match the file")?;
            let n=db.execute("UPDATE count_evidence SET request=? WHERE message=? AND request IS NULL",
                params![scope.id,message])?;
            check(n==1,"Example already submitted. Review actionshellengine history before trying a new turn")?;
            Ok(json!({"source":scope.provider,"text":text,"answer":answer,"steps":[{"op":kind,"path":file}]}))
        })
    }

    fn brain_request(&self, scope: &Scope, action: &Brain) -> Result<Value> {
        let mut body = match action {
            Brain::Observe(kind, file) => self.observe(scope, kind, file)?,
            Brain::Run(text) | Brain::Explain(text) => {
                crate::validate_body(text)?;
                if matches!(action, Brain::Run(_)) {
                    self.import_prompts(std::slice::from_ref(text))?;
                }
                json!({"text":text})
            }
            _ => action.fields()?,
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

    /// Explicitly share a typed request with the installed project-local actionshellengine CLI.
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
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        runtime.block_on(async {
            rpc::protocol(command(&scope.root)?, &[action.op()]).await?;
            let body = self.brain_request(&scope, action)?;
            let mut cmd = command(&scope.root)?;
            cmd.arg("rpc");
            let output = rpc::exchange(cmd, Some(&body)).await?;
            let mut response = rpc::event(output.trim(), &scope.id)?;
            check(
                string(&response, "type")? == "result",
                "Missing terminal actionshellengine result",
            )?;
            let data = response
                .get_mut("data")
                .filter(|v| v.is_object())
                .ok_or_else(|| invalid("Missing actionshellengine data"))?
                .take();
            validate_result(action, &data)?;
            Ok(data)
        })
    }
}

fn validate_result(action: &Brain, data: &Value) -> Result<()> {
    if matches!(action, Brain::Observe(..) | Brain::Run(_)) {
        check(
            !string(data, "action")?.is_empty()
                && data.get("revision").and_then(Value::as_u64).is_some(),
            "Missing action identity",
        )?;
    }
    match action {
        Brain::Observe(..) => check(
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
