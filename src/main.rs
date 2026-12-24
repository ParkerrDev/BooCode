mod children;
mod experiment_cli;
mod goal_cli;
mod inbox;
mod knowledge;
mod openair;
mod ports;
mod setup_cli;
mod sudo_cli;
mod workspace_cli;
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

const HELP: &str = "BooCode
Usage: boocode [COMMAND]

  open [DRAFT|LINK]             Desktop, or the thread a p3code://thread link names
  tui [THREAD|LINK...]          The same threads in a terminal, up to four beside each other
                                --page usage|changes [THREAD] opens on that page
  experiments [list|run [1..3]|replay ID|hermes|license]
  experiments apply ID DIGEST --approve
  experiments undo VERSION --approve
  setup [--move]                Bring over your threads and accounts from T3 Code
                                --move empties T3 Code afterwards. Settings and projects stay
  reset --yes                   Back to a first start. The old setup is kept in backups
  restore [DATE]                Bring back the setup from before a reset, or an older one
  project NAME FOLDER...        Create a project
  root PROJECT FOLDER           Attach another folder
  reconnect PROJECT FOLDER      Accept a verified replacement at the same path
  folder THREAD [PATH|--all]    Show or change the working folders
  changes PROJECT [PATH]        Review changes in one or all folders
  worktree PROJECT BRANCH [PATH] Check out HEAD in a new project
  t3 [ARGS...]                  Use the installed T3 CLI
  sync [now|status]             The same skills, MCP servers and rules for every agent and computer
  sync lazy on|off              Start MCP servers when they are used, or with every agent
  mcp                           BooCode's controls as an MCP server on stdin and stdout.
                                Its own agents have it. Others: claude mcp add boocode -- boocode mcp
  new PROJECT PROVIDER          Start a thread
  send-file THREAD FILE TEXT    Attach a saved copy to a turn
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
  recovery enable|disable PROJECT  Record local file changes during future turns
  recovery list THREAD [BEFORE]    List file changes for this conversation
  recovery show FILE_ID            Inspect both saved versions and current state
  recovery undo|redo FILE_ID       Restore one unchanged file to the selected version
  recovery clear PROJECT --confirm Remove saved file history for this project
  find QUERY                    Search titles and transcripts
  prompts [QUERY]               Search saved prompts
  status                        Projects, threads and recent prompts
  inspect THREAD                Show status and current turn ID
  stop THREAD TURN              Cancel this turn
  openair-ready THREAD [SECONDS]  Allow one OpenAir launch of the prompt on stdin
  openair-stop THREAD TURN allow|deny
                                Change OpenAir permission for this turn
  enable NAME | disable NAME    Change provider availability
  usage                         Enabled providers and reported limits
  harness [NAME default|lean]   Run codex or claude as installed or with BooCode's lean launch
  harness access [full|project|sudo]
                                What new threads start with: full access asks before each root
                                command, sudo access does not, project keeps to its files
  sudo setup|status|audit|doctor|policy|revoke|help
                                The password agents run root commands with. They never see it
  reset-credit NAME [--confirm REVIEW]   Review or redeem a Codex reset credit
  agents [NAME]                 Open provider settings or a fresh draft
  github links THREAD
  github link|unlink|linked|watch|unwatch THREAD URL
  github updates THREAD
  github check-watches
  github PROJECT publish OWNER/REPO --confirm [--thread ID] [--folder PATH]   Read action JSON from stdin
  github PROJECT worktree OWNER/REPO NUMBER HEAD_SHA [--folder PATH]
  github PROJECT pulls|issues [STATE] [PAGE] [--sort ORDER] [--search TEXT] [--folder PATH]
  github PROJECT views | view ID [PAGE] | save NAME LIST | update ID REV NAME LIST | remove ID REV
  github PROJECT pr|issue|files|reviews|inline|commits|comments|checks NUMBER [PAGE] [--folder PATH]
  upstream check | list [BEFORE] | watch | include REPO SHA   Maintenance: review T3 Code and Herdr commits
  upstream approve|decline ID SHA   Maintenance: decide on one review
  alerts enable|disable PROJECT OWNER/REPO
  alerts link THREAD OWNER/REPO SHA|pr:NUMBER
  alerts list PROJECT           Project inbox and polling status
  alerts check | alerts watch   Poll once or keep watching
  model THREAD [ID [EFFORT]|-]  Read, select or clear a model override
  goal THREAD [WORDS...]       Read a goal, or work toward one until it is reached
  goal THREAD pause|resume|end
  goal THREAD allow|forbid pausing|giving-up
  permission THREAD             Review a pending tool request
  approve|deny THREAD TICKET    Reply to the exact request
  shell-usage THREAD            Last measured shell token counts
  brain observe THREAD KIND FILE [and FILE | containing WORD] --consent
  brain teach THREAD status|once MESSAGE|until-ready MESSAGE|stop --consent
  brain menu THREAD FILE [and FILE | containing WORD] --consent
  brain suggest THREAD REQUEST --consent     Preview a local match without reading the file
  brain consult THREAD REQUEST --consent     Ask the loopback model to check that match
  brain pick THREAD MENU NUMBER --consent   Run one listed Action
  brain run|explain THREAD TEXT --consent   Use or explain a shared action
  brain actions|history|stats THREAD --consent  Review shared records
  brain undo THREAD REVISION --consent      Revert a learned record
  brain memory|skills THREAD [QUERY] --consent
  brain skill THREAD status|propose REPLY [NAME REVISION]|approve TICKET|discard TICKET --consent
  brain skill THREAD use|undo NAME REVISION --consent
  brain learn THREAD KIND NAME CONTENT [REVISION] --consent
  brain inspect|verify|optimize|correct|forget THREAD REVISION --consent
  brain feedback THREAD cancelled|failure|unknown --consent
  brain export THREAD NAME REVISION CHANNEL --consent
  brain share THREAD NAME REVISION CHANNEL DEVICE --consent
  brain import THREAD CHANNEL --consent     Read one bundle from stdin
  models [QUERY]                Artificial Analysis comparison
  provider NAME PROGRAM [ARG...] Add a stdin provider
  account NAME BASE DIRECTORY [ID]   Separate provider configuration
  import-codex                  Link enabled local T3 Codex profiles
  refresh-usage NAME             Refresh one linked Codex account
  usage-accounts NAME           List local usage account IDs
  settings [THEME [PROVIDER]]   black (default), system, dark or light
  drafts PROJECT [list [BEFORE]|save|edit ID|remove ID|undo ID|forget ID]
                                Save and edit read plain text from stdin
  preferences [apply]           Show model and display preferences or read a revised snapshot from stdin
  import-t3 DATABASE [--archive] [--config]  Copy history, files and preferences
  t3-work THREAD [BEFORE]       Read plans, agents, sessions and paused T3 work
  t3-schedules [PROJECT]        List paused T3 scheduled tasks
  t3-unsupported                List T3 settings and fields kept only as data
  t3-state thread|project ID    Show preserved T3 state for one record
  activity THREAD [BEFORE]      Page through historical events
  attachments MESSAGE           List files on a message
  export-file ID NEW_PATH       Save one archived file
  tool list                     List integrations
  remote KEY_FILE [OPTIONS]     Start the paired client gateway
  inbox suggest omarchy|boocode COMPONENT   Queue a suspected bug locally
  inbox list [--all] | show ID | draft ID | open [ID] | dismiss ID COUNT
  inbox capture PID EXE SIGNAL   Record a crash locally
  diagnose PID [PROCESS BINARY SIGNAL]   Put a crash prompt and its logs in a new draft";

