pub(crate) mod auth;
mod brainshell;
mod codex;
pub(crate) mod discovery;
mod grok;
mod native;
mod steps;
mod structured;
use crate::{Error, Output, Result, check, run::Request};
use std::{
    process::Stdio,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::{Child, ChildStdout, Command},
    time,
};

fn restrict_environment(cmd: &mut Command, req: &Request) {
    if !req.delegated {
        return;
    }
    cmd.env_clear();
    for key in [
        "PATH",
        "HOME",
        "USER",
        "LOGNAME",
        "LANG",
        "LC_ALL",
        "TERM",
        "TMPDIR",
        "XDG_RUNTIME_DIR",
        "XDG_STATE_HOME",
        "XDG_DATA_HOME",
        "XDG_CONFIG_HOME",
        "XDG_CACHE_HOME",
        "TASTO_HOME",
        "PBRAINCODE_HOME",
        "OMARCHYCODE_HOME",
        "PBRAIN_RECORD",
        "PBRAIN_LEARN",
        "BS_LEARN",
        "BS_RECORD",
    ] {
        if let Some(value) = std::env::var_os(key) {
            cmd.env(key, value);
        }
    }
}

pub(crate) fn configure_home(cmd: &mut Command, profile: &crate::Profile) -> Result<()> {
    for key in profile.hidden_variables() {
        cmd.env_remove(key);
    }
    cmd.envs(profile.account_variables()?);
    Ok(())
}

fn executable(profile: &crate::Profile) -> Result<Command> {
    Ok(
        if matches!(
            profile.command.as_str(),
            "boocode" | "p3code" | "tasto" | "pbraincode" | "omarchycode"
        ) {
            Command::new(
                std::env::current_exe()?
                    .canonicalize()?
                    .with_file_name("omarchycode"),
            )
        } else {
            Command::new(&profile.command)
        },
    )
}

fn arguments(cmd: &mut Command, req: &Request) {
    let profile = &req.profile;
    let Some(files) = &req.files else {
        cmd.args(&profile.args);
        return;
    };
    match (profile.command.as_str(), profile.args.as_slice()) {
        ("codex", [exec, rest @ .., stdin]) if exec == "exec" && stdin == "-" => {
            cmd.arg(exec).args(rest);
            for path in files.images() {
                cmd.arg("--image").arg(path);
            }
            cmd.arg(stdin);
        }
        ("opencode", [run, ..]) if run == "run" => {
            cmd.args(&profile.args);
            for path in &files.paths {
                cmd.arg("--file").arg(path);
            }
        }
        _ => {
            cmd.args(&profile.args);
        }
    }
}

/// Antigravity's flag for acting without asking.
const FREELY: &str = "--dangerously-skip-permissions";

/// Seconds a turn may take: a day.
const LONGEST: u64 = 86_400;

/// A folder of the thread's own for everything it throws away. Programs that
/// ask the system for a temporary place get it too.
fn throwaway(cmd: &mut Command, folder: &std::path::Path) {
    for name in [crate::commands::TAG, "TMPDIR", "CLAUDE_CODE_TMPDIR"] {
        cmd.env(name, folder);
    }
}

fn prepare_command(req: &Request) -> Result<Command> {
    for root in &req.roots {
        crate::folder::verify(root)?;
    }
    let profile = &req.profile;
    let mut cmd = executable(profile)?;
    restrict_environment(&mut cmd, req);
    let cwd = req.roots.first().ok_or_else(missing)?;
    if let Some(tag) = req
        .watch
        .as_ref()
        .and_then(|w| w.inbox.as_ref())
        .and_then(|i| i.tag.as_deref())
    {
        cmd.env("GIT_REFLOG_ACTION", format!("p3code/{tag}"));
    }
    if req.watch.is_some() {
        cmd.env("OMARCHYCODE_THREAD", req.thread.to_string());
    } else {
        cmd.env_remove("OMARCHYCODE_THREAD");
    }
    if let Some(folder) = req.watch.as_ref().and_then(|w| w.scratch.as_ref()) {
        throwaway(&mut cmd, folder);
    }
    root_access(&mut cmd, req);
    cmd.current_dir(cwd)
        .env("OMARCHYCODE_ROOTS", serde_json::to_string(&req.roots)?)
        .kill_on_drop(true)
        .process_group(0);
    cmd.env_remove("OMARCHYCODE_ATTACHMENTS");
    if let Some(files) = &req.files {
        cmd.env("OMARCHYCODE_ATTACHMENTS", &files.manifest);
    }
    Ok(cmd)
}

