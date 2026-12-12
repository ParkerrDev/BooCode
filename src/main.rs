mod children;
mod inbox;
mod knowledge;
mod openair;
mod ports;
mod tui;
use anyhow::{Context, Result, bail, ensure};
use omarchycode::{Profile, Settings, Store};
use serde_json::{Value, json};
use std::{
    env,
    io::{self, Read, Write},
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::AtomicBool,
};

const HELP: &str = "pBrainCode
  open [DRAFT]                  Desktop
  tui [THREAD...]               Terminal panes
  project NAME FOLDER...        Create a project
  root PROJECT FOLDER           Attach another folder
  reconnect PROJECT FOLDER      Accept a verified replacement at the same path
  folder THREAD [PATH|--all]    Show or change the working folders
  changes PROJECT [PATH]        Review changes in one or all folders
  worktree PROJECT BRANCH [PATH] Check out HEAD in a new project
  t3 [ARGS...]                  Use the installed T3 CLI
  new PROJECT PROVIDER          Start a thread
  send THREAD TEXT              Send a turn (use - for stdin)
  delegate PARENT PROVIDER [--task-only] [--worktree BRANCH] [--background] [--] TEXT
  children PARENT [BEFORE]      Check child turns and pending approvals
  collect PARENT CHILD          Read the latest successful child reply
                               PARENT can be here inside a running agent
  messages THREAD [BEFORE]      Read a transcript page
  edit MESSAGE TEXT             Revise a message (use - for stdin)
  revisions MESSAGE             Read the latest 100 prior versions
  undo MESSAGE                  Restore its previous version
  redo MESSAGE                  Reapply an undone edit
  branch MESSAGE [TEXT]         Fork through a message, optionally revised
  resend MESSAGE [TEXT]         Retry on a branch, optionally replacing a user prompt
  branches THREAD [AFTER]       List the conversation tree
  find QUERY                    Search titles and transcripts
  prompts [QUERY]               Search saved prompts
  status                        Projects, threads and recent prompts
  inspect THREAD                Show status and current turn ID
  stop THREAD TURN              Cancel this turn
  openair-stop THREAD TURN allow|deny
                                Change OpenAir permission for this turn
  enable NAME | disable NAME    Change provider availability
  usage                         Enabled providers and reported limits
  github links THREAD
  github link|unlink|linked THREAD URL
  github PROJECT publish OWNER/REPO --confirm [--thread ID] [--folder PATH]   Read action JSON from stdin
  github PROJECT worktree OWNER/REPO NUMBER HEAD_SHA [--folder PATH]
  github PROJECT pulls|issues [STATE] [PAGE] [--folder PATH]
  github PROJECT pr|issue|files|reviews|inline|commits|comments|checks NUMBER [PAGE] [--folder PATH]
  upstream check | list [BEFORE] | watch | open   Review T3 Code and Herdr commits
  alerts enable|disable PROJECT OWNER/REPO
  alerts link THREAD OWNER/REPO SHA|pr:NUMBER
  alerts list PROJECT           Project inbox and polling status
  alerts check | alerts watch   Poll once or keep watching
  model THREAD [ID|-]           Read, select or clear a model override
  permission THREAD             Review a pending tool request
  approve|deny THREAD TICKET    Reply to the exact request
  shell-usage THREAD            Last measured shell token counts
  brain observe THREAD KIND FILE --consent  Share a verified count
  brain run|explain THREAD TEXT --consent   Use or explain a shared action
  brain actions|history|stats THREAD --consent  Review shared records
  brain undo THREAD REVISION --consent      Revert a learned record
  brain memory|skills THREAD [QUERY] --consent
  brain learn THREAD KIND NAME CONTENT [REVISION] --consent
  brain inspect|verify|optimize|correct|forget THREAD REVISION --consent
  brain feedback THREAD cancelled|failure|unknown --consent
  brain export THREAD NAME REVISION CHANNEL --consent
  brain share THREAD NAME REVISION CHANNEL DEVICE --consent
  brain import THREAD CHANNEL --consent     Read one bundle from stdin
  models [QUERY]                Artificial Analysis comparison
  provider NAME PROGRAM [ARG...] Add a stdin provider
  account NAME BASE DIRECTORY [ID]   Separate provider configuration
  usage-accounts NAME           List local usage account IDs
  settings [THEME [PROVIDER]]   system, black, dark or light
  import-t3 DATABASE [--archive] Copy history, optionally files and activity
  activity THREAD [BEFORE]      Page through historical events
  attachments MESSAGE           List files on a message
  export-file ID NEW_PATH       Save one archived file
  tool list                     List integrations
  remote KEY_FILE [OPTIONS]     Start the paired client gateway
  inbox suggest omarchy|pbraincode COMPONENT   Queue a suspected bug locally
  inbox list [--all] | show ID | draft ID | open [ID] | dismiss ID COUNT
  inbox capture PID EXE SIGNAL   Record a crash locally
  diagnose PID                  Open a crash report for review";

