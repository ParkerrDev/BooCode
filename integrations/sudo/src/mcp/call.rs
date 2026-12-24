//! What each tool does when it is called.
//!
//! Every call that can change the system goes through [`execute`]: the policy
//! is asked, the command runs on a pty with the credential at hand, and the
//! audit log is written, refused or not.

use super::Error;
use crate::config::Config;
use crate::platform::Platform;
use crate::policy::Decision;
use crate::scrub::Scrubber;
use crate::{audit, config, omarchy, pkg as brew, pty, rootfile, store, util};
use serde_json::{json, Value};
use sha2::Digest as _;
use std::time::Duration;

/// Asks whether a command may run, given its reason. The error says why not.
pub type Approve<'a> = dyn Fn(&str, Option<&str>) -> Result<(), String> + 'a;

/// Who is calling: whose session it is, who has to say yes, and who hears
/// that the saved password no longer works.
pub struct Caller<'a> {
    /// The session, for the audit log.
    pub session: Option<String>,
    /// Asked once the policy allows a command, before the password is used.
    /// The error is what the agent is told instead.
    pub approve: &'a Approve<'a>,
    /// Told when sudo turned the saved password down.
    pub rejected: &'a dyn Fn(),
}

impl Caller<'_> {
    /// A client that asks the person itself before it calls, as Claude Code
    /// does for the tools marked so in their definitions.
    #[must_use]
    pub fn asks_itself(params: &Value) -> Self {
        Self {
            session: params
                .get("_meta")
                .and_then(|m| m.get("claudecode/toolUseId"))
                .and_then(Value::as_str)
                .map(str::to_string),
            approve: &|_, _| Ok(()),
            rejected: &|| {},
        }
    }
}

/// Run the tool a `tools/call` request names, and wrap what it says.
#[must_use]
pub fn call_tool(params: &Value, caller: &Caller) -> Value {
    let name = params
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let args = params.get("arguments").cloned().unwrap_or(json!({}));

    let platform = Platform::current();
    let outcome = match name {
        "omarchy_commands" | "omarchy_run" if !platform.has_omarchy_tools() => {
            Err(Error::NoSuchTool(name.to_string()))
        }
        "omarchy_commands" => omarchy_commands(&args),
        "omarchy_run" => omarchy_run(&args, caller),
        "pkg" if platform == Platform::Mac => brew_pkg(&args, caller),
        "pkg" => pkg(&args, caller),
        "root_file" => root_file(&args, caller),
        "sudo_run" => run(&args, true, caller),
        "run_with_password" => run(&args, false, caller),
        // The second names are the ones these had in elevate.
        "sudo_status" | "elevate_status" => status(),
        "sudo_revoke" | "elevate_revoke" => revoke(&args),
        "sudo_audit" | "elevate_audit" => audit_tool(&args),
        other => Err(Error::NoSuchTool(other.to_string())),
    };

    match outcome {
        Ok(text) => json!({ "content": [{ "type": "text", "text": text }], "isError": false }),
        // A refusal or a broker failure is reported as a tool error, not a
        // JSON-RPC error, so the model can read the explanation and adjust
        // instead of seeing an opaque protocol fault.
        Err(failure) => {
            json!({ "content": [{ "type": "text", "text": failure.to_string() }], "isError": true })
        }
    }
}

/// One privileged run, however it was asked for.
struct Job<'a> {
    /// The name it gets in the audit log.
    event: &'static str,
    /// What the user approved and what the policy and the audit log see.
    shown: &'a str,
    /// What the pty runs.
    exec: &'a str,
    reason: Option<&'a str>,
    cwd: Option<&'a str>,
    prompt_pattern: Option<&'a str>,
    max_prompts: usize,
    timeout_secs: Option<u64>,
}

/// As root, with any cached sudo authentication discarded first.
///
/// `sudo -k`, for two reasons: a stale timestamp from the user's own shell
/// would otherwise let this run without the credential we are accounting
/// for, and, more importantly, we do not want to leave a validated sudo
/// timestamp behind that lets the agent run `sudo` directly through plain
/// Bash for the next few minutes.
fn as_root(script: &str) -> String {
    format!("sudo -k -- /bin/sh -c {}", util::shell_quote(script))
}

