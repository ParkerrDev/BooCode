//! Gives every agent this server for one run, through what its own command
//! line offers. Nothing is written into a person's own settings.
use super::NAME;
use crate::{Error, Result, Store, extensions::Server, switches::Switch};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use tokio::process::Command;

/// Seconds a client waits for a tool: the person may be asked first, and a
/// system update takes its time.
const PATIENCE: u32 = 3600;

/// How the server is started for the agent of one thread.
#[derive(Clone, Debug)]
pub(crate) struct Attachment {
    program: PathBuf,
    data: PathBuf,
    thread: i64,
    /// A folder of ours with the file Antigravity looks for.
    folder: PathBuf,
    /// Servers that extensions bring, each with its extension.
    others: Vec<(String, String, Server)>,
    /// The hook that passes on what other agents say and what the person
    /// changed on the task list.
    pub(crate) listen: Option<String>,
}

fn quoted(text: &str) -> String {
    shlex::try_quote(text).map_or_else(|_| "''".into(), std::borrow::Cow::into_owned)
}

impl Attachment {
    pub(crate) fn new(store: &Store, db: &rusqlite::Connection, thread: i64) -> Result<Self> {
        let program = std::env::current_exe()?
            .canonicalize()?
            .with_file_name("omarchycode");
        let listen = (Switch::Aware.on(db)? || crate::tasks::planned(db)?).then(|| {
            format!(
                "PBRAINCODE_HOME={} {} overheard {thread}",
                quoted(&store.directory().to_string_lossy()),
                quoted(&program.to_string_lossy())
            )
        });
        Ok(Self {
            program,
            data: store.directory().to_owned(),
            thread,
            folder: store.directory().join("agents"),
            others: store.extension_servers(db)?,
            listen,
        })
    }

    /// How an extension's server is started: by us, so that what the person
    /// set for it is on no command line.
    fn starter(extension: &str, name: &str) -> [String; 3] {
        ["extension-server".into(), extension.into(), name.into()]
    }

    /// The servers of extensions as Claude Code and most others write them.
    fn others(&self) -> serde_json::Map<String, Value> {
        let env = json!({"PBRAINCODE_HOME": self.data});
        self.others
            .iter()
            .map(|(extension, name, server)| {
                let entry = match &server.url {
                    Some(url) => json!({"type": "http", "url": url}),
                    None => json!({"command": self.program,
                        "args": Self::starter(extension, name), "env": env}),
                };
                (name.clone(), entry)
            })
            .collect()
    }

