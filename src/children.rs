use super::{arg, send, tail};
use anyhow::{Context, Result, ensure};
use omarchycode::{Delegation, Store};
use std::{
    env,
    io::{self, Write},
    os::unix::process::CommandExt,
    process::{Command, Stdio},
    time::Duration,
};

fn parent(raw: &str) -> Result<i64> {
    if raw == "here" {
        Ok(env::var("OMARCHYCODE_THREAD")
            .context("Use a thread number outside a running agent")?
            .parse()?)
    } else {
        Ok(raw.parse()?)
    }
}

pub fn run(store: &Store, command: &str, args: &[String]) -> Result<()> {
    let id = parent(arg(args, 0)?)?;
    let value = match command {
        "delegate" => {
            return launch(
                store,
                id,
                arg(args, 1)?,
                args.get(2..).context("Missing prompt")?,
            );
        }
        "children" if args.len() <= 2 => serde_json::to_string_pretty(
            &store.children(id, args.get(1).map(|s| s.parse()).transpose()?)?,
        )?,
        "collect" if args.len() == 2 => {
            serde_json::to_string_pretty(&store.collect_child(id, arg(args, 1)?.parse()?, None)?)?
        }
        _ => anyhow::bail!("Use children PARENT [BEFORE] or collect PARENT CHILD"),
    };
    writeln!(io::stdout(), "{value}")?;
    Ok(())
}

fn launch(store: &Store, parent: i64, provider: &str, mut args: &[String]) -> Result<()> {
    let mut options = Delegation::default();
    let mut detached = false;
    for _ in 0..=3 {
        match args {
            [flag, rest @ ..] if flag == "--task-only" && !options.task_only => {
                options.task_only = true;
                args = rest;
            }
            [flag, name, rest @ ..] if flag == "--worktree" && options.worktree.is_none() => {
                options.worktree = Some(name.clone());
                args = rest;
            }
            [flag, rest @ ..] if flag == "--background" && !detached => {
                detached = true;
                args = rest;
            }
            [flag, rest @ ..] if flag == "--" => {
                args = rest;
                break;
            }
            [flag, ..] if flag.starts_with("--") => {
                anyhow::bail!("Check delegation options. Use -- before literal prompt text.")
            }
            _ => break,
        }
    }
    let prompt = tail(args, 0, omarchycode::MAX_PROMPT_BYTES)?;
    omarchycode::validate_body(&prompt)?;
    let child = store.delegate(parent, provider, &options)?;
    if detached {
        return background(store, child, &prompt);
    }
    writeln!(io::stderr(), "Thread {child}")?;
    send(store, child, &prompt, &[])
}

fn background(store: &Store, child: i64, prompt: &str) -> Result<()> {
    let mut runner = Command::new(env::current_exe()?)
        .arg("send")
        .arg(child.to_string())
        .arg("-")
        .env("TASTO_HOME", store.directory())
        .env("PBRAINCODE_HOME", store.directory())
        .process_group(0)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    runner
        .stdin
        .take()
        .context("Missing task input")?
        .write_all(prompt.as_bytes())?;
    for _ in 0..250 {
        let exited = runner.try_wait()?.is_some();
        let turn = store.inspect(child)?;
        if turn.turn.is_some() || exited {
            ensure!(
                !exited || !store.messages(child)?.is_empty(),
                "Child {child} exited before saving the prompt"
            );
            writeln!(io::stdout(), "{}", serde_json::to_string(&turn)?)?;
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    anyhow::bail!("Child {child} has not confirmed startup yet. Inspect it before retrying.")
}