fn main() -> std::process::ExitCode {
    if let Some(status) = sudo_cli::asked() {
        return status;
    }
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            let _ = writeln!(io::stderr(), "Error: {error:#}");
            let incompatible = matches!(
                error.downcast_ref::<omarchycode::Error>(),
                Some(omarchycode::Error::Incompatible)
            );
            std::process::ExitCode::from(if incompatible {
                omarchycode::INCOMPATIBLE_EXIT
            } else {
                1
            })
        }
    }
}

fn run() -> Result<()> {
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
        "tui" => return terminal(rest),
        "t3" => return launch(Path::new("t3"), rest),
        "tool" if rest.first().is_some_and(|name| name == "workspace") => {
            return workspace_cli::run(rest.get(1..).unwrap_or_default());
        }
        "tool" => return inbox::integration(rest),
        "sync" | "lazy" => return inbox::integration(&args),
        "mcp" => serve_agents()?,
        "setup" => setup_cli::setup(rest)?,
        "reset" => setup_cli::reset(rest)?,
        "restore" => setup_cli::restore(rest)?,
        // The hook that runs after each tool of an agent.
        "overheard" => overheard(rest),
        "extension-server" => return extension_server(rest),
        "inbox" => return inbox::run(rest),
        "diagnose" => return inbox::diagnose(rest),
        "models" => writeln!(
            io::stdout(),
            "{}",
            Store::open()?.compare_models(&rest.join(" "))?.report()
        )?,
        "icon" => icon(rest)?,
        // Installers run this after replacing the CLI. Watchers are Linux user services.
        #[cfg(target_os = "linux")]
        "refresh-watchers" => refresh_watchers()?,
        #[cfg(not(target_os = "linux"))]
        "refresh-watchers" => (),
        "openair-plugin" => openair::adapter()?,
        "openair-ready" => openair::ready(&Store::open()?, rest)?,
        "delegate" | "children" | "collect" => children::run(&Store::open()?, cmd, rest)?,
        "github" => github(&Store::open()?, rest)?,
        "upstream" => ports::run(&Store::open()?, rest)?,
        "alerts" => alerts(&Store::open()?, rest)?,
        "recovery" => recovery(&Store::open()?, rest)?,
        "preferences" => preferences(&Store::open()?, rest)?,
        _ => dispatch(&Store::open()?, cmd, rest)?,
    }
    Ok(())
}

