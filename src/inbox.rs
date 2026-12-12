use super::{Store, open, sibling, tools};
use anyhow::{Context, Result, bail};
use std::{
    io::{self, Write},
    os::unix::process::CommandExt,
    process::Command,
};

pub fn run(args: &[String]) -> Result<()> {
    let store = Store::open()?;
    let out = match args {
        [op, source, component] if op == "suggest" => {
            use omarchycode::incidents::Destination;
            let target = match source.as_str() {
                "omarchy" => Destination::Omarchy,
                "pbraincode" => Destination::Code,
                _ => bail!("Choose omarchy or pbraincode"),
            };
            store.suggest(target, component)?.to_string()
        }
        [op, pid, exe, signal] if op == "capture" => {
            let id = store.capture_crash(pid.parse()?, exe, signal)?;
            id.to_string()
        }
        [op] if op == "list" => serde_json::to_string_pretty(&store.incidents(false)?)?,
        [op, mode] if op == "list" && mode == "--all" => {
            serde_json::to_string_pretty(&store.incidents(true)?)?
        }
        [op, id] if op == "show" => serde_json::to_string_pretty(&store.incident(id.parse()?)?)?,
        [op, id] if op == "draft" => store.incident(id.parse()?)?.draft(),
        [op, id, count] if op == "dismiss" => {
            store.dismiss_incident(id.parse()?, count.parse()?)?;
            "Closed locally".into()
        }
        [op] if op == "open" => return show(0),
        [op, id] if op == "open" => return show(store.incident(id.parse()?)?.id),
        _ => bail!(
            "Use inbox list [--all], suggest omarchy|pbraincode COMPONENT, capture PID EXE SIGNAL, show ID, draft ID, open [ID] or dismiss ID COUNT"
        ),
    };
    writeln!(io::stdout(), "{out}")?;
    Ok(())
}

pub fn diagnose(pid: u32) -> Result<()> {
    if let Some(item) = Store::open()?
        .incidents(false)?
        .iter()
        .find(|i| i.pid == Some(pid))
    {
        return show(item.id);
    }
    open(format!(
        "Use the omarchy-diagnose-crash skill to diagnose PID {pid} on this machine. Report evidence and suggested fixes before changing anything."
    ))
}

fn show(id: i64) -> Result<()> {
    let error = Command::new(sibling("omarchycode-desktop")?)
        .env("PBRAINCODE_INBOX", id.to_string())
        .exec();
    Err(error).context("Could not open the local reports inbox")
}

pub fn integration(args: &[String]) -> Result<()> {
    let command = args.first().map_or("list", String::as_str);
    let name = match command {
        "sync" | "lazy" | "browser" | "workspace" | "shared" | "chat" | "elevate" | "openair"
        | "brainshell" => command,
        _ => "Integration",
    };
    let result = tools().and_then(|path| {
        let mut child = Command::new(path);
        child.args(args);
        if args.iter().any(|a| a == "mcp")
            || (name == "elevate" && args.len() == 1)
            || matches!(name, "lazy" | "brainshell" | "workspace" | "chat")
        {
            return Err(child.exec().into());
        }
        Ok(child.status()?)
    });
    if !result.as_ref().is_ok_and(std::process::ExitStatus::success)
        && let Ok(store) = Store::open()
    {
        let _reported = store.capture_fault(name, "Integration failed", None);
    }
    let status = result?;
    if !status.success() {
        std::process::exit(status.code().unwrap_or(1));
    }
    Ok(())
}
