//! Giving work to other threads.
use super::Server;
use crate::{Delegation, Result, Store, Target, check, rpc::invalid};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    io::Write,
    os::unix::process::CommandExt,
    process::{Command, Stdio},
    time::Duration,
};

/// More than this at once is a runaway, not a plan.
const MAX_RUNNING: usize = 24;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Start {
    prompt: String,
    project: Option<i64>,
    provider: Option<String>,
    model: Option<String>,
    effort: Option<String>,
    title: Option<String>,
    /// Work beside this thread and share its conversation.
    #[serde(default)]
    side_thread: bool,
    /// A new branch to work on in a checkout of its own.
    branch: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Message {
    thread: i64,
    text: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Stop {
    thread: i64,
}

impl Store {
    /// Sends a message from a process of its own and returns once the turn
    /// has started. It keeps going when the asking agent ends.
    /// # Errors
    /// Reports a message that was not accepted.
    pub fn send_apart(&self, thread: i64, text: &str) -> Result<crate::Turn> {
        crate::validate_body(text)?;
        let program = std::env::current_exe()?.with_file_name("omarchycode");
        let mut runner = Command::new(program)
            .args(["send", &thread.to_string(), "-"])
            .env("TASTO_HOME", self.directory())
            .env("PBRAINCODE_HOME", self.directory())
            .env_remove("OMARCHYCODE_THREAD")
            .process_group(0)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        runner
            .stdin
            .take()
            .ok_or_else(|| invalid("Missing task input"))?
            .write_all(text.as_bytes())?;
        for _ in 0..500 {
            let exited = runner.try_wait()?.is_some();
            let turn = self.inspect(thread)?;
            if turn.turn.is_some() || exited {
                let kept = !exited || !self.messages(thread)?.is_empty();
                check(kept, "The message was not accepted. Nothing was sent.")?;
                return Ok(turn);
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        Err(invalid(
            "The thread has not confirmed that it started. Look at it before you try again.",
        ))
    }
}

impl Server<'_> {
    fn room(&self) -> Result<()> {
        let threads = self.store.snapshot()?.threads;
        let running = threads.iter().filter(|t| t.status == "running").count();
        check(
            running < MAX_RUNNING,
            "24 threads are running already. Wait for some of them to finish.",
        )
    }

    /// The account a new thread runs on: the one named, this thread's own or
    /// the person's default.
    fn account(&self, named: Option<&str>) -> Result<String> {
        if let Some(name) = named {
            return Ok(name.to_owned());
        }
        if let Some(id) = self.here {
            return Ok(self.store.thread_by_id(id)?.provider);
        }
        let first = || -> Result<Option<String>> {
            Ok(self.store.profiles()?.into_iter().next().map(|p| p.name))
        };
        self.store
            .settings()?
            .provider
            .map_or_else(first, |name| Ok(Some(name)))?
            .ok_or_else(|| invalid("Add a provider first"))
    }

    pub(super) fn start_thread(&self, args: &Start) -> Result<Value> {
        crate::validate_body(&args.prompt)?;
        self.room()?;
        let provider = self.account(args.provider.as_deref())?;
        let thread = if args.side_thread {
            let options = Delegation {
                task_only: false,
                worktree: args.branch.clone(),
            };
            check(
                args.project.is_none(),
                "A side thread stays in this project",
            )?;
            self.store
                .delegate(self.thread(None)?, &provider, &options)?
        } else {
            let project = match (args.project, self.here) {
                (Some(project), _) => project,
                (None, Some(here)) => self.store.thread_by_id(here)?.project,
                (None, None) => return Err(invalid("Say which project")),
            };
            let project = args
                .branch
                .as_deref()
                .map_or(Ok(project), |b| self.store.worktree(project, b))?;
            self.store.thread(project, &provider, None)?
        };
        if args.model.is_some() {
            let target = Target {
                project: self.store.thread_by_id(thread)?.project,
                thread: Some(thread),
                parent: None,
            };
            let (model, effort) = (args.model.as_deref(), args.effort.as_deref());
            if let Err(error) = self.store.configure_model(target, &provider, model, effort) {
                self.store.delete_thread(thread)?;
                return Err(error);
            }
        }
        self.store.send_apart(thread, &args.prompt)?;
        if let Some(title) = &args.title {
            self.store.rename_thread(thread, title)?;
        }
        Ok(
            json!({"thread": thread, "provider": provider, "status": "running",
            "next": "It works on its own. read_thread shows its answer when it is done."}),
        )
    }

    pub(super) fn send_message(&self, args: &Message) -> Result<Value> {
        check(
            self.here != Some(args.thread),
            "This is your own thread. Just answer.",
        )?;
        check(
            !self.store.inspect(args.thread)?.running(),
            "That thread is still working. Wait for it, or stop it first.",
        )?;
        self.room()?;
        self.store.send_apart(args.thread, &args.text)?;
        Ok(json!({"thread": args.thread, "status": "running"}))
    }

    pub(super) fn stop_thread(&self, args: &Stop) -> Result<Value> {
        self.store.stop_thread(args.thread)?;
        Ok(json!({"thread": args.thread, "stopping": true}))
    }
}