/// Give an agent `BooCode`'s own tools over its pipes.
fn serve_agents() -> Result<()> {
    let thread = env::var("OMARCHYCODE_THREAD").ok();
    let here = thread.and_then(|id| id.parse().ok());
    let store = Store::open()?;
    omarchycode::mcp::Server::new(&store, here).serve(io::stdin().lock(), io::stdout().lock())?;
    Ok(())
}

/// Say what other agents said. Trouble here must never disturb the agent.
fn overheard(args: &[String]) {
    let thread = args.first().and_then(|id| id.parse().ok());
    let said = thread.and_then(|id| {
        let store = Store::open().ok()?;
        omarchycode::around::overheard(&store, id).ok().flatten()
    });
    if let Some(said) = said {
        let _ = writeln!(io::stdout(), "{said}");
    }
}

/// Become an extension's MCP server. It starts once it is used, where the
/// lazy starter is installed.
fn extension_server(args: &[String]) -> Result<()> {
    use std::os::unix::process::CommandExt;
    let [id, name] = args else {
        bail!("Use extension-server EXTENSION NAME");
    };
    let mut real = Store::open()?.extension_server(id, name)?;
    let lazy = sibling("mcp-lazy").ok().filter(|p| p.is_file());
    let Some(lazy) = lazy else {
        return Err(real.exec().into());
    };
    let mut cmd = std::process::Command::new(lazy);
    cmd.args(["--name", name, "--"])
        .arg(real.get_program())
        .args(real.get_args())
        .envs(real.get_envs().filter_map(|(k, v)| Some((k, v?))));
    if let Some(folder) = real.get_current_dir() {
        cmd.current_dir(folder);
    }
    Err(cmd.exec().into())
}

/// Print the launcher icon in the Omarchy accent, or install it for the theme hook.
fn icon(args: &[String]) -> Result<()> {
    match args {
        [] => write!(io::stdout(), "{}", omarchycode::themed_icon())?,
        [op] if op == "install" => {
            let home = env::var_os("HOME").context("Set HOME")?;
            omarchycode::install_icon(Path::new(&home))?;
        }
        _ => bail!("Use icon or icon install"),
    }
    Ok(())
}