/// Puts our own `sudo` before the system's for an agent that may use it.
fn root_access(cmd: &mut Command, req: &Request) {
    let Some(ours) = req.watch.as_ref().and_then(|w| w.shims.as_ref()) else {
        return;
    };
    if !req.reach.free() {
        return;
    }
    let path = std::env::var_os("PATH").unwrap_or_else(|| "/usr/local/bin:/usr/bin:/bin".into());
    let all = std::iter::once(ours.clone()).chain(std::env::split_paths(&path));
    if let Ok(all) = std::env::join_paths(all) {
        cmd.env("PATH", all);
    }
}

/// What tells the agent, after each tool, what the others said.
fn listener(req: &Request) -> Option<&str> {
    req.control.as_ref()?.listen.as_deref()
}

/// Hands `BooCode`'s own tools to an agent that takes them as arguments.
/// Codex and Grok get them on their own paths.
fn attach(cmd: &mut Command, req: &Request) -> Result<()> {
    let format = native::Format::detect(req);
    if format == Some(native::Format::OpenCode)
        && (req.control.is_some() || !req.without.is_empty())
    {
        let own = req.control.as_ref().map(crate::mcp::Attachment::opencode);
        let mut settings = own.unwrap_or_else(|| serde_json::json!({}));
        req.without.opencode(&mut settings);
        crate::mcp::opencode_settings(cmd, &settings);
    }
    let Some(control) = &req.control else {
        return Ok(());
    };
    match format {
        Some(native::Format::Claude) => control.claude(cmd, req.reach.free()),
        None if req.profile.command == "agy" => control.antigravity(cmd)?,
        // OpenCode has it among its settings above.
        _ => (),
    }
    Ok(())
}

/// The servers this app brings, which stay whatever else is off.
fn given(req: &Request) -> Vec<&str> {
    let names = req.control.as_ref().map(crate::mcp::Attachment::names);
    names.unwrap_or_default()
}

fn configured(req: &Request, rpc: bool) -> Result<Command> {
    let profile = &req.profile;
    let mut cmd = prepare_command(req)?;
    if codex::active(req) {
        cmd.arg("app-server");
        cmd.args(crate::keep::codex_hooks(req.gate.keep(), listener(req)));
        if let Some(control) = &req.control {
            cmd.args(control.codex());
        }
        let folder = req.roots.first().map_or("/", String::as_str);
        cmd.args(
            req.without
                .codex(profile, std::path::Path::new(folder), &given(req)),
        );
    } else if let Some(args) = grok::options(req) {
        cmd.args(["agent", "--no-leader"]).args(args);
        if req.reach.free() {
            cmd.arg("--always-approve");
        }
        cmd.arg("stdio");
    } else if rpc {
        let args = profile
            .args
            .strip_prefix(&[String::from("run")])
            .unwrap_or(&profile.args);
        cmd.arg("rpc").args(args);
    } else {
        arguments(&mut cmd, req);
        attach(&mut cmd, req)?;
        if let Some(format) = native::Format::detect(req) {
            cmd.args(format.flags());
            if req.lean && format == native::Format::Claude {
                cmd.args(crate::harness::CLAUDE_FLAGS);
            }
            if req.reach.free() {
                cmd.args(format.freely());
            }
            if format == native::Format::Claude && req.planned() {
                // Newer models have no list of steps until it is asked for.
                cmd.env("CLAUDE_CODE_ENABLE_TODO_TOOLS", "1");
            }
            if format == native::Format::Claude {
                let hooks = crate::keep::claude_hooks(req.gate.keep(), listener(req));
                if let Some(settings) = req.without.claude(hooks, &given(req)) {
                    cmd.arg("--settings").arg(settings);
                }
            }
            if format.converses(req) {
                cmd.args(["--input-format", "stream-json"]);
            }
        }
    }
    configure_home(&mut cmd, profile)?;
    Ok(cmd)
}