fn main() -> Result<()> {
    omarchycode::incidents::watch_panics("cli");
    let args = env::args().skip(1).collect::<Vec<_>>();
    let (cmd, rest) = args
        .split_first()
        .map_or(("open", &[][..]), |(a, b)| (a.as_str(), b));
    match cmd {
        "--help" | "-h" | "help" => writeln!(io::stdout(), "{HELP}")?,
        "--version" => writeln!(io::stdout(), "{}", env!("CARGO_PKG_VERSION"))?,
        "open" => return open(rest.join(" ")),
        "remote" => return launch(&sibling("omarchycode-remote")?, rest),
        "t3" => return launch(Path::new("t3"), rest),
        "tool" => return inbox::integration(rest),
        "inbox" => return inbox::run(rest),
        "diagnose" => return inbox::diagnose(arg(rest, 0)?.parse()?),
        "models" => writeln!(
            io::stdout(),
            "{}",
            Store::open()?.compare_models(&rest.join(" "))?.report()
        )?,
        "icon" => {
            let accent = format!("#{:06x}", omarchycode::palette("system").accent);
            let svg = include_str!("../assets/icon.svg").replacen("#9ece6a", &accent, 1);
            write!(io::stdout(), "{svg}")?;
        }
        "openair-plugin" => openair::adapter()?,
        "delegate" | "children" | "collect" => children::run(&Store::open()?, cmd, rest)?,
        "github" => github(&Store::open()?, rest)?,
        "upstream" => ports::run(&Store::open()?, rest)?,
        "alerts" => alerts(&Store::open()?, rest)?,
        _ => dispatch(&Store::open()?, cmd, rest)?,
    }
    Ok(())
}
fn github(store: &Store, args: &[String]) -> Result<()> {
    if let [op, thread, tail @ ..] = args
        && matches!(op.as_str(), "link" | "unlink" | "links" | "linked")
    {
        let id = thread.parse()?;
        let result = match (op.as_str(), tail) {
            ("link" | "unlink", [url]) => {
                store.github_link(id, url, op == "link")?;
                json!(store.github_links(id)?)
            }
            ("linked", [url]) => json!(store.github_linked(id, url, None)?),
            ("links", []) => json!(store.github_links(id)?),
            _ => bail!("Use github links THREAD or github link|unlink|linked THREAD URL"),
        };
        writeln!(io::stdout(), "{}", serde_json::to_string_pretty(&result)?)?;
        return Ok(());
    }
    let (project, args) = args.split_first().context("Select a project")?;
    let (tail, folder) = match args {
        [queries @ .., flag, root] if flag == "--folder" => (queries, Some(root.as_str())),
        _ => (args, None),
    };
    if let [op, repo, confirm, options @ ..] = tail
        && op == "publish"
    {
        ensure!(
            confirm == "--confirm",
            "Review the action and pass --confirm"
        );
        let input = tail_input(omarchycode::MAX_PROMPT_BYTES)?;
        let action = serde_json::from_str(&input)?;
        let mut target = omarchycode::Target::blank(project.parse()?);
        match options {
            [] => (),
            [flag, id] if flag == "--thread" => target.thread = Some(id.parse()?),
            _ => bail!("Use --thread ID before --folder PATH"),
        }
        let result = store.github_publish_for(target, folder, repo, &action)?;
        writeln!(io::stdout(), "{result}")?;
        return Ok(());
    }
    if let [op, repo, number, head] = tail
        && op == "worktree"
    {
        let pull = omarchycode::github::Pull {
            repo: repo.to_ascii_lowercase(),
            number: number.parse()?,
            head: head.clone(),
        };
        let id = store.github_worktree(project.parse()?, folder, &pull)?;
        writeln!(io::stdout(), "{id}")?;
        return Ok(());
    }
    let q =
        omarchycode::github::Query::parse(&tail.iter().map(String::as_str).collect::<Vec<_>>())?;
    let page = store.github(project.parse()?, folder, q, None)?;
    writeln!(io::stdout(), "{}", serde_json::to_string_pretty(&page)?)?;
    Ok(())
}