/// Restart idle watchers still running the replaced CLI and say what happened.
#[cfg(target_os = "linux")]
fn refresh_watchers() -> Result<()> {
    use omarchycode::services::Outcome;
    let Some(home) = env::var_os("HOME") else {
        return Ok(());
    };
    for report in omarchycode::services::refresh_watchers(Path::new(&home)) {
        match report.outcome {
            Outcome::Refreshed => writeln!(io::stdout(), "Refreshed {}", report.unit)?,
            Outcome::Unchanged => (),
            Outcome::Deferred(reason) => writeln!(
                io::stderr(),
                "Service refresh deferred for {} ({reason}). \
                 Run ~/.local/share/omarchycode/refresh-watchers when idle.",
                report.unit
            )?,
        }
    }
    Ok(())
}

fn recovery(store: &Store, args: &[String]) -> Result<()> {
    use omarchycode::recovery::Side;
    let value = match args {
        [op, id] if op == "enable" || op == "disable" => {
            store.enable_recovery(id.parse()?, op == "enable")?;
            json!({"enabled":op=="enable"})
        }
        [op, id, confirm] if op == "clear" && confirm == "--confirm" => {
            store.clear_recovery(id.parse()?)?;
            json!({"cleared":true})
        }
        [op, thread, rest @ ..] if op == "list" && rest.len() <= 1 => {
            json!(store.recovery(
                thread.parse()?,
                rest.first().map(|s| s.parse()).transpose()?
            )?)
        }
        [op, id] if op == "show" => json!(store.recovery_preview(id.parse()?)?),
        [op, id] if op == "undo" || op == "redo" => {
            let side = if op == "undo" {
                Side::Before
            } else {
                Side::After
            };
            store.restore_file(id.parse()?, side)?;
            json!({"restored":side})
        }
        _ => bail!("Run boocode help for file history commands"),
    };
    writeln!(io::stdout(), "{value}")?;
    Ok(())
}

fn drafts(store: &Store, args: &[String]) -> Result<Value> {
    use omarchycode::drafts::DraftOp;
    let (project, rest) = args.split_first().context("Choose a project")?;
    let project = project.parse()?;
    let body = || tail_input(omarchycode::MAX_PROMPT_BYTES);
    let op = match rest {
        [] => DraftOp::List { before: 0 },
        [op] if op == "list" => DraftOp::List { before: 0 },
        [op, before] if op == "list" => DraftOp::List {
            before: before.parse()?,
        },
        [op] if op == "save" => DraftOp::Save { body: body()? },
        [op, id] if op == "edit" => DraftOp::Edit {
            id: id.clone(),
            body: body()?,
        },
        [op, id] if op == "remove" => DraftOp::Remove { id: id.clone() },
        [op, id] if op == "undo" => DraftOp::Undo { id: id.clone() },
        [op, id] if op == "forget" => DraftOp::Forget { id: id.clone() },
        _ => bail!("Choose list, save, edit, remove, undo or forget"),
    };
    Ok(serde_json::to_value(store.manage_drafts(project, op)?)?)
}

fn preferences(store: &Store, args: &[String]) -> Result<()> {
    match args {
        [] => (),
        [op] if op == "apply" => {
            let request: omarchycode::interface::Snapshot =
                serde_json::from_str(&tail_input(2 * 1024 * 1024)?)?;
            store.save_interface(request.revision, &request.value)?;
        }
        _ => bail!("Use preferences or preferences apply"),
    }
    writeln!(
        io::stdout(),
        "{}",
        serde_json::to_string_pretty(&store.interface()?)?
    )?;
    Ok(())
}
fn github(store: &Store, args: &[String]) -> Result<()> {
    if matches!(args,[op] if op=="check-watches") {
        writeln!(io::stdout(), "{}", json!({"new":store.poll_reviews(true)?}))?;
        return Ok(());
    }
    if let [op, thread, tail @ ..] = args
        && matches!(
            op.as_str(),
            "link" | "unlink" | "links" | "linked" | "watch" | "unwatch" | "updates"
        )
    {
        let id = thread.parse()?;
        let result = match (op.as_str(), tail) {
            ("link" | "unlink", [url]) => {
                store.github_link(id, url, op == "link")?;
                json!(store.github_links(id)?)
            }
            ("watch" | "unwatch", [url]) => {
                store.github_watch(id, url, op == "watch")?;
                json!(store.github_links(id)?)
            }
            ("updates", []) => json!(store.github_updates(id)?),
            ("linked", [url]) => json!(store.github_linked(id, url, None)?),
            ("links", []) => json!(store.github_links(id)?),
            _ => bail!(
                "Use github links|updates THREAD or github link|unlink|linked|watch|unwatch THREAD URL"
            ),
        };
        writeln!(io::stdout(), "{}", serde_json::to_string_pretty(&result)?)?;
        return Ok(());
    }
    github_project(store, args)
}