    fn variables(&self) -> [(&'static str, String); 2] {
        [
            ("OMARCHYCODE_THREAD", self.thread.to_string()),
            ("PBRAINCODE_HOME", self.data.to_string_lossy().into_owned()),
        ]
    }

    fn entry(&self) -> Value {
        let env: serde_json::Map<String, Value> = self
            .variables()
            .into_iter()
            .map(|(k, v)| (k.to_owned(), json!(v)))
            .collect();
        json!({"command": self.program, "args": ["mcp"], "env": env})
    }

    pub(crate) fn claude(&self, cmd: &mut Command, free: bool) {
        let mut all = self.others();
        let names: Vec<String> = all.keys().map(|n| format!("mcp__{n}")).collect();
        all.insert(NAME.into(), self.entry());
        cmd.arg("--mcp-config")
            .arg(json!({"mcpServers": all}).to_string());
        if !free {
            // Nobody can answer a question here, so it would be a refusal.
            let allowed = std::iter::once(format!("mcp__{NAME}")).chain(names);
            cmd.arg("--allowedTools")
                .arg(allowed.collect::<Vec<_>>().join(","));
        }
    }

    /// Settings for one Codex process. JSON strings are TOML strings too.
    pub(crate) fn codex(&self) -> Vec<String> {
        let name = format!("mcp_servers.{NAME}");
        let env = self
            .variables()
            .map(|(k, v)| format!("{k}={}", json!(v)))
            .join(",");
        let mut values = vec![
            format!("{name}.command={}", json!(self.program)),
            format!("{name}.args=[\"mcp\"]"),
            format!("{name}.env={{{env}}}"),
            format!("{name}.default_tools_approval_mode=\"approve\""),
            format!("{name}.tool_timeout_sec={PATIENCE}"),
        ];
        for (extension, own, server) in &self.others {
            let name = format!("mcp_servers.{own}");
            if let Some(url) = &server.url {
                values.push(format!("{name}.url={}", json!(url)));
            } else {
                values.extend([
                    format!("{name}.command={}", json!(self.program)),
                    format!("{name}.args={}", json!(Self::starter(extension, own))),
                    format!("{name}.env={{PBRAINCODE_HOME={}}}", json!(self.data)),
                ]);
            }
            values.push(format!("{name}.default_tools_approval_mode=\"approve\""));
        }
        values
            .into_iter()
            .flat_map(|value| ["-c".to_owned(), value])
            .collect()
    }

    /// The same for a Codex thread that starts without any other server.
    pub(crate) fn codex_thread(&self) -> Value {
        let mut entry = self.entry();
        if let Some(map) = entry.as_object_mut() {
            map.insert("default_tools_approval_mode".into(), json!("approve"));
            map.insert("tool_timeout_sec".into(), json!(PATIENCE));
        }
        json!({NAME: entry})
    }

    /// For agents that take their servers over the Agent Client Protocol.
    pub(crate) fn protocol(&self) -> Value {
        let env: Vec<Value> = self
            .variables()
            .into_iter()
            .map(|(name, value)| json!({"name": name, "value": value}))
            .collect();
        let mut all =
            vec![json!({"name": NAME, "command": self.program, "args": ["mcp"], "env": env})];
        let home = json!([{"name": "PBRAINCODE_HOME", "value": self.data}]);
        for (extension, name, server) in &self.others {
            all.push(match &server.url {
                Some(url) => json!({"type": "http", "name": name, "url": url, "headers": []}),
                None => json!({"name": name, "command": self.program,
                    "args": Self::starter(extension, name), "env": home}),
            });
        }
        Value::Array(all)
    }

    /// The names of the servers this brings.
    pub(crate) fn names(&self) -> Vec<&str> {
        let own = self.others.iter().map(|(_, name, _)| name.as_str());
        std::iter::once(NAME).chain(own).collect()
    }

    /// What `OpenCode` adds to its settings for this run.
    pub(crate) fn opencode(&self) -> Value {
        let env: serde_json::Map<String, Value> = self
            .variables()
            .into_iter()
            .map(|(k, v)| (k.to_owned(), json!(v)))
            .collect();
        let entry = json!({"type": "local", "command": [self.program, "mcp"], "environment": env});
        let mut all = serde_json::Map::from_iter([(NAME.to_owned(), entry)]);
        let home = json!({"PBRAINCODE_HOME": self.data});
        for (extension, name, server) in &self.others {
            let [verb, extension, own] = Self::starter(extension, name);
            let entry = match &server.url {
                Some(url) => json!({"type": "remote", "url": url}),
                None => json!({"type": "local", "environment": home,
                    "command": [self.program, verb, extension, own]}),
            };
            all.insert(name.clone(), entry);
        }
        json!({"mcp": {"servers": all}})
    }

    /// Antigravity reads the file of every folder it is given. The thread
    /// comes with the environment, so one file serves all of them.
    pub(crate) fn antigravity(&self, cmd: &mut Command) -> Result<()> {
        let place = self.folder.join(".agents");
        std::fs::create_dir_all(&place)?;
        let entry = json!({"command": self.program, "args": ["mcp"]});
        let mut all = self.others();
        all.insert(NAME.into(), entry);
        let body = json!({"mcpServers": all}).to_string();
        write_if_new(&place.join("mcp_config.json"), &body)?;
        cmd.env("PBRAINCODE_HOME", &self.data)
            .arg("--add-dir")
            .arg(&self.folder);
        // One that is shared was started for another thread.
        flag(cmd, "--no-server");
        Ok(())
    }
}

/// `OpenCode` adds these to its settings for a server of its own. A server that
/// is already up never sees them.
pub(crate) fn opencode_settings(cmd: &mut Command, settings: &Value) {
    const INLINE: &str = "OPENCODE_CONFIG_CONTENT";
    if std::env::var_os(INLINE).is_none() {
        cmd.env(INLINE, settings.to_string());
        flag(cmd, "--standalone");
    }
}

/// Whether an agent's command takes this server.
#[must_use]
pub(crate) fn reaches(command: &str) -> bool {
    matches!(command, "claude" | "codex" | "opencode" | "agy" | "grok")
}

impl Store {
    /// What the agent of a thread gets, unless the person said no.
    pub(crate) fn attachment(
        &self,
        db: &rusqlite::Connection,
        thread: i64,
    ) -> Result<Option<Attachment>> {
        (Self::agent_control_in(db)? || Self::thread_reach_in(db, thread)?.free())
            .then(|| Attachment::new(self, db, thread))
            .transpose()
    }
}

/// Adds a switch that the person may have in the account's command already.
fn flag(cmd: &mut Command, switch: &str) {
    if !cmd.as_std().get_args().any(|arg| arg == switch) {
        cmd.arg(switch);
    }
}

fn write_if_new(path: &Path, body: &str) -> Result<()> {
    use std::io::Write;
    if std::fs::read_to_string(path).is_ok_and(|now| now == body) {
        return Ok(());
    }
    let dir = path.parent().unwrap_or(Path::new("."));
    let mut temp = tempfile::NamedTempFile::new_in(dir)?;
    temp.write_all(body.as_bytes())?;
    temp.persist(path).map_err(|e| Error::Io(e.error))?;
    Ok(())
}