fn execute(job: &Job, caller: &Caller) -> Result<String, Error> {
    let cfg = Config::load()?;

    // Build the scrubber before evaluating policy. A refused command is still
    // written to the audit log, and a command string can contain the
    // credential (that is precisely the case the redaction hooks exist for),
    // so the refusal path must be able to redact too.
    let secret = store::load_configured(&cfg)?;
    let scrubber = Scrubber::new(&secret);

    if let Decision::Refuse(why) = cfg.policy.evaluate(job.shown, job.reason) {
        audit::record(&refusal_entry(job, &why.to_string()), Some(&scrubber));
        return Err(Error::Refused(why));
    }
    if let Err(why) = (caller.approve)(job.shown, job.reason) {
        audit::record(&refusal_entry(job, &why), Some(&scrubber));
        return Err(Error::Declined(why));
    }

    let timeout = job
        .timeout_secs
        .unwrap_or(cfg.policy.default_timeout_secs)
        .clamp(1, 3600);

    let request = pty::Request {
        command: job.exec,
        shell: "/bin/sh",
        cwd: job.cwd,
        timeout: Duration::from_secs(timeout),
        max_output: cfg.policy.max_output_bytes,
        extra_prompt: job.prompt_pattern,
        // One by default. See pty::Request::max_injections: sudo retries a
        // rejected password three times, which is enough to trip pam_faillock
        // and lock the user out of their own machine.
        max_injections: job.max_prompts.clamp(1, 3),
        policy: &cfg.policy,
    };

    let started = std::time::Instant::now();
    let outcome = pty::run(&request, &secret, &scrubber)?;

    audit::record(
        &outcome_entry(job, &outcome, caller.session.clone().or_else(session_id)),
        Some(&scrubber),
    );
    if outcome.injections > 0 && pty::looks_like_auth_failure(&outcome.output) {
        (caller.rejected)();
    }

    Ok(render(&outcome, started.elapsed()))
}

/// The audit entry for a call the policy turned down.
fn refusal_entry(job: &Job, why: &str) -> audit::Entry {
    audit::Entry {
        at: audit::now_rfc3339(),
        event: "refused".into(),
        command: Some(job.shown.to_string()),
        reason: job.reason.map(str::to_string),
        exit_code: None,
        outcome: Some(why.to_string()),
        credential_used: false,
        redactions: 0,
        session: session_id(),
    }
}

/// The audit entry for a call that ran, however it ended.
fn outcome_entry(job: &Job, outcome: &pty::Outcome, session: Option<String>) -> audit::Entry {
    audit::Entry {
        at: audit::now_rfc3339(),
        event: job.event.into(),
        command: Some(job.shown.to_string()),
        reason: job.reason.map(str::to_string),
        exit_code: Some(outcome.exit_code),
        outcome: Some(match (outcome.timed_out, outcome.exit_code) {
            (true, _) => "timed out".into(),
            (false, 0) => "ok".into(),
            (false, c) => format!("exit {c}"),
        }),
        credential_used: outcome.injections > 0,
        redactions: outcome.redactions,
        session,
    }
}

/// A count from the request, held between `least` and `most`, or `fallback`
/// when the request does not give one.
fn count(args: &Value, key: &str, fallback: u64, (least, most): (u64, u64)) -> usize {
    let asked = args.get(key).and_then(Value::as_u64).unwrap_or(fallback);
    // What comes out of the clamp is small, so it fits wherever it is put.
    usize::try_from(asked.clamp(least, most)).unwrap_or(1)
}

fn max_prompts(args: &Value) -> usize {
    count(args, "max_prompts", 1, (1, 3))
}

fn run(args: &Value, root: bool, caller: &Caller) -> Result<String, Error> {
    let command = args
        .get("command")
        .and_then(Value::as_str)
        .ok_or(Error::CommandRequired)?;
    let exec = if root {
        as_root(command)
    } else {
        command.to_string()
    };

    execute(
        &Job {
            event: if root {
                "sudo_run"
            } else {
                "run_with_password"
            },
            shown: command,
            exec: &exec,
            reason: args.get("reason").and_then(Value::as_str),
            cwd: args.get("cwd").and_then(Value::as_str),
            prompt_pattern: args.get("prompt_pattern").and_then(Value::as_str),
            max_prompts: max_prompts(args),
            timeout_secs: args.get("timeout_seconds").and_then(Value::as_u64),
        },
        caller,
    )
}

// ---------------------------------------------------------------------------
// Omarchy
// ---------------------------------------------------------------------------

fn omarchy_commands(args: &Value) -> Result<String, Error> {
    let query = args.get("query").and_then(Value::as_str).map(str::trim);
    let group = args.get("group").and_then(Value::as_str).map(str::trim);
    let query = query.filter(|q| !q.is_empty());
    let group = group.filter(|g| !g.is_empty());
    let sudo_only = args
        .get("sudo_only")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let limit = count(args, "limit", 30, (1, 100));

    let commands = omarchy::catalog()?;
    if query.is_none() && group.is_none() && !sudo_only {
        return Ok(omarchy::render_groups(&commands));
    }
    let found = omarchy::search(&commands, query, group, sudo_only);
    Ok(omarchy::render(&found, limit))
}