fn github_project(store: &Store, args: &[String]) -> Result<()> {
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
    github_list(store, project.parse()?, folder, tail)
}

fn github_list(store: &Store, project: i64, folder: Option<&str>, args: &[String]) -> Result<()> {
    use omarchycode::github::{Listing, Read as Output, ViewChange};
    let args = args.iter().map(String::as_str).collect::<Vec<_>>();
    let change = match args.as_slice() {
        ["save", name, list @ ..] => Some(ViewChange::Save((*name).into(), Listing::parse(list)?)),
        ["update", id, rev, name, list @ ..] => Some(ViewChange::Update(
            id.parse()?,
            rev.parse()?,
            (*name).into(),
            Listing::parse(list)?,
        )),
        ["remove", id, rev] => Some(ViewChange::Remove(id.parse()?, rev.parse()?)),
        _ => None,
    };
    let output = if let Some(op) = change {
        Output::Views(store.github_views(project, folder, None, &op)?)
    } else {
        store.github_read(project, folder, &args)?
    };
    writeln!(io::stdout(), "{}", serde_json::to_string_pretty(&output)?)?;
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
            store.monitor_reviews();
            for _ in 0..u32::MAX {
                match store.poll_actions(false) {
                    Err(err @ omarchycode::Error::Incompatible) => return Err(err.into()),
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
        _ => bail!("Run boocode help for alerts commands"),
    };
    writeln!(io::stdout(), "{}", serde_json::to_string_pretty(&result)?)?;
    Ok(())
}
fn arg(args: &[String], index: usize) -> Result<&str> {
    args.get(index)
        .map(String::as_str)
        .context("Missing argument. Run boocode help")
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
        "drafts" => drafts(store, args)?,
        "inspect" | "stop" | "openair-stop" => openair::control(store, cmd, args)?,
        "permission" | "shell-usage" | "approve" | "deny" => shell_control(store, cmd, args)?,
        "brain" => knowledge::execute(store, args)?,
        "experiments" | "hillclimb" => experiment_cli::execute(store, args)?,
        "status" => json!(store.snapshot()?),
        "import-codex" => json!(store.import_codex()?),
        "refresh-usage" => json!(store.refresh_codex_usage(first()?)?),
        "model" => model(store, id()?, args)?,
        "goal" => match goal_cli::change(store, args)? {
            Some(goal) => goal,
            None => return goal_cli::work(store, args, |id, text| send(store, id, text, &[])),
        },
        "agents" => return agents(store, args),
        "usage" | "panel" | "usage-accounts" | "reset-credit" | "enable" | "disable"
        | "harness" => meters(store, cmd, args)?,
        "project" => json!(store.project(first()?, args.get(1..).context("Choose a folder")?)?),
        "root" => {
            store.add_root(id()?, arg(args, 1)?)?;
            Value::Null
        }
        "worktree" | "changes" | "folder" | "reconnect" => return folders(store, cmd, id()?, args),
        "handoff" => transfer(store, id()?, args)?,
        "new" => json!(store.thread(id()?, arg(args, 1)?, None)?),
        "send" => return send_text(store, id()?, args),
        "send-file" => return send_file(store, id()?, args),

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
        "import-t3" | "activity" | "attachments" | "export-file" | "t3-work" | "t3-schedules"
        | "t3-unsupported" | "t3-state" => archive(store, cmd, args)?,
        "settings" => workspace_settings(store, args)?,
        "provider" | "account" => {
            add(store, cmd, args)?;
            json!(store.providers()?)
        }
        _ => bail!("Unknown command. Run boocode help"),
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
                return send(store, start.thread, &prompt, &start.files);
            }
            json!(start.thread)
        }
        _ => bail!("Run boocode help for branch commands"),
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
fn send_text(store: &Store, thread: i64, args: &[String]) -> Result<()> {
    send(
        store,
        thread,
        &tail(args, 1, omarchycode::MAX_PROMPT_BYTES)?,
        &[],
    )
}