fn alerts(store: &Store, args: &[String]) -> Result<()> {
    let result = match args {
        [op, p, repo] if matches!(op.as_str(), "enable" | "disable") => {
            store.alerts_enable(p.parse()?, repo, op == "enable")?;
            store.alerts(p.parse()?)?
        }
        [op, t, repo, target] if op == "link" => {
            store.link_alert(t.parse()?, repo, target)?;
            json!({"linked":true})
        }
        [op, p] if op == "list" => store.alerts(p.parse()?)?,
        [op] if op == "check" => json!({"new":store.poll_actions(true)?}),
        [op] if op == "watch" => {
            for _ in 0..u32::MAX {
                match store.poll_actions(false) {
                    Err(err) => writeln!(io::stderr(), "{err}")?,
                    Ok(count) if count > 0 => {
                        writeln!(io::stdout(), "{count} new GitHub Actions failures")?;
                    }
                    Ok(_) => (),
                }
                std::thread::sleep(std::time::Duration::from_secs(10));
            }
            return Ok(());
        }
        _ => bail!("Run pbraincode help for alerts commands"),
    };
    writeln!(io::stdout(), "{}", serde_json::to_string_pretty(&result)?)?;
    Ok(())
}
fn arg(args: &[String], index: usize) -> Result<&str> {
    args.get(index)
        .map(String::as_str)
        .context("Missing argument. Run pbraincode help")
}
fn tail(args: &[String], start: usize, limit: usize) -> Result<String> {
    let text = args.get(start..).context("Missing text")?.join(" ");
    if text != "-" {
        return Ok(text);
    }
    tail_input(limit)
}
fn tail_input(limit: usize) -> Result<String> {
    let mut body = String::new();
    io::stdin()
        .take(u64::try_from(limit.saturating_add(1))?)
        .read_to_string(&mut body)?;
    ensure!(body.len() <= limit, "Input too long");
    Ok(body)
}
fn dispatch(store: &Store, cmd: &str, args: &[String]) -> Result<()> {
    let first = || arg(args, 0);
    let id = || Ok::<i64, anyhow::Error>(first()?.parse()?);
    let result = match cmd {
        "tui" => return tui::run(store, args),
        "inspect" | "stop" | "openair-stop" => openair::control(store, cmd, args)?,
        "permission" | "shell-usage" | "approve" | "deny" => shell_control(store, cmd, args)?,
        "brain" => knowledge::execute(store, args)?,
        "status" => json!(store.snapshot()?),
        "model" => model(store, id()?, args)?,
        "usage" => json!(store.providers()?),
        "usage-accounts" => usage_accounts(store, first()?)?,
        "panel" => json!({"profiles":store.providers()?,"files":store.watched_files()?}),
        "enable" | "disable" => {
            store.set_enabled(first()?, cmd == "enable")?;
            json!(store.providers()?)
        }
        "project" => json!(store.project(first()?, args.get(1..).context("Choose a folder")?)?),
        "root" => {
            store.add_root(id()?, arg(args, 1)?)?;
            Value::Null
        }
        "worktree" | "changes" | "folder" | "reconnect" => return folders(store, cmd, id()?, args),
        "new" => json!(store.thread(id()?, arg(args, 1)?, None)?),
        "send" => return send(store, id()?, &tail(args, 1, omarchycode::MAX_PROMPT_BYTES)?),

        "branch" | "branches" | "resend" | "redo" => return branch(store, cmd, id()?, args),
        "edit" => {
            store.edit(id()?, &tail(args, 1, omarchycode::MAX_REPLY_BYTES)?)?;
            Value::Null
        }
        "undo" => {
            store.undo(id()?)?;
            Value::Null
        }
        "revisions" => json!(store.revisions(id()?)?),
        "messages" => {
            json!(store.messages_before(id()?, args.get(1).map(|v| v.parse()).transpose()?)?)
        }
        "find" => json!(store.find_threads(&args.join(" "))?),
        "prompts" => json!(store.prompts(&args.join(" "))?),
        "import-t3" | "activity" | "attachments" | "export-file" => archive(store, cmd, args)?,
        "settings" => {
            if let Some(theme) = args.first() {
                store.save_settings(&Settings {
                    theme: theme.clone(),
                    provider: args.get(1).cloned(),
                })?;
            }
            json!(store.settings()?)
        }
        "provider" | "account" => {
            add(store, cmd, args)?;
            json!(store.providers()?)
        }
        _ => bail!("Unknown command. Run pbraincode help"),
    };
    writeln!(io::stdout(), "{}", serde_json::to_string_pretty(&result)?)?;
    Ok(())
}
fn branch(store: &Store, cmd: &str, id: i64, args: &[String]) -> Result<()> {
    let result = match cmd {
        "branches" if args.len() <= 2 => json!(
            store.branches(
                id,
                args.get(1)
                    .map(|s| s.parse())
                    .transpose()?
                    .unwrap_or_default()
            )?
        ),
        "redo" if args.len() == 1 => {
            store.redo(id, None)?;
            Value::Null
        }
        "resend" | "branch" => {
            let text = (args.len() > 1)
                .then(|| tail(args, 1, omarchycode::MAX_REPLY_BYTES))
                .transpose()?;
            let start = store.branch(id, None, text.as_deref(), cmd == "resend")?;
            if let Some(prompt) = start.prompt {
                writeln!(io::stderr(), "Conversation branch {}", start.thread)?;
                return send(store, start.thread, &prompt);
            }
            json!(start.thread)
        }
        _ => bail!("Run pbraincode help for branch commands"),
    };
    writeln!(io::stdout(), "{}", serde_json::to_string_pretty(&result)?)?;
    Ok(())
}