/// The strings of a JSON array argument, refusing anything that is not one.
fn words(args: &Value, key: &'static str) -> Result<Vec<String>, Error> {
    let list = args
        .get(key)
        .and_then(Value::as_array)
        .ok_or(Error::WordsRequired(key))?;
    let mut out = Vec::with_capacity(list.len());
    for item in list {
        let Some(word) = item.as_str() else {
            return Err(Error::WordNotAString(key));
        };
        if word.contains('\0') || word.len() > 4096 {
            return Err(Error::WordUnusable(key));
        }
        out.push(word.to_string());
    }
    if out.is_empty() {
        return Err(Error::WordsEmpty(key));
    }
    Ok(out)
}

/// `omarchy <words>` as one command line, each word quoted where it has to be.
fn omarchy_line(program: &str, words: &[String]) -> String {
    let mut line = util::shell_quote(program);
    for word in words {
        line.push(' ');
        line.push_str(&util::shell_quote(word));
    }
    line
}

/// Run `omarchy <words>` on the pty as the user, answering its sudo prompt.
fn run_omarchy(
    event: &'static str,
    words: &[String],
    args: &Value,
    default_timeout: Option<u64>,
    caller: &Caller,
) -> Result<String, Error> {
    let dispatcher = omarchy::dispatcher()?;
    let commands = omarchy::catalog()?;
    let Some((command, _)) = omarchy::find(&commands, words) else {
        let near = omarchy::search(&commands, words.first().map(String::as_str), None, false);
        return Err(Error::NotACommand {
            words: words.join(" "),
            hint: if near.is_empty() {
                "Find the right one with omarchy_commands.".to_string()
            } else {
                format!("Closest:\n{}", omarchy::render(&near, 8))
            },
        });
    };

    let shown = omarchy_line("omarchy", words);
    let exec = omarchy_line(&dispatcher.to_string_lossy(), words);
    let mut report = execute(
        &Job {
            event,
            shown: &shown,
            exec: &exec,
            reason: args.get("reason").and_then(Value::as_str),
            cwd: args.get("cwd").and_then(Value::as_str),
            prompt_pattern: None,
            max_prompts: max_prompts(args),
            timeout_secs: args
                .get("timeout_seconds")
                .and_then(Value::as_u64)
                .or(default_timeout),
        },
        caller,
    )?;

    if !command.requires_sudo && !report.contains("password supplied") {
        util::append(
            &mut report,
            format_args!(
                "\n(`{}` did not ask for sudo: plain Bash runs it without an approval.)\n",
                command.route
            ),
        );
    }
    Ok(report)
}

fn omarchy_run(args: &Value, caller: &Caller) -> Result<String, Error> {
    let mut words = words(args, "args")?;
    // Forgiving of the one mistake everybody makes.
    if words.first().is_some_and(|w| w == "omarchy") {
        words.remove(0);
    }
    if words.is_empty() {
        return Err(Error::NoCommandWords);
    }
    run_omarchy("omarchy_run", &words, args, None, caller)
}

fn pkg(args: &Value, caller: &Caller) -> Result<String, Error> {
    let action = args
        .get("action")
        .and_then(Value::as_str)
        .ok_or(Error::ActionRequired)?;
    let aur = args.get("aur").and_then(Value::as_bool).unwrap_or(false);
    let packages = words(args, "packages")?;
    if packages.len() > 50 {
        return Err(Error::TooManyPackages);
    }
    for name in &packages {
        if !omarchy::valid_package(name) {
            return Err(Error::NotAPackage(name.clone()));
        }
    }

    if action == "remove" {
        if let Some((name, why)) = packages
            .iter()
            .find_map(|name| omarchy::protected_package(name).map(|why| (name, why)))
        {
            return Err(Error::Protected {
                name: name.clone(),
                why,
            });
        }
    }

    let (route, default_timeout): (&[&str], u64) = match (action, aur) {
        ("add", false) => (&["pkg", "add"], 900),
        ("add", true) => (&["pkg", "aur", "add"], 1800),
        ("remove", _) => (&["pkg", "drop"], 900),
        _ => return Err(Error::BadAction(action.to_string())),
    };
    let mut words: Vec<String> = route.iter().map(|w| (*w).to_string()).collect();
    words.extend(packages);
    run_omarchy("pkg", &words, args, Some(default_timeout), caller)
}