fn send_file(store: &Store, thread: i64, args: &[String]) -> Result<()> {
    let prompt = tail(args, 2, omarchycode::MAX_PROMPT_BYTES)?;
    let file = store.stage_file(std::path::Path::new(arg(args, 1)?))?;
    let result = send(store, thread, &prompt, std::slice::from_ref(&file));
    if result.is_err() {
        store.discard_file(&file)?;
    }
    result
}

fn send(store: &Store, thread: i64, text: &str, files: &[omarchycode::DraftFile]) -> Result<()> {
    send_to(store, (thread, None), text, files, |_| {})
}

fn send_to(
    store: &Store,
    destination: (i64, Option<&omarchycode::DeliveryTarget>),
    text: &str,
    files: &[omarchycode::DraftFile],
    saved: impl FnOnce(String),
) -> Result<()> {
    store.monitor_actions();
    let mut out = io::stdout().lock();
    let mut wrote = Ok(());
    store.run_for(
        destination,
        (text, files, &[]),
        &AtomicBool::new(false),
        (saved, |event| {
            if wrote.is_ok() {
                wrote = match event {
                    omarchycode::Output::Preview(_)
                    | omarchycode::Output::Permission(_)
                    | omarchycode::Output::Context(_)
                    | omarchycode::Output::Plan(_)
                    | omarchycode::Output::Usage(_)
                    | omarchycode::Output::Meter(_) => Ok(()),
                    omarchycode::Output::Text(s) | omarchycode::Output::Confirmed(s) => {
                        out.write_all(s.as_bytes()).and_then(|()| out.flush())
                    }
                    omarchycode::Output::Tool(_) | omarchycode::Output::Progress(_) => {
                        io::stderr().write_all(event.display().as_bytes())
                    }
                };
            }
        }),
    )?;
    wrote?;
    writeln!(out)?;
    Ok(())
}
fn meters(store: &Store, cmd: &str, args: &[String]) -> Result<Value> {
    Ok(match cmd {
        "usage" => json!(store.providers()?),
        "harness" => match args {
            [] => json!(store.harness_modes()?),
            [name] if name == "access" => json!(store.reach()?),
            [name, mode] if name == "access" => {
                store.set_reach(match mode.as_str() {
                    "full" => omarchycode::Reach::Computer,
                    "project" => omarchycode::Reach::Project,
                    "sudo" => {
                        sudo_cli::person("give agents sudo access")?;
                        omarchycode::Reach::Sudo
                    }
                    _ => bail!("Expected harness access [full|project|sudo]"),
                })?;
                json!(store.reach()?)
            }
            [name, mode] if matches!(mode.as_str(), "default" | "lean") => {
                store.set_harness_lean(name, mode == "lean")?;
                json!(store.harness_modes()?)
            }
            _ => bail!(
                "Expected harness [codex|claude default|lean] or harness access [full|project|sudo]"
            ),
        },
        "usage-accounts" => usage_accounts(store, arg(args, 0)?)?,
        "panel" => store.usage_panel()?,
        "reset-credit" => match args {
            [name] => store.reset_credit(name, None)?,
            [name, flag, key] if flag == "--confirm" => store.reset_credit(name, Some(key))?,
            _ => bail!("Expected reset-credit NAME [--confirm REVIEW]"),
        },
        "enable" | "disable" => {
            store.set_enabled(arg(args, 0)?, cmd == "enable")?;
            json!(store.providers()?)
        }
        _ => bail!("Unknown usage command"),
    })
}

