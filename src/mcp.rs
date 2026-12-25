//! `BooCode`'s own MCP server: the app as a set of tools, so a person can ask
//! an agent for anything they could click. It speaks JSON-RPC over the pipes
//! it is given and works through the same checked operations as the window,
//! which shows every change at once because both read one workspace.
mod around;
mod attach;
mod catalog;
mod change;
mod extend;
mod goals;
mod launch;
mod preferences;
mod projects;
mod providers;
mod tasks;
#[cfg(test)]
mod tests;
mod threads;

pub(crate) use attach::{Attachment, opencode_settings, reaches};
pub use preferences::{Kind, PREFS, Pref};
pub use projects::{PAGES, Show};
pub(crate) use threads::now;

use crate::{Error, Result, Store, rpc::invalid};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::io::{BufRead, Read, Write};

/// The name agents know the server by.
pub const NAME: &str = "boocode";
const PROTOCOL: &str = "2025-06-18";
const MAX_LINE: u64 = 4 * 1024 * 1024;

const ABOUT: &str = "BooCode is the app you are running in. These tools are its controls: \
threads, projects, providers and accounts, models, presets, fallback order, settings, the window \
itself, and the state of this computer. When the person asks BooCode to do or change something, \
do it with these tools instead of explaining where to click. Leave out `thread` to mean the \
thread you are in. For work with more than one step keep the task list the person sees over \
the prompt: add_tasks first, update_tasks as you go. Other agents may work here too: settle \
who does what with `say`, never in a thread, and without asking the person. Changes show in the open window at once. Never edit BooCode's files yourself.";

const OFF: &str = "The person turned this off. Agents may not see or change BooCode until it is \
turned on in Settings, Agent access.";

/// The tools that change nothing an open window shows.
const READS: [&str; 11] = [
    "around",
    "read_chat",
    "leftovers",
    "status",
    "list_threads",
    "read_thread",
    "list_providers",
    "list_models",
    "model_scores",
    "get_settings",
    "machine",
];

/// Who is asking, and for which workspace.
pub struct Server<'a> {
    store: &'a Store,
    /// The thread the asking agent works in.
    here: Option<i64>,
}

fn arguments<T: DeserializeOwned>(value: Value) -> Result<T> {
    serde_json::from_value(value).map_err(|e| Error::Invalid(format!("Check the arguments: {e}")))
}

impl Store {
    /// Whether agents may see and change this app. On until the person says no.
    /// # Errors
    /// Returns storage errors.
    pub fn agent_control(&self) -> Result<bool> {
        Self::agent_control_in(&self.db()?)
    }

    pub(crate) fn agent_control_in(db: &rusqlite::Connection) -> Result<bool> {
        Ok(db.query_row(
            "SELECT coalesce((SELECT allowed FROM agent_control WHERE id=1),1)",
            [],
            |r| r.get(0),
        )?)
    }

    /// # Errors
    /// Returns storage errors.
    pub fn set_agent_control(&self, allowed: bool) -> Result<()> {
        self.change(
            "INSERT INTO agent_control(id,allowed) VALUES(1,?)
             ON CONFLICT(id) DO UPDATE SET allowed=excluded.allowed",
            [allowed],
        )
        .map(drop)
    }
}

impl<'a> Server<'a> {
    #[must_use]
    pub fn new(store: &'a Store, here: Option<i64>) -> Self {
        Self { store, here }
    }

    fn thread(&self, given: Option<i64>) -> Result<i64> {
        given
            .or(self.here)
            .ok_or_else(|| invalid("Say which thread: this agent does not run in one"))
    }

    /// How far the asking agent may go.
    fn reach(&self) -> Result<crate::Reach> {
        self.here
            .map_or_else(|| self.store.reach(), |id| self.store.thread_reach(id))
    }

    /// Agents kept to their project may look and tidy up. What would let
    /// them run programs or widen their own reach waits for the person.
    fn free(&self) -> Result<()> {
        if self.reach()?.free() {
            return Ok(());
        }
        Err(invalid(
            "Agents are kept to their project here, so they cannot do this. \
             The person can change that in Settings, Agent access.",
        ))
    }