fn command(req: &Request, rpc: bool) -> Result<(Command, String)> {
    let profile = &req.profile;
    let mut cmd = configured(req, rpc)?;
    let mut input = req
        .files
        .as_ref()
        .map_or_else(|| req.text.clone(), |f| f.include(&req.text));
    for root in req.roots.iter().skip(1) {
        if !codex::active(req) && matches!(profile.command.as_str(), "codex" | "claude" | "agy") {
            cmd.arg("--add-dir").arg(root);
        }
    }
    if req.roots.len() > 1 {
        input = format!(
            "Project folders: {}\n\n{}",
            serde_json::to_string(&req.roots)?,
            input
        );
    }
    if let Some(command) = &req.command
        && native::Format::detect(req) != Some(native::Format::Claude)
    {
        if !input.is_empty() {
            input.push_str("\n\n");
        }
        input.push_str(command);
    }
    let asks = !profile.args.iter().any(|v| v == FREELY);
    if profile.command == "agy" && req.reach.free() && asks {
        cmd.arg(FREELY);
    }
    if profile.command == "agy"
        && !profile.args.iter().any(|v| {
            matches!(v.as_str(), "-p" | "--print" | "--prompt") || v.starts_with("--print=")
        })
    {
        check(
            input.len() < 120_000,
            "Antigravity prompt exceeds the argument limit",
        )?;
        cmd.arg(format!("--print={input}"));
        input.clear();
    }
    if profile.command == "bs" && !rpc {
        check(
            input.len() < 120_000,
            "Brainshell prompt exceeds the argument limit",
        )?;
        cmd.arg(format!("Task: {input}"));
        input.clear();
    }
    cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(
        if codex::active(req) || grok::options(req).is_some() {
            Stdio::null()
        } else {
            Stdio::piped()
        },
    );
    Ok((cmd, input))
}

pub(crate) fn execute(
    req: &Request,
    cancel: &AtomicBool,
    emit: impl FnMut(Output<'_>),
) -> Result<String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let watch = req.watch.as_ref();
    // A turn can hold a long build. The person stops it when they want to.
    let usual = if watch.is_some() { LONGEST } else { 20 };
    let limit = req.patience.unwrap_or(usual);
    runtime.block_on(async {
        if cancel.load(Ordering::Acquire) || watch.is_some_and(crate::turn::Watch::stopping) { return Err(Error::Stopped) }
        let rpc=tokio::select!{
            result=structured::available(req)=>result?,
            ()=cancelled(cancel,watch)=>return Err(Error::Stopped)
        };
        let (mut cmd,input)=command(req,rpc)?;
        let mut child=cmd.spawn().map_err(|err|{
            Error::Invalid(format!("Could not launch {} in this project: {err}",req.profile.name))
        })?;
        if watch.is_some_and(|w| w.gentle) && let Some(pid)=child.id() {
            crate::commands::give_way(pid);
        }
        let emit=std::cell::RefCell::new(emit);
        let say=|out:Output<'_>|(emit.borrow_mut())(out);
        let outcome=tokio::select!{
            ()=questions(watch,say)=>Err(missing()),
            result=async {
                let emit=say;
                if codex::active(req) {codex::communicate(req,&mut child,&input,emit).await}
                else if grok::options(req).is_some() {grok::communicate(req,&mut child,&input,emit).await}
                else if rpc {structured::communicate(req,&mut child,emit).await}
                else {communicate(&mut child,input,req,emit).await}
            }=>result,
            ()=cancelled(cancel,watch)=>Err(Error::Stopped),
            ()=time::sleep(Duration::from_secs(limit))=>Err(Error::Invalid(format!("Agent exceeded {limit} seconds")))
        };
        if outcome.is_err() && let Some(pid)=child.id(){
            // Descendants can inherit the output pipes and outlive a cancelled provider.
            let _signal=Command::new("/bin/kill")
                .args(["-KILL","--",&format!("-{pid}")])
                .stderr(Stdio::null()).status().await;
            let _reaped=child.kill().await;
        }
        outcome
    })
}