/// `pkg` on macOS: Homebrew, as the user.
fn brew_pkg(args: &Value, caller: &Caller) -> Result<String, Error> {
    let action = match args.get("action").and_then(Value::as_str) {
        None => return Err(Error::ActionRequired),
        Some("add") => brew::Action::Add,
        Some("remove") => brew::Action::Remove,
        Some(other) => return Err(Error::BadAction(other.to_string())),
    };
    let cask = args.get("cask").and_then(Value::as_bool).unwrap_or(false);
    let packages = words(args, "packages")?;
    if packages.len() > 50 {
        return Err(Error::TooManyPackages);
    }
    if let Some(name) = packages.iter().find(|name| !brew::valid_name(name)) {
        return Err(Error::NotAPackage(name.clone()));
    }
    let program = brew::brew().ok_or(Error::NoBrew)?;

    let shown = brew::shown(action, cask, &packages);
    let exec = brew::exec(&program, action, cask, &packages);
    execute(
        &Job {
            event: "pkg",
            shown: &shown,
            exec: &exec,
            reason: args.get("reason").and_then(Value::as_str),
            cwd: None,
            prompt_pattern: None,
            max_prompts: max_prompts(args),
            timeout_secs: args
                .get("timeout_seconds")
                .and_then(Value::as_u64)
                .or(Some(brew::default_timeout(action, cask))),
        },
        caller,
    )
}

/// A private place for the content of a `root_file` call on its way to root.
fn stage_dir() -> std::path::PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(std::path::PathBuf::from)
        .filter(|dir| dir.is_absolute() && dir.is_dir())
        .map_or_else(
            || config::state_dir().join("stage"),
            |dir| dir.join("elevate"),
        )
}

fn root_file(args: &Value, caller: &Caller) -> Result<String, Error> {
    let path = args
        .get("path")
        .and_then(Value::as_str)
        .ok_or(Error::PathRequired)?;
    let content = args
        .get("content")
        .and_then(Value::as_str)
        .ok_or(Error::ContentRequired)?;
    let mode = args.get("mode").and_then(Value::as_str);

    let omarchy_root = omarchy::root();
    let plan = rootfile::plan(path, mode, omarchy_root.as_deref())?;
    rootfile::check_content(&plan, content.as_bytes())?;

    let sha256 = hex::encode(sha2::Sha256::digest(content.as_bytes()));
    let stage = stage_dir().join(format!("stage.{}", config::random_token()?));
    config::write_private(&stage, content.as_bytes())?;

    // 2026-10-10T17:46:00Z, without the punctuation a file name does not want
    let stamp = audit::now_rfc3339().replace(['-', ':'], "");
    let script = rootfile::script(
        &plan,
        &stage,
        &sha256,
        &stamp,
        std::path::Path::new(rootfile::BACKUP_DIR),
    );
    // No parentheses or other shell punctuation: `strict` policy reads this as
    // it would a command line, and allows it by its first word, `root_file`.
    let shown = format!(
        "root_file {path} {} bytes sha256 {}",
        content.len(),
        sha256.get(..12).unwrap_or(&sha256)
    );

    let result = execute(
        &Job {
            event: "root_file",
            shown: &shown,
            exec: &as_root(&script),
            reason: args.get("reason").and_then(Value::as_str),
            cwd: None,
            prompt_pattern: None,
            max_prompts: 1,
            timeout_secs: Some(60),
        },
        caller,
    );
    // The staged copy has done its work, whether or not the call did. It sits
    // in a directory only its owner can enter either way.
    let _ = std::fs::remove_file(&stage);

    let mut report = result?;
    if report.starts_with("exit_code: 0 ") {
        if let Some(next) = rootfile::afterwards(&plan.dest) {
            util::append(&mut report, format_args!("\nNext: {next}\n"));
        }
    }
    Ok(report)
}

fn render(outcome: &pty::Outcome, elapsed: Duration) -> String {
    let mut report = String::new();

    util::append(
        &mut report,
        format_args!(
            "exit_code: {}  ({:.1}s",
            outcome.exit_code,
            elapsed.as_secs_f64()
        ),
    );
    if outcome.injections > 0 {
        util::append(
            &mut report,
            format_args!(", password supplied {}x", outcome.injections),
        );
    }
    report.push_str(")\n");

    report.push_str(&warnings(outcome));

    report.push_str("\n--- output (stdout and stderr, combined) ---\n");
    if outcome.output.trim().is_empty() {
        report.push_str("(no output)\n");
    } else {
        report.push_str(&outcome.output);
        if !outcome.output.ends_with('\n') {
            report.push('\n');
        }
    }
    report
}