fn agents(store: &Store, args: &[String]) -> Result<()> {
    let mut cmd = Command::new(sibling("omarchycode-desktop")?);
    match args {
        [] => cmd.env("TASTO_AGENTS", ""),
        [name] if store.profiles()?.iter().any(|p| p.name == *name) => {
            cmd.env("TASTO_AGENTS", name)
        }
        _ => bail!("Choose an enabled provider"),
    };
    Err(cmd.exec()).context("Could not launch desktop")
}
fn open(draft: String) -> Result<()> {
    let mut cmd = Command::new(sibling("omarchycode-desktop")?);
    if draft
        .trim_start()
        .starts_with(omarchycode::thread_link::PREFIX)
    {
        let thread = Store::open()?.thread_argument(&draft)?;
        cmd.env("OMARCHYCODE_THREAD", thread.to_string());
    } else if draft.starts_with("p3code://") {
        bail!("boocode open takes thread links. Open other p3code links on the device they name");
    } else if !draft.is_empty() {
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
/// The terminal app is a program of its own beside this one.
fn terminal(args: &[String]) -> Result<()> {
    let path = sibling("omarchycode-terminal")?;
    ensure!(
        path.is_file(),
        "The terminal app is missing. Install BooCode again so that {} is there",
        path.display()
    );
    launch(&path, args)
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
    ensure!(args.len() <= 3, "Use model THREAD [ID [EFFORT]|-]");
    if let [_, id, effort] = args {
        let current = store.thread_by_id(thread)?;
        let target = omarchycode::Target {
            thread: Some(thread),
            ..omarchycode::Target::blank(current.project)
        };
        store.configure_model(target, &current.provider, Some(id), Some(effort))?;
    } else if let Some(value) = args.get(1) {
        store.set_model(thread, (value != "-").then_some(value.as_str()))?;
    }
    Ok(json!(store.thread_by_id(thread)?.model))
}

fn archive(store: &Store, cmd: &str, args: &[String]) -> Result<Value> {
    let first = || arg(args, 0);
    let id = || Ok::<i64, anyhow::Error>(first()?.parse()?);
    Ok(match cmd {
        "import-t3" => {
            let options = args.get(1..).unwrap_or_default();
            let archive = options.iter().any(|v| v == "--archive");
            let config = options.iter().any(|v| v == "--config");
            ensure!(
                options.len() == usize::from(archive).saturating_add(usize::from(config)),
                "Use import-t3 DATABASE [--archive] [--config]"
            );
            json!(store.migrate_with_preferences(Path::new(first()?), archive, config)?)
        }
        "activity" => json!(store.activity(id()?, args.get(1).map(|v| v.parse()).transpose()?)?),
        "t3-work" => json!(store.past_work(id()?, args.get(1).map(|v| v.parse()).transpose()?)?),
        "t3-schedules" => json!(store.t3_schedules(args.first().map(|v| v.parse()).transpose()?)?),
        "t3-unsupported" => json!(store.t3_unsupported()?),
        "t3-state" => json!(store.t3_state(first()?, arg(args, 1)?.parse()?)?),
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
            let ticket = arg(args, 1)?;
            let root = store
                .permission(id)?
                .is_some_and(|p| p.ticket == ticket && p.wants != omarchycode::access::Wants::Tool);
            if root && cmd == "approve" {
                sudo_cli::person("allow a root command")?;
            }
            store.decide(id, ticket, cmd == "approve")?;
            Ok(Value::Null)
        }
        _ => bail!("Check boocode help"),
    }
}

fn transfer(store: &Store, id: i64, args: &[String]) -> Result<Value> {
    let current = store.thread_by_id(id)?;
    let model = (
        args.get(2).map(String::as_str),
        args.get(3).map(String::as_str),
    );
    Ok(json!(store.handoff(
        id,
        &current.provider,
        arg(args, 1)?,
        model
    )?))
}
fn workspace_settings(store: &Store, args: &[String]) -> Result<Value> {
    if let Some(theme) = args.first() {
        store.save_settings(&Settings {
            theme: theme.clone(),
            provider: args.get(1).cloned(),
        })?;
    }
    Ok(json!(store.settings()?))
}