fn usage_accounts(store: &Store, name: &str) -> Result<Value> {
    let profile = store
        .configured()?
        .into_iter()
        .find(|p| p.name == name)
        .context("Unknown provider")?;
    Ok(json!(profile.usage_accounts()?))
}

fn add(store: &Store, cmd: &str, args: &[String]) -> Result<()> {
    let name = arg(args, 0)?.to_owned();
    let program = arg(args, 1)?;
    let profile = if cmd == "account" {
        ensure!(
            args.len() <= 4,
            "Expected account name, provider, directory and optional usage ID"
        );
        let p = store
            .profiles()?
            .into_iter()
            .find(|v| v.name == program)
            .context("Choose a configured provider")?;
        let home = PathBuf::from(arg(args, 2)?).canonicalize()?;
        ensure!(home.is_dir(), "Choose an existing account directory");
        Profile {
            name,
            home: Some(home),
            usage_file: None,
            usage_account: args.get(3).cloned(),
            ..p
        }
    } else {
        Profile {
            name,
            command: program.into(),
            args: args.get(2..).unwrap_or_default().to_vec(),
            home: None,
            usage_file: None,
            usage_account: None,
        }
    };
    store.add_profile(profile)?;
    Ok(())
}
fn send(store: &Store, thread: i64, text: &str) -> Result<()> {
    store.monitor_actions();
    let mut out = io::stdout().lock();
    let mut wrote = Ok(());
    store.run_notified(
        thread,
        text,
        &AtomicBool::new(false),
        (
            |_| {},
            |event| {
                if wrote.is_ok() {
                    wrote = match event {
                        omarchycode::Output::Preview(_) | omarchycode::Output::Permission(_) => {
                            Ok(())
                        }
                        omarchycode::Output::Text(s) | omarchycode::Output::Confirmed(s) => {
                            out.write_all(s.as_bytes()).and_then(|()| out.flush())
                        }
                        omarchycode::Output::Tool { .. } | omarchycode::Output::Progress(_) => {
                            io::stderr().write_all(event.display().as_bytes())
                        }
                    };
                }
            },
        ),
    )?;
    wrote?;
    writeln!(out)?;
    Ok(())
}
fn open(draft: String) -> Result<()> {
    let mut cmd = Command::new(sibling("omarchycode-desktop")?);
    if !draft.is_empty() {
        cmd.env("OMARCHYCODE_DRAFT", draft);
    }
    Err(cmd.exec()).context("Could not launch desktop")
}
fn sibling(name: &str) -> Result<PathBuf> {
    Ok(env::current_exe()?.canonicalize()?.with_file_name(name))
}
fn launch(path: &Path, args: &[String]) -> Result<()> {
    Err(Command::new(path).args(args).exec())
        .with_context(|| format!("Cannot start {}", path.display()))
}
fn tools() -> Result<PathBuf> {
    let bin = env::current_exe()?.canonicalize()?;
    let local = bin
        .parent()
        .context("No install directory")?
        .join("../share/omarchycode/integrations/run");
    if local.is_file() {
        return Ok(local);
    }
    let source = bin
        .parent()
        .context("No executable directory")?
        .join("../../integrations/run");
    if source.is_file() {
        return Ok(source);
    }
    bail!("Install the integrations bundle with bin/install")
}
fn model(store: &Store, thread: i64, args: &[String]) -> Result<Value> {
    ensure!(args.len() <= 2, "Use model THREAD [ID|-]");
    if let Some(value) = args.get(1) {
        store.set_model(thread, (value != "-").then_some(value.as_str()))?;
    }
    Ok(json!(store.thread_by_id(thread)?.model))
}