/// Shows what commands of this turn ask the person from other processes.
async fn questions(watch: Option<&crate::turn::Watch>, mut emit: impl FnMut(Output<'_>)) {
    let Some(watch) = watch else {
        return std::future::pending().await;
    };
    let mut outside = crate::access::Outside::default();
    // As long as the turn: the caller drops it when the turn ends.
    loop {
        if outside.look(watch) {
            emit(Output::Permission(outside.shown.as_ref()));
        }
        time::sleep(Duration::from_millis(300)).await;
    }
}

async fn cancelled(cancel: &AtomicBool, watch: Option<&crate::turn::Watch>) {
    // A little longer than any turn.
    for tick in 0..=1_800_000u32 {
        if cancel.load(Ordering::Acquire)
            || (tick.is_multiple_of(5) && watch.is_some_and(crate::turn::Watch::stopping))
        {
            return;
        }
        time::sleep(Duration::from_millis(50)).await;
    }
}
fn missing() -> Error {
    Error::Invalid("Provider pipe unavailable".into())
}

async fn communicate(
    child: &mut Child,
    input: String,
    req: &Request,
    mut emit: impl FnMut(Output<'_>),
) -> Result<String> {
    let mut stdin = child.stdin.take().ok_or_else(missing)?;
    let stdout = child.stdout.take().ok_or_else(missing)?;
    let mut stderr = child.stderr.take().ok_or_else(missing)?.take(8_388_609);
    let mut diagnostic = Vec::new();
    let format = native::Format::detect(req);
    let (answer, ()) = tokio::try_join!(
        async {
            if let Some(f) = format.filter(|f| f.converses(req)) {
                return native::read(stdout, Some((stdin, input)), req, f, &mut emit).await;
            }
            let ((), reply) = tokio::try_join!(
                async move {
                    if let Err(e) = stdin.write_all(input.as_bytes()).await
                        && e.kind() != std::io::ErrorKind::BrokenPipe
                    {
                        return Err(e.into());
                    }
                    drop(stdin);
                    Ok::<(), Error>(())
                },
                async {
                    match format {
                        Some(f) => native::read(stdout, None, req, f, &mut emit).await,
                        None => decode(stdout, req.profile.command == "bs", &mut emit).await,
                    }
                }
            )?;
            Ok(reply)
        },
        async {
            let n = stderr.read_to_end(&mut diagnostic).await?;
            check(n <= 8_388_608, "Provider diagnostics exceeded 8 MiB")
        }
    )?;
    let status = child.wait().await?;
    if format.is_some() {
        check(
            status.success(),
            "Provider exited before confirming the response",
        )?;
        emit(Output::Confirmed(&answer));
    }
    if !status.success() || answer.trim().is_empty() {
        return Err(ended(status, &diagnostic));
    }
    if let Some(call) = refused(&diagnostic) {
        return Err(Error::Invalid(format!(
            "The agent stopped early: {call}. Allow it in this provider's arguments, then send again."
        )));
    }
    Ok(answer)
}

fn ended(status: std::process::ExitStatus, diagnostic: &[u8]) -> Error {
    let hint = String::from_utf8_lossy(diagnostic)
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("No reply received")
        .chars()
        .take(512)
        .collect::<String>();
    Error::Invalid(format!("Provider ended ({status}). {hint}"))
}

/// The tool call a headless agent could not get approval for. Such a run stops
/// there and still exits with success, so the reply would look finished.
fn refused(diagnostic: &[u8]) -> Option<String> {
    String::from_utf8_lossy(diagnostic)
        .lines()
        .take(4096)
        .find(|l| l.starts_with("permission required:") && l.contains("cannot ask for approval"))
        .map(|l| l.chars().take(400).collect())
}

async fn decode(
    pipe: ChildStdout,
    brainshell: bool,
    mut emit: impl FnMut(Output<'_>),
) -> Result<String> {
    if !brainshell {
        return stream(pipe, |text| emit(Output::Text(text))).await;
    }
    let mut decoder = brainshell::Decoder::default();
    stream(pipe, |chunk| decoder.push(chunk, &mut emit)).await?;
    Ok(decoder.finish(&mut emit))
}

async fn stream(mut pipe: ChildStdout, mut on_text: impl FnMut(&str)) -> Result<String> {
    let mut buf = [0u8; 8192];
    let mut body = Vec::new();
    let mut sent = 0;
    for _ in 0..=crate::MAX_REPLY_BYTES {
        let n = pipe.read(&mut buf).await?;
        if n == 0 {
            return String::from_utf8(body).map_err(|e| Error::Invalid(e.to_string()));
        }
        check(
            body.len().saturating_add(n) <= crate::MAX_REPLY_BYTES,
            "Provider reply exceeded 2 MiB",
        )?;
        body.extend_from_slice(buf.get(..n).ok_or_else(missing)?);
        let tail = body.get(sent..).ok_or_else(missing)?;
        let valid = match std::str::from_utf8(tail) {
            Ok(s) => s,
            Err(e) if e.error_len().is_none() => {
                std::str::from_utf8(tail.get(..e.valid_up_to()).ok_or_else(missing)?)
                    .map_err(|_| missing())?
            }
            Err(e) => return Err(Error::Invalid(e.to_string())),
        };
        if !valid.is_empty() {
            on_text(valid);
            sent = sent.saturating_add(valid.len());
        }
    }
    Err(Error::Invalid("Too many provider chunks".into()))
}

#[cfg(test)]
mod kern_reference;

#[cfg(test)]
mod access_tests {
    use super::*;
    use crate::{Profile, Reach};

    fn flags(program: &str, reach: Reach) -> Result<Vec<String>> {
        let req = Request {
            files: None,
            delegated: false,
            link_pulls: false,
            session: crate::run::Session::Resume,
            control: None,
            without: crate::tools::Withheld::default(),
            lean: false,
            reach,
            command: Some("/review now".into()),
            profile: Profile {
                name: program.into(),
                command: program.into(),
                args: Vec::new(),
                home: None,
                usage_file: None,
                usage_account: None,
            },
            roots: vec!["/".into()],
            text: "Look first.".into(),
            thread: 1,
            watch: None,
            patience: None,
            gate: crate::keep::Gate::default(),
        };
        let (cmd, _) = command(&req, false)?;
        let args = cmd.as_std().get_args();
        Ok(args.map(|a| a.to_string_lossy().into_owned()).collect())
    }

    #[test]
    fn agents_act_freely_unless_they_are_kept_to_the_project() -> Result<()> {
        assert_eq!(
            flags("agy", Reach::Computer)?,
            [FREELY, "--print=Look first.\n\n/review now"]
        );
        assert_eq!(
            flags("agy", Reach::Project)?,
            ["--print=Look first.\n\n/review now"]
        );
        for reach in [Reach::Computer, Reach::Project] {
            let freely = native::Format::Claude.freely();
            assert_eq!(freely.last(), Some(&"bypassPermissions"));
            assert!(!flags("other", reach)?.iter().any(|a| a == FREELY));
        }
        Ok(())
    }
}