    fn root(&self) -> crate::access::Root<'_> {
        crate::access::Root::new(self.store, self.here)
    }

    /// Every tool this agent has now: the controls unless the person turned
    /// them off, and the root tools where its thread may use them.
    fn tools(&self) -> Vec<Value> {
        let mut all = if self.store.agent_control().unwrap_or(false) {
            catalog::tools().unwrap_or_default()
        } else {
            Vec::new()
        };
        if self.root().offered() {
            all.extend(boocode_sudo::mcp::offered());
        }
        all
    }

    fn about(&self) -> String {
        if self.root().offered() {
            format!("{ABOUT}\n\n{}", boocode_sudo::mcp::instructions())
        } else {
            ABOUT.to_owned()
        }
    }

    fn call(&self, name: &str, args: Value) -> Result<Value> {
        crate::check(self.store.agent_control()?, OFF)?;
        let args = if args.is_null() { json!({}) } else { args };
        let done = self.dispatch(name, args)?;
        if !READS.contains(&name) {
            self.store.touch()?;
        }
        Ok(done)
    }

    fn dispatch(&self, name: &str, args: Value) -> Result<Value> {
        match name {
            "status" => {
                let catalog::Nothing {} = arguments(args)?;
                self.status()
            }
            "list_threads" => self.list_threads(&arguments(args)?),
            "read_thread" => self.read_thread(&arguments(args)?),
            "update_threads" => self.update_threads(arguments(args)?),
            "undo_organizing" => {
                let catalog::Nothing {} = arguments(args)?;
                self.store.organize_undo()?;
                Ok(json!({"undone": true}))
            }
            "delete_thread" => self.delete_thread(&arguments(args)?),
            "start_thread" => self.start_thread(&arguments(args)?),
            "send_message" => self.send_message(&arguments(args)?),
            "goal" => self.goal(&arguments(args)?),
            "list_tasks" => self.list_tasks(&arguments(args)?),
            "add_tasks" => self.add_tasks(&arguments(args)?),
            "update_tasks" => self.update_tasks(&arguments(args)?),
            "stop_thread" => self.stop_thread(&arguments(args)?),
            "update_project" => self.update_project(&arguments(args)?),
            "list_providers" => {
                let catalog::Nothing {} = arguments(args)?;
                self.list_providers()
            }
            "update_provider" => self.update_provider(&arguments(args)?),
            "list_models" => self.list_models(&arguments(args)?),
            "model_scores" => self.model_scores(&arguments(args)?),
            "set_presets" => self.set_presets(&arguments(args)?),
            "set_fallback" => self.set_fallback(arguments(args)?),
            "get_settings" => self.get_settings(&arguments(args)?),
            "change_setting" => self.change_setting(&arguments(args)?),
            "show_in_window" => self.show_in_window(arguments(args)?),
            "machine" => self.machine(&arguments(args)?),
            "around" => {
                let catalog::Nothing {} = arguments(args)?;
                self.around()
            }
            "say" => self.say(&arguments(args)?),
            "read_chat" => self.read_chat(&arguments(args)?),
            "quiet" => self.quiet(&arguments(args)?),
            "leftovers" => {
                let catalog::Nothing {} = arguments(args)?;
                self.leftovers()
            }
            "extensions" => self.extensions(&arguments(args)?),
            "routines" => self.routines(arguments(args)?),
            "marketplace" => self.marketplace(&arguments(args)?),
            "actions" => self.actions(&arguments(args)?),
            _ => Err(Error::Invalid(format!("There is no tool called {name}"))),
        }
    }

    fn result(&self, name: &str, args: Value) -> Value {
        let done = if crate::access::Root::knows(name) {
            match self.root().call(name, &args) {
                Ok(result) => return result,
                Err(error) => Err(error),
            }
        } else {
            self.call(name, args)
        };
        let (mut text, failed) = match done {
            Ok(Value::String(text)) => (text, false),
            Ok(value) => (value.to_string(), false),
            Err(error) => (error.to_string(), true),
        };
        // Agents without hooks hear the others here.
        if let Some(heard) = self.here.and_then(|id| self.store.hear(id).ok().flatten()) {
            text.push_str("\n\n");
            text.push_str(&heard);
        }
        json!({"content": [{"type": "text", "text": text}], "isError": failed})
    }

    /// Answers one message. Notifications have no answer.
    #[must_use]
    pub fn answer(&self, message: &Value) -> Option<Value> {
        let id = message.get("id").filter(|id| !id.is_null())?;
        let params = message.get("params");
        let given = |key: &str| params.and_then(|p| p.get(key));
        let result = match message.get("method").and_then(Value::as_str) {
            Some("initialize") => json!({
                "protocolVersion": given("protocolVersion").cloned().unwrap_or(json!(PROTOCOL)),
                "capabilities": {"tools": {}},
                "serverInfo": {"name": NAME, "title": "BooCode", "version": env!("CARGO_PKG_VERSION")},
                "instructions": self.about(),
            }),
            Some("ping") => json!({}),
            Some("tools/list") => json!({"tools": self.tools()}),
            Some("tools/call") => {
                let name = given("name").and_then(Value::as_str).unwrap_or_default();
                self.result(name, given("arguments").cloned().unwrap_or_default())
            }
            _ => {
                let error = json!({"code": -32601, "message": "Method not found"});
                return Some(json!({"jsonrpc": "2.0", "id": id, "error": error}));
            }
        };
        Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
    }

    /// Answers every line of `input` until it closes.
    /// # Errors
    /// Reports a closed pipe and a message that is too long.
    pub fn serve(&self, mut input: impl BufRead, mut output: impl Write) -> Result<()> {
        let mut line = String::new();
        while input.by_ref().take(MAX_LINE).read_line(&mut line)? > 0 {
            crate::check(line.ends_with('\n') || line.len() < 4_194_304, "Too long")?;
            let answer = match serde_json::from_str::<Value>(&line) {
                Ok(message) => self.answer(&message),
                Err(_) => Some(json!({"jsonrpc": "2.0", "id": null,
                    "error": {"code": -32700, "message": "This is not JSON"}})),
            };
            if let Some(answer) = answer {
                writeln!(output, "{answer}")?;
                output.flush()?;
            }
            line.clear();
        }
        Ok(())
    }
}