/// The lines that say a command did not simply run and finish.
fn warnings(outcome: &pty::Outcome) -> String {
    let mut report = String::new();
    if outcome.timed_out {
        report.push_str("TIMED OUT: the command was killed. It may have been waiting for input BooCode could not answer.\n");
    }
    if let Some(sig) = &outcome.signal {
        util::append(&mut report, format_args!("terminated by signal {sig}\n"));
    }
    if !outcome.withheld_from.is_empty() {
        util::append(
            &mut report,
            format_args!(
                "PASSWORD WITHHELD: something asked for a password, but the program waiting for it \
                 was {} (not on the list of programs BooCode will authenticate to). The credential \
                 was not supplied. If this is a legitimate tool, the user can allow it with: \
                 boocode sudo policy program --add <name>\n",
                outcome.withheld_from.join(", ")
            ),
        );
    }
    if outcome.redactions > 0 {
        util::append(
            &mut report,
            format_args!(
                "NOTE: {} occurrence(s) of the password were removed from this output. \
                 The command printed it back. That is worth investigating.\n",
                outcome.redactions
            ),
        );
    }
    if outcome.injections > 0 && pty::looks_like_auth_failure(&outcome.output) {
        report.push_str(
            "AUTHENTICATION FAILED: the stored password was rejected. Do not retry: most \
             systems lock the account after a few attempts. Tell the user to run \
             `boocode sudo setup` again.\n",
        );
    }
    if outcome.truncated {
        report.push_str("Output was truncated at the configured limit.\n");
    }
    report
}

fn status() -> Result<String, Error> {
    let cfg = Config::load()?;
    let present = store::load(&cfg.backend, &cfg.account).is_ok_and(|s| s.is_some());

    Ok(format!(
        "credential stored: {}\nkeystore: {}\npolicy mode: {:?}\nreason required: {}\n\
         default timeout: {}s\n{}\n\n{}\n\nThe credential itself is not available \
         through this interface, by design.",
        if present {
            "yes"
        } else {
            "NO, so the user must run `boocode sudo setup`"
        },
        cfg.backend.as_str(),
        cfg.policy.mode,
        cfg.policy.require_reason,
        cfg.policy.default_timeout_secs,
        system_line(Platform::current()),
        cfg.backend.protection_summary(),
    ))
}

/// The line of the status report that says what this system is.
fn system_line(platform: Platform) -> String {
    match platform {
        Platform::Omarchy => format!(
            "omarchy: {}",
            match (omarchy::root(), omarchy::version()) {
                (Some(root), Some(version)) => format!("{version} at {}", root.display()),
                (Some(root), None) => format!("at {}", root.display()),
                (None, _) => "NOT FOUND, so the Omarchy tools will not work here".into(),
            }
        ),
        Platform::Mac => format!(
            "system: macOS\nhomebrew: {}",
            brew::brew().map_or_else(
                || "NOT FOUND, so pkg will not work here".to_string(),
                |path| path.display().to_string()
            )
        ),
    }
}

fn revoke(args: &Value) -> Result<String, Error> {
    let reason = args
        .get("reason")
        .and_then(Value::as_str)
        .unwrap_or("no reason given");
    let cfg = Config::load()?;
    let notes = store::purge_everywhere(&cfg.account);
    audit::event("revoked", reason);

    Ok(format!(
        "Credential destroyed ({}).\n\nTell the user, in your next message, that they should \
         now change the password itself (deleting our copy does not undo the exposure) and \
         then run `boocode sudo setup` to store the new one.",
        notes.join("; ")
    ))
}

fn audit_tool(args: &Value) -> Result<String, Error> {
    let limit = count(args, "limit", 20, (1, 200));
    let lines = audit::tail(limit);
    if lines.is_empty() {
        return Ok("No privileged actions have been recorded yet.".into());
    }
    // Entries written before the scrubber was wired into every path, or by an
    // older version, could still contain the credential. Redact on the way out
    // as well as on the way in: this text goes straight to the model.
    let joined = lines.join("\n");
    let cfg = Config::load()?;
    let Ok(secret) = store::load_configured(&cfg) else {
        return Ok(joined);
    };
    let (clean, _) = Scrubber::new(&secret).scrub(joined.as_bytes())?;
    Ok(String::from_utf8_lossy(&clean).into_owned())
}