fn archive(store: &Store, cmd: &str, args: &[String]) -> Result<Value> {
    let first = || arg(args, 0);
    let id = || Ok::<i64, anyhow::Error>(first()?.parse()?);
    Ok(match cmd {
        "import-t3" => {
            ensure!(
                args.len() == 1 || (args.len() == 2 && arg(args, 1)? == "--archive"),
                "Use import-t3 DATABASE [--archive]"
            );
            json!(store.migrate_t3(Path::new(first()?), args.len() == 2)?)
        }
        "activity" => json!(store.activity(id()?, args.get(1).map(|v| v.parse()).transpose()?)?),
        "attachments" => json!(store.attachments(id()?)?),
        "export-file" => {
            store.export_attachment(id()?, Path::new(arg(args, 1)?))?;
            Value::Null
        }
        _ => bail!("Unknown archive command"),
    })
}

fn folders(store: &Store, cmd: &str, id: i64, args: &[String]) -> Result<()> {
    let position: usize = if cmd == "worktree" { 2 } else { 1 };
    ensure!(
        args.len() <= position.saturating_add(1),
        "Unexpected extra folder argument"
    );
    let path = args.get(position).map(String::as_str);
    match cmd {
        "reconnect" => store.reconnect(id, arg(args, 1)?)?,
        "changes" => writeln!(io::stdout(), "{}", store.review_folder(id, path)?)?,
        "worktree" => writeln!(
            io::stdout(),
            "{}",
            store.worktree_in(id, arg(args, 1)?, path)?
        )?,
        _ => {
            if let Some(value) = path {
                store.set_folder(id, (value != "--all").then_some(value))?;
            }
            writeln!(io::stdout(), "{}", json!(store.thread_by_id(id)?.folder))?;
        }
    }
    Ok(())
}

fn shell_control(store: &Store, cmd: &str, args: &[String]) -> Result<Value> {
    let id = arg(args, 0)?.parse()?;
    match (cmd, args.len()) {
        ("permission", 1) => Ok(json!(store.permission(id)?)),
        ("shell-usage", 1) => Ok(json!(store.shell_usage(id)?)),
        ("approve" | "deny", 2) => {
            store.decide(id, arg(args, 1)?, cmd == "approve")?;
            Ok(Value::Null)
        }
        _ => bail!("Check pbraincode help"),
    }
}
