pub(crate) mod auth;
mod brainshell;
mod codex;
pub(crate) mod discovery;
mod grok;
mod native;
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

fn configure_home(cmd: &mut Command, profile: &crate::Profile) -> Result<()> {
    if let Some(home) = &profile.home {
        check(home.is_dir(), "The account directory is unavailable")?;
        let key = match profile.command.as_str() {
            "codex" => "CODEX_HOME",
            "claude" => "CLAUDE_CONFIG_DIR",
            _ => "GROK_HOME",
        };
        for key in [
            "OPENAI_API_KEY",
            "ANTHROPIC_API_KEY",
            "ANTHROPIC_AUTH_TOKEN",
            "CLAUDE_CODE_OAUTH_TOKEN",
            "XAI_API_KEY",
            "CODEX_API_KEY",
        ] {
            cmd.env_remove(key);
        }
        cmd.env(key, home);
    }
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

fn configured(req: &Request, rpc: bool) -> Result<Command> {
    let profile = &req.profile;
    let mut cmd = prepare_command(req)?;
    if codex::active(req) {
        cmd.arg("app-server");
    } else if let Some(args) = grok::options(req) {
        cmd.args(["agent", "--no-leader"]).args(args).arg("stdio");
    } else if rpc {
        let args = profile
            .args
            .strip_prefix(&[String::from("run")])
            .unwrap_or(&profile.args);
        cmd.arg("rpc").args(args);
    } else {
        arguments(&mut cmd, req);
        if let Some(format) = native::Format::detect(req) {
            cmd.args(format.flags());
            if req.lean && format == native::Format::Claude {
                cmd.args(crate::harness::CLAUDE_FLAGS);
            }
            if format.notices(req) {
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
    let limit = if watch.is_some() { 3600 } else { 20 };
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
        let outcome=tokio::select!{
            result=async {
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

async fn cancelled(cancel: &AtomicBool, watch: Option<&crate::turn::Watch>) {
    for tick in 0..=72_000u32 {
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
            if let Some(f) = format.filter(|f| f.notices(req)) {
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