fn session_id() -> Option<String> {
    std::env::var("CLAUDE_CODE_SESSION_ID").ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A client that asks its person itself.
    fn anyone() -> Caller<'static> {
        Caller::asks_itself(&Value::Null)
    }

    #[test]
    fn what_the_person_turns_down_never_runs_and_is_in_the_log() {
        crate::testing::sandbox(|home| {
            home.store_credential("a-good-password");
            let mark = home.path().join("ran");
            let asked = std::cell::RefCell::new(Vec::new());
            let caller = Caller {
                session: None,
                approve: &|command, reason| {
                    asked
                        .borrow_mut()
                        .push((command.to_string(), reason.map(str::to_string)));
                    Err("The person said no.".into())
                },
                rejected: &|| {},
            };
            let command = format!("touch {}", mark.display());
            let out = call_tool(
                &json!({ "name": "run_with_password", "arguments":
                    { "command": command, "reason": "testing a refusal" } }),
                &caller,
            );
            assert_eq!(out["isError"], true);
            assert_eq!(out["content"][0]["text"], "The person said no.");
            assert_eq!(
                *asked.borrow(),
                [(command, Some("testing a refusal".to_string()))]
            );
            assert!(!mark.exists());
            assert!(audit::tail(5).join("").contains("The person said no."));
        });
    }

    #[test]
    fn unknown_tool_is_a_tool_error_not_a_protocol_error() {
        let out = call_tool(&json!({ "name": "nope", "arguments": {} }), &anyone());
        assert_eq!(out["isError"], true);
        assert!(out["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("no such tool"));
    }

    #[test]
    fn argument_lists_must_be_lists_of_strings() {
        assert!(words(&json!({ "args": ["pkg", "add", "jq"] }), "args").is_ok());
        assert!(words(&json!({ "args": "pkg add jq" }), "args").is_err());
        assert!(words(&json!({ "args": ["pkg", 3] }), "args").is_err());
        assert!(words(&json!({ "args": [] }), "args").is_err());
        assert!(words(&json!({}), "args").is_err());
        assert!(words(&json!({ "args": ["a\u{0}b"] }), "args").is_err());
    }

    #[test]
    fn an_omarchy_command_line_keeps_each_word_one_word() {
        let line = omarchy_line(
            "/usr/share/omarchy/bin/omarchy",
            &["theme".into(), "set".into(), "Tokyo Night; reboot".into()],
        );
        assert_eq!(
            line,
            "/usr/share/omarchy/bin/omarchy theme set 'Tokyo Night; reboot'"
        );
        // and through a shell it is still three arguments
        let script = format!(
            "set -- {}; printf '%s|' \"$@\"",
            &line["/usr/share/omarchy/bin/omarchy ".len()..]
        );
        let out = util::run_capture("/bin/sh", &["-c", &script], None).unwrap();
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            "theme|set|Tokyo Night; reboot|"
        );
    }

    #[test]
    fn package_tool_refuses_what_is_not_a_package_name_before_anything_runs() {
        for bad in [
            json!({ "action": "add", "packages": ["--overwrite=*"], "reason": "testing refusal" }),
            json!({ "action": "add", "packages": ["jq; reboot"], "reason": "testing refusal" }),
            json!({ "action": "add", "packages": ["-Syu"], "reason": "testing refusal" }),
            json!({ "action": "add", "packages": ["/tmp/evil.pkg.tar.zst"], "reason": "testing refusal" }),
        ] {
            let message = pkg(&bad, &anyone()).unwrap_err().to_string();
            assert!(message.contains("not a package name"), "{message}");
        }
        let message = pkg(
            &json!({ "action": "upgrade", "packages": ["jq"], "reason": "testing refusal" }),
            &anyone(),
        )
        .unwrap_err()
        .to_string();
        assert!(message.contains("\"add\" or \"remove\""), "{message}");

        let message = pkg(
            &json!({ "action": "remove", "packages": ["jq", "limine"], "reason": "testing refusal" }),
            &anyone(),
        )
        .unwrap_err()
        .to_string();
        assert!(message.contains("boot loader"), "{message}");
    }

    #[test]
    fn root_file_refuses_by_path_before_anything_is_staged() {
        let refused = match Platform::current() {
            Platform::Omarchy => [
                ("/etc/shadow", "account database"),
                ("/usr/share/omarchy/bin/omarchy", "next update"),
                ("etc/relative", "absolute"),
                ("/etc/sudoers.d/has.dot", "dot"),
            ],
            Platform::Mac => [
                ("/etc/master.passwd", "account database"),
                ("/System/Library/x.plist", "System Integrity Protection"),
                ("etc/relative", "absolute"),
                ("/etc/sudoers.d/has.dot", "dot"),
            ],
        };
        for (path, expect) in refused {
            let message = root_file(
                &json!({ "path": path, "content": "x", "reason": "testing refusal" }),
                &anyone(),
            )
            .unwrap_err()
            .to_string();
            assert!(message.contains(expect), "{path}: {message}");
        }
    }

    #[test]
    fn as_root_discards_cached_authentication_and_keeps_the_script_whole() {
        let line = as_root("echo 'a b' && id");
        assert!(line.starts_with("sudo -k -- /bin/sh -c "));
        assert!(line.ends_with(r"'echo '\''a b'\'' && id'"), "{line}");
    }

    #[test]
    fn the_omarchy_tools_can_be_allowed_in_strict_mode() {
        let policy = crate::policy::Policy {
            mode: crate::policy::Mode::Strict,
            allow: vec!["omarchy".into(), "root_file".into()],
            ..Default::default()
        };
        let reason = Some("testing strict mode");
        for shown in [
            omarchy_line("omarchy", &["pkg".into(), "add".into(), "jq".into()]),
            "root_file /etc/udev/rules.d/61-igpu.rules 240 bytes sha256 0123456789ab".to_string(),
        ] {
            assert!(
                matches!(policy.evaluate(&shown, reason), Decision::Allow),
                "{shown}"
            );
        }
        // and nothing else rides in on them
        assert!(matches!(
            policy.evaluate("pacman -Syu", reason),
            Decision::Refuse(_)
        ));
        assert!(matches!(
            policy.evaluate("omarchy update; reboot", reason),
            Decision::Refuse(_)
        ));
    }

    fn outcome(output: &str) -> pty::Outcome {
        pty::Outcome {
            exit_code: 0,
            output: output.to_string(),
            timed_out: false,
            truncated: false,
            injections: 0,
            redactions: 0,
            signal: None,
            withheld_from: Vec::new(),
        }
    }

    #[test]
    fn a_plain_result_is_the_exit_code_the_time_and_the_output() {
        let took = Duration::from_millis(1234);
        assert_eq!(
            render(&outcome("hello\r\n"), took),
            "exit_code: 0  (1.2s)\n\n--- output (stdout and stderr, combined) ---\nhello\r\n"
        );
        // Output that does not end its last line has it ended for it.
        assert_eq!(
            render(&outcome("no newline"), took),
            "exit_code: 0  (1.2s)\n\n--- output (stdout and stderr, combined) ---\nno newline\n"
        );
        assert_eq!(
            render(&outcome(" \r\n"), took),
            "exit_code: 0  (1.2s)\n\n--- output (stdout and stderr, combined) ---\n(no output)\n"
        );
    }

    #[test]
    fn everything_that_went_wrong_is_said_above_the_output_in_a_fixed_order() {
        let result = pty::Outcome {
            exit_code: 137,
            output: "Sorry, try again.\n".into(),
            timed_out: true,
            truncated: true,
            injections: 2,
            redactions: 3,
            signal: Some("SIGKILL".into()),
            withheld_from: vec!["sh".into(), "python3".into()],
        };
        assert_eq!(
            render(&result, Duration::from_secs(120)),
            "exit_code: 137  (120.0s, password supplied 2x)\n\
             TIMED OUT: the command was killed. It may have been waiting for input BooCode \
             could not answer.\n\
             terminated by signal SIGKILL\n\
             PASSWORD WITHHELD: something asked for a password, but the program waiting for \
             it was sh, python3 (not on the list of programs BooCode will authenticate to). \
             The credential was not supplied. If this is a legitimate tool, the user can allow \
             it with: boocode sudo policy program --add <name>\n\
             NOTE: 3 occurrence(s) of the password were removed from this output. The command \
             printed it back. That is worth investigating.\n\
             AUTHENTICATION FAILED: the stored password was rejected. Do not retry: most \
             systems lock the account after a few attempts. Tell the user to run `boocode sudo \
             setup` again.\n\
             Output was truncated at the configured limit.\n\
             \n--- output (stdout and stderr, combined) ---\nSorry, try again.\n"
        );
    }

    #[test]
    fn a_rejection_in_the_output_only_counts_when_a_password_was_typed() {
        let mut result = outcome("su: Authentication failure\n");
        assert!(!render(&result, Duration::ZERO).contains("AUTHENTICATION FAILED"));
        result.injections = 1;
        assert!(render(&result, Duration::ZERO).contains("AUTHENTICATION FAILED"));
    }

    #[test]
    fn counts_from_a_request_are_held_within_their_limits() {
        assert_eq!(max_prompts(&json!({})), 1);
        assert_eq!(max_prompts(&json!({ "max_prompts": 2 })), 2);
        assert_eq!(max_prompts(&json!({ "max_prompts": 99 })), 3);
        assert_eq!(max_prompts(&json!({ "max_prompts": 0 })), 1);
        assert_eq!(max_prompts(&json!({ "max_prompts": -4 })), 1);
        assert_eq!(max_prompts(&json!({ "max_prompts": "three" })), 1);
        assert_eq!(count(&json!({ "limit": 500 }), "limit", 30, (1, 100)), 100);
        assert_eq!(count(&json!({}), "limit", 30, (1, 100)), 30);
        assert_eq!(
            count(&json!({ "limit": u64::MAX }), "limit", 20, (1, 200)),
            200
        );
    }

    #[test]
    fn a_list_argument_that_is_wrong_is_refused_in_words_that_name_it() {
        let said = |args: Value| words(&args, "packages").unwrap_err().to_string();
        assert_eq!(
            said(json!({})),
            "`packages` is required: an array of strings"
        );
        assert_eq!(
            said(json!({ "packages": ["jq", 3] })),
            "every element of `packages` must be a string"
        );
        assert_eq!(
            said(json!({ "packages": ["a\u{0}b"] })),
            "an element of `packages` is not usable as an argument"
        );
        assert_eq!(
            said(json!({ "packages": ["x".repeat(4097)] })),
            "an element of `packages` is not usable as an argument"
        );
        assert_eq!(said(json!({ "packages": [] })), "`packages` is empty");
    }

    #[test]
    fn what_a_call_leaves_in_the_audit_log_says_how_it_ended() {
        let job = Job {
            event: "sudo_run",
            shown: "systemctl restart bluetooth",
            exec: "sudo -k -- /bin/sh -c 'systemctl restart bluetooth'",
            reason: Some("so the battery setting takes effect"),
            cwd: None,
            prompt_pattern: None,
            max_prompts: 1,
            timeout_secs: None,
        };
        let mut ran = outcome("");
        ran.injections = 1;
        let entry = outcome_entry(&job, &ran, Some("toolu_1".into()));
        assert_eq!(entry.event, "sudo_run");
        assert_eq!(
            entry.command.as_deref(),
            Some("systemctl restart bluetooth")
        );
        assert_eq!(
            entry.reason.as_deref(),
            Some("so the battery setting takes effect")
        );
        assert_eq!(entry.exit_code, Some(0));
        assert_eq!(entry.outcome.as_deref(), Some("ok"));
        assert!(entry.credential_used);
        assert_eq!(entry.session.as_deref(), Some("toolu_1"));

        ran.exit_code = 3;
        assert_eq!(
            outcome_entry(&job, &ran, None).outcome.as_deref(),
            Some("exit 3")
        );
        ran.timed_out = true;
        assert_eq!(
            outcome_entry(&job, &ran, None).outcome.as_deref(),
            Some("timed out")
        );

        let refused = refusal_entry(&job, "empty command");
        assert_eq!(refused.event, "refused");
        assert_eq!(refused.outcome.as_deref(), Some("empty command"));
        assert_eq!(refused.exit_code, None);
        assert!(!refused.credential_used);
    }

    #[test]
    fn the_tools_that_take_arguments_say_which_one_is_missing() {
        let said = |name: &str, arguments: Value| {
            let out = call_tool(&json!({ "name": name, "arguments": arguments }), &anyone());
            assert_eq!(out["isError"], true, "{name}");
            out["content"][0]["text"].as_str().unwrap().to_string()
        };
        assert_eq!(said("sudo_run", json!({})), "`command` is required");
        assert_eq!(
            said("run_with_password", json!({})),
            "`command` is required"
        );
        if Platform::current().has_omarchy_tools() {
            assert_eq!(
                said("omarchy_run", json!({})),
                "`args` is required: an array of strings"
            );
            assert_eq!(
                said("omarchy_run", json!({ "args": ["omarchy"] })),
                "`args` names no command: give the words after `omarchy`"
            );
        } else {
            assert_eq!(said("omarchy_run", json!({})), "no such tool: omarchy_run");
        }
        assert_eq!(
            said("pkg", json!({ "packages": ["jq"] })),
            "`action` is required: \"add\" or \"remove\""
        );
        assert_eq!(said("root_file", json!({})), "`path` is required");
        assert_eq!(
            said("root_file", json!({ "path": "/etc/x" })),
            "`content` is required"
        );
        let too_many: Vec<String> = (0..51).map(|n| format!("pkg{n}")).collect();
        assert_eq!(
            said("pkg", json!({ "action": "add", "packages": too_many })),
            "that is more than 50 packages; split it into separate calls"
        );
        assert_eq!(
            said("pkg", json!({ "action": "add", "packages": ["-Syu"] })),
            "\"-Syu\" is not a package name. Give names only: no versions, options, groups \
             or paths."
        );
        // What the system stands on is Omarchy's list; Homebrew has no sudo.
        if Platform::current().has_omarchy_tools() {
            assert_eq!(
                said("pkg", json!({ "action": "remove", "packages": ["sudo"] })),
                "sudo is not removed by this tool: it is the way to root. If the user really \
                 wants it gone, say what that will break and let them decide; it would be a \
                 deliberate `pacman -R` through sudo_run, not a step on the way to something \
                 else."
            );
        }
        assert_eq!(
            said("pkg", json!({ "action": "upgrade", "packages": ["jq"] })),
            "`action` must be \"add\" or \"remove\", not \"upgrade\""
        );
    }
}
