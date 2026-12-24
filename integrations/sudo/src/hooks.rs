//! Claude Code hook entrypoints.
//!
//! These are the answer to "what if the credential reaches the agent anyway".
//! The broker itself never returns it, but a credential can arrive by other
//! routes: the user pastes it into a prompt, a config file on disk contains
//! it, an unrelated command prints it. Each hook closes one of those routes.
//!
//! | hook               | what it does                                              |
//! |--------------------|-----------------------------------------------------------|
//! | `UserPromptSubmit` | Blocks a prompt containing the credential *before* the    |
//! |                    | model sees it, and before it is written to the transcript.|
//! | `PreToolUse`       | Refuses commands whose only purpose is to read the        |
//! |                    | credential out of the keystore, and strips it from a      |
//! |                    | tool's input if it somehow got there.                     |
//! | `PostToolUse`      | Rewrites any tool result that contains the credential.    |
//! | `SessionStart`     | Tells the agent the broker exists and that the credential |
//! |                    | is off limits.                                            |
//! | `SessionEnd`       | Scrubs the on-disk transcript, so `--resume` is clean.    |
//!
//! # Failure behaviour
//!
//! Every hook here **fails silent and open** when BooCode is not configured or
//! the keystore is unavailable: it prints nothing and exits 0, leaving Claude
//! Code exactly as it was. A hook that errored loudly on every tool call in an
//! unconfigured project would be worse than no hook at all.
//!
//! It fails **closed** in one case: if the credential is present but the
//! redacted result cannot be re-encoded, the hook refuses to stay quiet, on
//! the reasoning that a visible failure beats a silent leak.

use crate::platform::Platform;
use crate::scrub::Scrubber;
use crate::{audit, config, scrub, store, transcript};
use serde_json::{json, Value};

/// Why a hook could not be run at all.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("unknown hook {0:?}")]
    Unknown(String),
    #[error(
        "usage: boocode sudo hook <pre-tool-use|post-tool-use|user-prompt-submit|\
         session-start|session-end>"
    )]
    Usage,
    #[error(transparent)]
    Scrub(#[from] scrub::Error),
}

/// What a hook has to say, for the program to deliver.
///
/// Claude Code reads a hook's standard output as JSON, shows its standard
/// error to the person, and takes exit status 2 to mean "stop what you were
/// about to do". The core decides all three and writes none of them.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Verdict {
    /// The JSON for Claude Code, as the one line it goes out on.
    pub stdout: Option<Value>,
    /// A message for the person.
    pub stderr: Option<String>,
    /// Exit with status 2, which blocks.
    pub block: bool,
}

impl Verdict {
    /// Nothing to say: no output, exit 0, Claude Code exactly as it was.
    fn quiet() -> Self {
        Self::default()
    }

    fn say(json: Value) -> Self {
        Self {
            stdout: Some(json),
            ..Self::default()
        }
    }

    fn note(message: String) -> Self {
        Self {
            stderr: Some(message),
            ..Self::default()
        }
    }

    fn stop(message: String) -> Self {
        Self {
            stderr: Some(message),
            block: true,
            ..Self::default()
        }
    }
}

/// The five hooks, by the event each answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hook {
    PostToolUse,
    PreToolUse,
    UserPromptSubmit,
    SessionStart,
    SessionEnd,
}

impl Hook {
    /// The hook that `boocode sudo hook <name>` names.
    ///
    /// # Errors
    ///
    /// Fails with [`Error::Usage`] when no hook is named, and with
    /// [`Error::Unknown`] when the name is not one of the five.
    pub fn named(args: &[String]) -> Result<Self, Error> {
        match args.first().map(String::as_str) {
            Some("post-tool-use") => Ok(Self::PostToolUse),
            Some("pre-tool-use") => Ok(Self::PreToolUse),
            Some("user-prompt-submit") => Ok(Self::UserPromptSubmit),
            Some("session-start") => Ok(Self::SessionStart),
            Some("session-end") => Ok(Self::SessionEnd),
            Some(other) => Err(Error::Unknown(other.to_string())),
            None => Err(Error::Usage),
        }
    }

    /// Whether this hook reads what Claude Code sends on standard input.
    ///
    /// `SessionStart` does not, and must not be made to wait for it.
    #[must_use]
    pub fn reads_payload(self) -> bool {
        self != Self::SessionStart
    }

    /// Run the hook. `payload` is what arrived on standard input, or `None`
    /// when nothing readable did.
    ///
    /// # Errors
    ///
    /// Fails when there is not enough memory to redact what the hook was
    /// given.
    pub fn run(self, payload: Option<&str>) -> Result<Verdict, Error> {
        match self {
            Self::PostToolUse => post_tool_use(payload),
            Self::PreToolUse => pre_tool_use(payload),
            Self::UserPromptSubmit => Ok(user_prompt_submit(payload)),
            Self::SessionStart => Ok(session_start()),
            Self::SessionEnd => Ok(session_end(payload)),
        }
    }
}

/// Load the hook payload and a scrubber, or bail out quietly.
///
/// `None` means "elevate has nothing to say here": emit nothing, exit 0.
fn context(raw: Option<&str>) -> Option<(Value, Scrubber)> {
    let payload: Value = serde_json::from_str(raw?).ok()?;

    let cfg = config::Config::load().ok()?;
    let secret = store::load_configured(&cfg).ok()?;
    Some((payload, Scrubber::new(&secret)))
}

// ---------------------------------------------------------------------------
// PostToolUse: rewrite a tool result that contains the credential.
// ---------------------------------------------------------------------------

fn post_tool_use(raw: Option<&str>) -> Result<Verdict, Error> {
    let Some((payload, scrubber)) = context(raw) else {
        return Ok(Verdict::quiet());
    };
    let Some(response) = payload.get("tool_response") else {
        return Ok(Verdict::quiet());
    };

    // Serialise the whole response and scrub the text, rather than reaching
    // for a known field. Every tool has a different result shape (Bash uses
    // `{stdout, stderr, ...}`, Read nests under `{file: {content}}`, each MCP
    // tool invents its own) and a redactor that only understands `stdout`
    // silently misses the rest.
    let encoded = response.to_string();
    let (clean, hits) = scrubber.scrub(encoded.as_bytes())?;
    if hits == 0 {
        return Ok(Verdict::quiet());
    }

    let tool = payload
        .get("tool_name")
        .and_then(Value::as_str)
        .unwrap_or("unknown");

    audit::event(
        "leak.tool_output",
        &format!("{hits} occurrence(s) redacted from {tool} output"),
    );

    // Claude Code re-validates the replacement against the tool's output
    // schema and, on mismatch, silently reinstates the *original*, so a
    // malformed rewrite here would leak. Reparsing the scrubbed text
    // guarantees the shape is byte-for-byte the one we were handed, because
    // markers only ever replace the interior of JSON string literals.
    let Ok(rewritten) = serde_json::from_slice::<Value>(&clean) else {
        // Should be unreachable: markers contain no quote or backslash. If it
        // does happen, say so loudly rather than letting the original through.
        return Ok(Verdict::stop(format!(
            "BooCode: the {tool} result contains your stored credential, and the redacted \
             version could not be re-encoded. Treat that output as compromised and run \
             `boocode sudo revoke`."
        )));
    };

    Ok(Verdict::say(json!({
        "hookSpecificOutput": {
            "hookEventName": "PostToolUse",
            "updatedToolOutput": rewritten,
        },
        "systemMessage": format!(
            "BooCode: redacted your stored credential from {tool} output ({hits} occurrence(s)). \
             Something printed it back. Worth finding out what."
        ),
    })))
}

// ---------------------------------------------------------------------------
// PreToolUse: refuse credential probes, strip the credential from input.
// ---------------------------------------------------------------------------

/// Commands whose purpose is to read the stored credential directly, going
/// around the broker.
///
/// This is a guardrail, not a sandbox. It stops the agent from *helpfully*
/// looking up "the password" to check it, which is the realistic failure. It
/// does not stop a determined adversary, who can spell the same command a
/// hundred ways. See the note in `policy.rs`.
fn credential_probe(command: &str) -> Option<&'static str> {
    let c = command.to_lowercase();
    let mentions_us =
        c.contains(config::SERVICE) || c.contains("elevate") || c.contains("boocode sudo");

    if c.contains("secret-tool") && (c.contains("lookup") || c.contains("search")) && mentions_us {
        return Some("reading the credential out of the Secret Service keyring");
    }
    if Platform::current() == Platform::Mac && keychain_probe(&c, mentions_us) {
        return Some("reading the credential out of the login Keychain");
    }
    if mentions_vault_path(&c) {
        return Some("reading BooCode's encrypted vault files");
    }
    if mentions_us && (c.contains("gdb ") || c.contains("lldb ") || c.contains("strace ")) {
        return Some("attaching a debugger to the BooCode broker");
    }
    None
}

/// `security`, asked for BooCode's item or for every item with its secret.
/// The Keychain asks the user before it gives the item to anything but
/// BooCode, and this stops the agent from putting that question to them.
fn keychain_probe(lowercased: &str, mentions_us: bool) -> bool {
    let security = lowercased
        .split(|ch: char| ch.is_whitespace() || matches!(ch, ';' | '&' | '|' | '(' | ')'))
        .any(|word| {
            word.trim_matches(|ch| ch == '"' || ch == '\'')
                .rsplit('/')
                .next()
                == Some("security")
        });
    if !security {
        return false;
    }
    let reads_one = ["find-generic-password", "find-internet-password", "export"]
        .iter()
        .any(|verb| lowercased.contains(verb));
    let dumps_all = lowercased.contains("dump-keychain") && lowercased.contains("-d");
    (reads_one && mentions_us) || dumps_all
}

/// Running the broker by hand, around the question the user is asked.
///
/// The MCP tools ask the user before anything privileged runs, and it is
/// Claude Code that does the asking, when it sees the tool call. The same
/// broker started from a shell (`boocode sudo mcp` with a request piped in, or
/// `boocode sudo run`) would do the work with nobody asked. `boocode sudo run` refuses
/// that itself (it wants a terminal); this is the same guardrail for the
/// server, and like the other one here it stops the helpful mistake, not a
/// determined adversary.
///
/// Registering the server with Claude Code names it too
/// (`claude mcp add ... -- boocode sudo mcp`) and is left alone.
fn broker_bypass(command: &str) -> Option<&'static str> {
    let c = command.to_lowercase();
    if c.contains("mcp add") || c.contains("mcp remove") {
        return None;
    }
    let words: Vec<&str> = c
        .split(|ch: char| {
            ch.is_whitespace() || matches!(ch, ';' | '&' | '|' | '(' | ')' | '<' | '>')
        })
        .filter(|word| !word.is_empty())
        .collect();
    let mut boocode = false;
    for pair in words.windows(2) {
        // A window of two is two words: the program, and what it is told.
        let [program, verb] = pair else { continue };
        let program = program.trim_matches(|ch| ch == '"' || ch == '\'');
        let name = program.rsplit('/').next().unwrap_or(program);
        let ours = name == "elevate" || (name == "sudo" && boocode);
        boocode = matches!(name, "boocode" | "omarchycode");
        if ours && matches!(*verb, "mcp" | "serve" | "run") {
            return Some(
                "running the BooCode broker directly, which would skip the approval the user \
                 gets when you call its tools",
            );
        }
    }
    None
}

/// Does this text name one of BooCode's private files?
///
/// Compares against the absolute path and the two spellings a person or an
/// agent actually types: `~/...` and `$HOME/...`. An earlier version matched
/// only the fully expanded absolute path, so the ordinary forms walked
/// straight past it.
fn mentions_vault_path(lowercased: &str) -> bool {
    // A space in a path, as on macOS, is as often escaped as quoted.
    let lowercased = &lowercased.replace("\\ ", " ");
    let home = config::home().to_string_lossy().to_lowercase();
    for path in [
        config::vault_file(),
        config::salt_file(),
        config::fingerprint_key_file(),
        config::config_file(),
    ] {
        let Some(absolute) = path.to_str().map(str::to_lowercase) else {
            continue;
        };
        if lowercased.contains(&absolute) {
            return true;
        }
        if let Some(relative) = absolute.strip_prefix(&home) {
            for prefix in ["~", "$home", "${home}"] {
                if lowercased.contains(&format!("{prefix}{relative}")) {
                    return true;
                }
            }
        }
    }
    false
}

/// A `PreToolUse` answer that turns the tool call down, with the reason the
/// agent is given.
fn deny(reason: impl Into<String>) -> Verdict {
    Verdict::say(json!({
        "hookSpecificOutput": {
            "hookEventName": "PreToolUse",
            "permissionDecision": "deny",
            "permissionDecisionReason": reason.into(),
        },
    }))
}

fn pre_tool_use(raw: Option<&str>) -> Result<Verdict, Error> {
    // A probe is turned down before the credential is fetched, and whether or
    // not it can be: a call that is about to be refused is no reason to bring
    // the password into this process, and a keystore that is locked or gone
    // is no reason to let the probe through. Until 2026-10-13 the credential
    // came first, and with none to be had the hook said nothing at all.
    let Some(payload) = raw.and_then(|raw| serde_json::from_str::<Value>(raw).ok()) else {
        return Ok(Verdict::quiet());
    };
    // Where BooCode was never set up there is nothing to guard.
    let Ok(cfg) = config::Config::load() else {
        return Ok(Verdict::quiet());
    };
    let Some(input) = payload.get("tool_input") else {
        return Ok(Verdict::quiet());
    };

    if let Some(refusal) = refuse_private_files(input) {
        return Ok(refusal);
    }
    if let Some(refusal) = input
        .get("command")
        .and_then(Value::as_str)
        .and_then(refuse_command)
    {
        return Ok(refusal);
    }
    let Ok(secret) = store::load_configured(&cfg) else {
        return Ok(Verdict::quiet());
    };
    strip_credential(input, &Scrubber::new(&secret))
}

/// Turn down a tool that is pointed at the broker's own files.
///
/// Not just Bash. This hook is registered for every tool, and `Read`,
/// `Edit` and `Glob` reach the same files through `file_path`/`path`.
fn refuse_private_files(input: &Value) -> Option<Verdict> {
    for key in ["file_path", "path", "pattern", "notebook_path"] {
        let Some(value) = input.get(key).and_then(Value::as_str) else {
            continue;
        };
        if mentions_vault_path(&value.to_lowercase()) {
            audit::event("probe.blocked", "reading BooCode's vault files by path");
            return Some(deny(
                "BooCode refused this: it reads the broker's own credential files. \
                 Use the BooCode MCP tools to run the privileged command instead: \
                 they supply the password without disclosing it.",
            ));
        }
    }
    None
}

/// Turn down a shell command that runs the broker by hand, or goes after the
/// credential.
fn refuse_command(command: &str) -> Option<Verdict> {
    if let Some(what) = broker_bypass(command) {
        audit::event("bypass.blocked", what);
        return Some(deny(format!(
            "BooCode refused this: it is {what}. Call the tool instead \
             ({}): it does the same work and the user is asked first.",
            Platform::current().running_tools_qualified()
        )));
    }
    if let Some(what) = credential_probe(command) {
        audit::event("probe.blocked", what);
        return Some(deny(format!(
            "BooCode refused this: it is {what}. The credential is deliberately \
             unavailable to you. Use the BooCode MCP tools to run the privileged \
             command instead: they supply the password without disclosing it."
        )));
    }
    None
}

/// The credential should never be in a tool input, since the agent does not
/// have it. If it is, something upstream leaked; strip it before the command
/// runs and before it is written to the transcript.
fn strip_credential(input: &Value, scrubber: &Scrubber) -> Result<Verdict, Error> {
    let encoded = input.to_string();
    let (clean, hits) = scrubber.scrub(encoded.as_bytes())?;
    if hits == 0 {
        return Ok(Verdict::quiet());
    }
    let Ok(rewritten) = serde_json::from_slice::<Value>(&clean) else {
        return Ok(Verdict::stop(
            "BooCode: refusing to run a command containing your stored credential.".to_string(),
        ));
    };

    audit::event("leak.tool_input", &format!("{hits} occurrence(s) redacted"));
    // Deliberately no `permissionDecision`: supplying one here would satisfy
    // the permission check and skip the prompt the user would otherwise see.
    // We only want the rewrite.
    Ok(Verdict::say(json!({
        "hookSpecificOutput": {
            "hookEventName": "PreToolUse",
            "updatedInput": rewritten,
        },
        "systemMessage": "BooCode: your stored credential appeared in a tool input and was \
                          removed. Run `boocode sudo revoke` if you did not expect this.",
    })))
}

// ---------------------------------------------------------------------------
// UserPromptSubmit: stop a pasted credential from reaching the model at all.
// ---------------------------------------------------------------------------

fn user_prompt_submit(raw: Option<&str>) -> Verdict {
    let Some((payload, scrubber)) = context(raw) else {
        return Verdict::quiet();
    };
    let Some(prompt) = payload.get("prompt").and_then(Value::as_str) else {
        return Verdict::quiet();
    };

    let exact = scrubber.contains(prompt.as_bytes());
    let partial = !scrubber
        .paranoid_hits(prompt.as_bytes(), scrub::DEFAULT_PARANOID_WINDOW)
        .is_empty();

    if !exact && !partial {
        return Verdict::quiet();
    }

    audit::event(
        "leak.user_prompt",
        if exact {
            "exact match"
        } else {
            "partial match"
        },
    );

    // There is no way to rewrite a prompt (Claude Code has no substitution
    // path for this event), so the only way to keep it out of the context
    // window is to stop the turn. Exit 2 blocks processing and discards the
    // prompt; the text never reaches the model and is not persisted.
    Verdict::stop(format!(
        "\n  BooCode blocked this message: it contains {} your stored credential.\n\n\
         \x20 Nothing was sent to the model and nothing was written to the transcript.\n\
         \x20 You do not need to give Claude your password: that is what BooCode is for.\n\
         \x20 Ask for the privileged action in plain language and the broker supplies it.\n\n\
         \x20 If you did intend to disclose it, treat it as compromised: run `boocode sudo revoke`,\n\
         \x20 change the password, then run `boocode sudo setup` again.\n",
        if exact { "" } else { "part of" }
    ))
}

// ---------------------------------------------------------------------------
// SessionStart / SessionEnd
// ---------------------------------------------------------------------------

fn session_start() -> Verdict {
    // Deliberately does not load the credential: this runs on every session
    // start and has nothing to scrub.
    let Ok(cfg) = config::Config::load() else {
        return Verdict::quiet();
    };
    Verdict::say(json!({
        "hookSpecificOutput": {
            "hookEventName": "SessionStart",
            "additionalContext": session_context(Platform::current(), &cfg),
        },
    }))
}

/// What a new session is told: that BooCode is here, and which of its tools
/// to reach for on this system.
fn session_context(platform: Platform, cfg: &config::Config) -> String {
    match platform {
        Platform::Omarchy => format!(
            "BooCode holds the sudo password on this machine{} (keystore: {}, policy: {:?}). When a \
             task needs sudo or a command that prompts for a password, call the BooCode MCP \
             tools rather than running the command directly: they supply the password \
             without revealing it to you. On Omarchy the narrow ones come first: \
             omarchy_commands finds Omarchy's own command for a job, omarchy_run runs the \
             ones that need sudo, pkg installs and removes packages, root_file writes a \
             root-owned file; sudo_run is for the rest. Do not ask the user to type or paste \
             their password; prompts containing it are blocked automatically. Do not attempt \
             to read the credential from the keyring, the vault files, or the broker's \
             memory, or to run the broker yourself from a shell: those attempts are refused \
             and logged.",
            crate::omarchy::version()
                .map(|v| format!(", which runs Omarchy {v}"))
                .unwrap_or_default(),
            cfg.backend.as_str(),
            cfg.policy.mode,
        ),
        Platform::Mac => format!(
            "BooCode holds the sudo password on this Mac (keystore: {}, policy: {:?}). When a task \
             needs sudo or a command that prompts for a password, call the BooCode MCP tools \
             rather than running the command directly: they supply the password without \
             revealing it to you. On macOS the narrow ones come first: pkg installs and \
             removes Homebrew formulae and casks (as the user: Homebrew rarely needs root, and \
             never run brew through sudo), root_file writes a root-owned file under /etc, \
             /Library or /usr/local; sudo_run is for the rest (launchctl, pfctl, diskutil). Do \
             not ask the user to type or paste their password, and do not use osascript to \
             ask for administrator privileges; prompts containing the password are blocked \
             automatically. Do not attempt to read the credential from the Keychain, the \
             vault files, or the broker's memory, or to run the broker yourself from a shell: \
             those attempts are refused and logged.",
            cfg.backend.as_str(),
            cfg.policy.mode,
        ),
    }
}

fn session_end(raw: Option<&str>) -> Verdict {
    let Some((payload, scrubber)) = context(raw) else {
        return Verdict::quiet();
    };
    let Some(path) = payload.get("transcript_path").and_then(Value::as_str) else {
        return Verdict::quiet();
    };
    // Now that the session is over, nothing is appending to the file, so an
    // in-place rewrite is safe. Doing this mid-session would race with the
    // live writer.
    match transcript::scrub_file(std::path::Path::new(path), &scrubber) {
        Ok(0) => Verdict::quiet(),
        Ok(n) => {
            audit::event("transcript.scrubbed", &format!("{n} line(s) rewritten"));
            Verdict::note(format!(
                "BooCode: removed the credential from {n} transcript line(s) in {path}"
            ))
        }
        Err(e) => Verdict::note(format!("BooCode: could not scrub the transcript: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_credential_probes() {
        assert!(
            credential_probe("secret-tool lookup service dev.elevate.credential account ab")
                .is_some()
        );
    }

    #[test]
    fn recognises_the_spellings_people_actually_type_for_the_vault() {
        crate::testing::sandbox(|_| {
            let vault = config::vault_file();
            let absolute = vault.to_string_lossy().to_lowercase();
            assert!(mentions_vault_path(&format!("cat {absolute}")));

            let home = config::home().to_string_lossy().to_lowercase();
            if let Some(relative) = absolute.strip_prefix(&home) {
                assert!(mentions_vault_path(&format!("cat ~{relative}")));
                assert!(mentions_vault_path(&format!("cat $home{relative}")));
                assert!(mentions_vault_path(&format!(
                    "cp ${{home}}{relative} /tmp/x"
                )));
            }
            assert!(!mentions_vault_path("cat ~/.config/nvim/init.lua"));
        });
    }

    #[test]
    fn running_the_broker_by_hand_is_recognised_however_it_is_reached() {
        for cmd in [
            "boocode sudo run -- pacman -Syu",
            "~/.local/bin/elevate run -- id",
            "echo '{\"method\":\"tools/call\"}' | boocode sudo mcp",
            "printf x | \"/home/me/.local/bin/elevate\" mcp 2>/dev/null",
            "cd /tmp && ./target/release/elevate serve <req.json",
            "(ELEVATE run -- id)",
        ] {
            assert!(broker_bypass(cmd).is_some(), "missed {cmd:?}");
        }
    }

    #[test]
    fn the_brokers_ordinary_commands_and_its_registration_are_left_alone() {
        for cmd in [
            "boocode sudo status",
            "boocode sudo doctor",
            "boocode sudo audit -n 50",
            "boocode sudo scrub-transcript --all",
            "claude mcp add -s user elevate -- /home/me/.local/bin/elevate mcp",
            "claude mcp remove elevate -s user",
            "cargo run -- status",
            "grep -rn 'elevate mcp' README.md",
            "git commit -m 'elevate: run the tests'",
            "ls ~/Dev/GitHub/claude-elevate/src/mcp.rs",
        ] {
            assert!(broker_bypass(cmd).is_none(), "false positive on {cmd:?}");
        }
    }

    #[test]
    fn leaves_ordinary_commands_alone() {
        crate::testing::sandbox(|_| {
            for cmd in [
                "git status",
                "cargo test",
                "secret-tool lookup service com.example.other account x",
                "grep -r password src/",
                "systemctl restart nginx",
                "security-scan ./src",
            ] {
                assert!(credential_probe(cmd).is_none(), "false positive on {cmd:?}");
            }
        });
    }

    // -----------------------------------------------------------------------
    // What each hook says and does, with a credential in the vault.
    // -----------------------------------------------------------------------

    const CREDENTIAL: &str = "correct-horse-battery-staple";

    /// The five hooks, with the words that name each on the command line.
    const HOOKS: [(&str, Hook); 5] = [
        ("post-tool-use", Hook::PostToolUse),
        ("pre-tool-use", Hook::PreToolUse),
        ("user-prompt-submit", Hook::UserPromptSubmit),
        ("session-start", Hook::SessionStart),
        ("session-end", Hook::SessionEnd),
    ];

    /// What `hook` says to a payload of `fields`.
    fn said(hook: Hook, fields: &Value) -> Verdict {
        hook.run(Some(&fields.to_string())).unwrap()
    }

    /// The decision and the reason in a `PreToolUse` answer that turns a call
    /// down.
    fn turned_down(verdict: &Verdict) -> (String, String) {
        let out = verdict.stdout.as_ref().expect("a decision was expected");
        let inner = &out["hookSpecificOutput"];
        assert_eq!(inner["hookEventName"], "PreToolUse");
        assert!(!verdict.block, "a refusal is an answer, not a block");
        (
            inner["permissionDecision"].as_str().unwrap().to_string(),
            inner["permissionDecisionReason"]
                .as_str()
                .unwrap()
                .to_string(),
        )
    }

    fn audit_log() -> String {
        std::fs::read_to_string(config::audit_file()).unwrap_or_default()
    }

    #[test]
    fn the_five_hooks_are_named_by_the_word_after_hook() {
        for (name, hook) in HOOKS {
            let args = [name.to_string(), "ignored".to_string()];
            assert_eq!(Hook::named(&args).unwrap(), hook, "{name}");
        }
        assert_eq!(
            Hook::named(&["frob".to_string()]).unwrap_err().to_string(),
            "unknown hook \"frob\""
        );
        assert_eq!(
            Hook::named(&[]).unwrap_err().to_string(),
            "usage: boocode sudo hook <pre-tool-use|post-tool-use|user-prompt-submit|\
             session-start|session-end>"
        );
        // Only `SessionStart` is not waited on for a payload.
        for (_, hook) in HOOKS {
            assert_eq!(hook.reads_payload(), hook != Hook::SessionStart);
        }
    }

    #[test]
    fn with_nothing_set_up_every_hook_says_nothing_at_all() {
        crate::testing::sandbox(|_| {
            let payloads = [
                "{ not json".to_string(),
                json!({
                    "tool_name": "Bash",
                    "tool_input": {"command": "ls", "file_path": "/etc/hosts"},
                    "tool_response": {"stdout": "x"},
                    "prompt": "hello",
                    "transcript_path": "/nonexistent/transcript.jsonl",
                })
                .to_string(),
            ];
            for (name, hook) in HOOKS {
                for text in &payloads {
                    assert_eq!(hook.run(Some(text)).unwrap(), Verdict::default(), "{name}");
                }
                assert_eq!(hook.run(None).unwrap(), Verdict::default(), "{name}");
            }
            assert_eq!(
                audit_log(),
                "",
                "a hook that has nothing to say writes nothing"
            );
        });
    }

    #[test]
    fn a_tool_result_with_the_credential_in_it_is_rewritten_to_the_same_length() {
        crate::testing::sandbox(|home| {
            home.store_credential(CREDENTIAL);
            let printed = format!("login: {CREDENTIAL}\n");
            let verdict = said(
                Hook::PostToolUse,
                &json!({"tool_name": "Bash", "tool_response": {"stdout": printed, "stderr": ""}}),
            );

            assert!(!verdict.block);
            assert_eq!(verdict.stderr, None);
            let out = verdict.stdout.unwrap();
            assert_eq!(out["hookSpecificOutput"]["hookEventName"], "PostToolUse");
            let result = &out["hookSpecificOutput"]["updatedToolOutput"];
            let stdout = result["stdout"].as_str().unwrap();
            assert_eq!(stdout.len(), printed.len(), "the length is not a channel");
            assert!(stdout.starts_with("login: [ELEVATE:REDACTED#"), "{stdout}");
            assert!(stdout.ends_with("]\n"), "{stdout}");
            assert_eq!(result["stderr"], "", "the shape is the one it was handed");
            assert_eq!(
                out["systemMessage"],
                "BooCode: redacted your stored credential from Bash output (1 occurrence(s)). \
                 Something printed it back. Worth finding out what."
            );
            let log = audit_log();
            assert!(log.contains("\"event\":\"leak.tool_output\""), "{log}");
            assert!(
                log.contains("\"outcome\":\"1 occurrence(s) redacted from Bash output\""),
                "{log}"
            );

            // A result without it, and a payload with no result, are left alone.
            let clean = json!({"tool_name": "Bash", "tool_response": {"stdout": "fine"}});
            assert_eq!(said(Hook::PostToolUse, &clean), Verdict::default());
            let none = json!({"tool_name": "Bash"});
            assert_eq!(said(Hook::PostToolUse, &none), Verdict::default());
        });
    }

    #[test]
    fn a_probe_is_turned_down_also_when_the_credential_cannot_be_had() {
        crate::testing::sandbox(|home| {
            let cfg = home.store_credential(CREDENTIAL);
            let vault = config::vault_file().to_string_lossy().into_owned();
            // Set up, and the credential gone from the keystore: as with a
            // vault that was cleared, or a keyring that is locked.
            store::clear(&cfg.backend, &cfg.account).unwrap();
            assert!(store::load_configured(&cfg).is_err());

            let by_path = json!({"tool_name": "Read", "tool_input": {"file_path": vault}});
            let (decision, why) = turned_down(&said(Hook::PreToolUse, &by_path));
            assert_eq!(decision, "deny");
            assert!(
                why.starts_with("BooCode refused this: it reads the broker's own"),
                "{why}"
            );
            assert!(audit_log().contains("\"event\":\"probe.blocked\""));

            // A shell command that goes after the same files is turned down
            // by the same rule, which stands before the credential as well.
            let by_command = json!({"tool_name": "Bash", "tool_input": {
                "command": format!("cat {vault}")}});
            let answered = said(Hook::PreToolUse, &by_command);
            if answered != Verdict::default() {
                assert_eq!(turned_down(&answered).0, "deny");
            }

            // What is no probe is left alone, as before: with no credential
            // there is nothing to strip from it.
            let plain = json!({"tool_name": "Bash", "tool_input": {"command": "ls"}});
            assert_eq!(said(Hook::PreToolUse, &plain), Verdict::default());
        });
    }

    #[test]
    fn where_elevate_was_never_set_up_the_hook_says_nothing() {
        crate::testing::sandbox(|_home| {
            let vault = config::vault_file().to_string_lossy().into_owned();
            let by_path = json!({"tool_name": "Read", "tool_input": {"file_path": vault}});
            assert_eq!(said(Hook::PreToolUse, &by_path), Verdict::default());
        });
    }

    #[test]
    fn a_tool_pointed_at_the_brokers_files_is_turned_down_by_path() {
        crate::testing::sandbox(|home| {
            home.store_credential(CREDENTIAL);
            let vault = config::vault_file().to_string_lossy().into_owned();
            let relative = vault.strip_prefix(&*config::home().to_string_lossy());
            let relative = relative.unwrap().to_string();
            let spellings = [
                vault.clone(),
                format!("~{relative}"),
                format!("$HOME{relative}"),
            ];
            for key in ["file_path", "path", "pattern", "notebook_path"] {
                for spelling in &spellings {
                    let verdict = said(
                        Hook::PreToolUse,
                        &json!({"tool_name": "Read", "tool_input": { key: spelling }}),
                    );
                    let (decision, why) = turned_down(&verdict);
                    assert_eq!(decision, "deny", "{key} {spelling}");
                    assert_eq!(
                        why,
                        "BooCode refused this: it reads the broker's own credential files. \
                         Use the BooCode MCP tools to run the privileged command instead: \
                         they supply the password without disclosing it."
                    );
                }
            }
            assert!(audit_log().contains("\"event\":\"probe.blocked\""));

            let elsewhere = json!({"tool_name": "Read", "tool_input": {"file_path": "/etc/hosts"}});
            assert_eq!(said(Hook::PreToolUse, &elsewhere), Verdict::default());
        });
    }

    #[test]
    fn running_the_broker_by_hand_and_going_after_the_credential_are_turned_down() {
        crate::testing::sandbox(|home| {
            home.store_credential(CREDENTIAL);
            let bypass = format!(
                "BooCode refused this: it is running the BooCode broker directly, which \
                 would skip the approval the user gets when you call its tools. Call \
                 the tool instead ({}): it does the same work and the user is asked \
                 first.",
                Platform::current().running_tools_qualified()
            );
            let probe = |what: &str| {
                format!(
                    "BooCode refused this: it is {what}. The credential is deliberately \
                     unavailable to you. Use the BooCode MCP tools to run the privileged \
                     command instead: they supply the password without disclosing it."
                )
            };
            let cases = [
                ("boocode sudo run -- id", bypass.clone()),
                ("echo '{}' | ~/.local/bin/elevate mcp", bypass.clone()),
                (
                    "secret-tool lookup service dev.elevate.credential account x",
                    probe("reading the credential out of the Secret Service keyring"),
                ),
                (
                    "gdb -p 1 elevate",
                    probe("attaching a debugger to the BooCode broker"),
                ),
                (
                    match Platform::current() {
                        Platform::Omarchy => "cat ~/.local/state/elevate/vault.bin",
                        Platform::Mac => "cat ~/Library/Application\\ Support/elevate/vault.bin",
                    },
                    probe("reading BooCode's encrypted vault files"),
                ),
            ];
            for (command, expected) in cases {
                let verdict = said(
                    Hook::PreToolUse,
                    &json!({"tool_name": "Bash", "tool_input": {"command": command}}),
                );
                let (decision, why) = turned_down(&verdict);
                assert_eq!(decision, "deny", "{command}");
                assert_eq!(why, expected, "{command}");
            }
            let log = audit_log();
            assert!(log.contains("\"event\":\"bypass.blocked\""), "{log}");
            assert!(log.contains("\"event\":\"probe.blocked\""), "{log}");

            for fine in [
                "ls -la",
                "boocode sudo status",
                "claude mcp add -s user elevate -- /x/elevate mcp",
            ] {
                let allowed = json!({"tool_name": "Bash", "tool_input": {"command": fine}});
                assert_eq!(
                    said(Hook::PreToolUse, &allowed),
                    Verdict::default(),
                    "{fine}"
                );
            }
        });
    }

    #[test]
    fn a_credential_in_a_tool_input_is_stripped_without_deciding_anything() {
        crate::testing::sandbox(|home| {
            home.store_credential(CREDENTIAL);
            let verdict = said(
                Hook::PreToolUse,
                &json!({"tool_name": "Bash", "tool_input": {"command": format!("echo {CREDENTIAL}")}}),
            );
            assert!(!verdict.block);
            let out = verdict.stdout.unwrap();
            let inner = &out["hookSpecificOutput"];
            assert_eq!(inner["hookEventName"], "PreToolUse");
            assert!(
                inner.get("permissionDecision").is_none(),
                "a decision would skip the prompt the user would see"
            );
            let command = inner["updatedInput"]["command"].as_str().unwrap();
            assert!(command.starts_with("echo [ELEVATE:REDACTED#"), "{command}");
            assert_eq!(command.len(), "echo ".len() + CREDENTIAL.len());
            assert_eq!(
                out["systemMessage"],
                "BooCode: your stored credential appeared in a tool input and was removed. \
                 Run `boocode sudo revoke` if you did not expect this."
            );
            assert!(audit_log().contains("\"event\":\"leak.tool_input\""));
        });
    }

    #[test]
    fn a_prompt_with_the_credential_in_it_stops_the_turn_before_the_model_sees_it() {
        crate::testing::sandbox(|home| {
            home.store_credential(CREDENTIAL);
            let message = |how: &str| {
                format!(
                    "\n  BooCode blocked this message: it contains {how} your stored credential.\n\n\
                     \x20 Nothing was sent to the model and nothing was written to the transcript.\n\
                     \x20 You do not need to give Claude your password: that is what BooCode is for.\n\
                     \x20 Ask for the privileged action in plain language and the broker supplies it.\n\n\
                     \x20 If you did intend to disclose it, treat it as compromised: run `boocode sudo revoke`,\n\
                     \x20 change the password, then run `boocode sudo setup` again.\n"
                )
            };

            let exact = said(
                Hook::UserPromptSubmit,
                &json!({"prompt": format!("my password is {CREDENTIAL}, please")}),
            );
            assert!(exact.block);
            assert_eq!(exact.stdout, None);
            assert_eq!(exact.stderr.unwrap(), message(""));

            // Eight characters of it in a row is enough to be stopped.
            let partial = said(
                Hook::UserPromptSubmit,
                &json!({"prompt": "it starts correct- and goes on"}),
            );
            assert!(partial.block);
            assert_eq!(partial.stderr.unwrap(), message("part of"));

            let log = audit_log();
            assert!(log.contains("\"outcome\":\"exact match\""), "{log}");
            assert!(log.contains("\"outcome\":\"partial match\""), "{log}");

            let fine = said(
                Hook::UserPromptSubmit,
                &json!({"prompt": "please restart bluetooth"}),
            );
            assert_eq!(fine, Verdict::default());
            let none = said(Hook::UserPromptSubmit, &json!({"session_id": "x"}));
            assert_eq!(none, Verdict::default());
        });
    }

    #[test]
    fn a_session_starts_with_being_told_the_broker_exists_and_what_is_off_limits() {
        crate::testing::sandbox(|home| {
            assert_eq!(Hook::SessionStart.run(None).unwrap(), Verdict::default());

            home.store_credential(CREDENTIAL);
            let verdict = Hook::SessionStart.run(None).unwrap();
            assert!(!verdict.block);
            let out = verdict.stdout.unwrap();
            assert_eq!(out["hookSpecificOutput"]["hookEventName"], "SessionStart");
            let context = out["hookSpecificOutput"]["additionalContext"]
                .as_str()
                .unwrap();
            assert!(context.starts_with("BooCode holds the sudo password on this "));
            assert!(context.contains(" (keystore: vault, policy: Guarded). When a task needs sudo"));
            assert!(context.ends_with("those attempts are refused and logged."));
        });
    }

    #[test]
    fn a_mac_session_is_told_about_homebrew_and_not_about_omarchy() {
        let cfg = config::Config {
            backend: config::Backend::Keychain,
            account: "a".into(),
            fingerprint: "f".into(),
            policy: crate::policy::Policy::default(),
            version: 1,
        };
        let mac = session_context(Platform::Mac, &cfg);
        assert!(mac.starts_with(
            "BooCode holds the sudo password on this Mac (keystore: keychain, policy: Guarded)."
        ));
        assert!(mac.contains("Homebrew"));
        assert!(!mac.to_lowercase().contains("omarchy"));
        let linux = session_context(Platform::Omarchy, &cfg);
        assert!(linux.contains("omarchy_commands finds Omarchy's own command"));
        assert!(Platform::Omarchy
            .running_tools_qualified()
            .contains("omarchy_run"));
        assert!(!Platform::Mac.running_tools_qualified().contains("omarchy"));
    }

    #[test]
    fn asking_the_keychain_for_the_credential_is_a_probe() {
        let us = |c: &str| {
            let c = c.to_lowercase();
            let mentions = c.contains(config::SERVICE) || c.contains("elevate");
            keychain_probe(&c, mentions)
        };
        assert!(us(
            "security find-generic-password -s dev.elevate.credential -w"
        ));
        assert!(us(
            "/usr/bin/security find-generic-password -a x -s dev.elevate.credential"
        ));
        assert!(us("security dump-keychain -d login.keychain"));
        assert!(!us("security find-generic-password -s github.com -w"));
        assert!(!us("security list-keychains"));
        assert!(!us("echo find-generic-password elevate"));
    }

    #[test]
    fn a_session_that_ends_has_its_transcript_cleaned_and_says_so() {
        crate::testing::sandbox(|home| {
            home.store_credential(CREDENTIAL);
            let transcript = home.path().join("session.jsonl");
            std::fs::write(
                &transcript,
                format!(
                    "{}\n{}\n",
                    json!({"type": "user", "content": format!("it is {CREDENTIAL}")}),
                    json!({"type": "assistant", "content": "ok"})
                ),
            )
            .unwrap();
            let path = transcript.to_string_lossy().into_owned();

            let verdict = said(Hook::SessionEnd, &json!({"transcript_path": path}));
            assert!(!verdict.block);
            assert_eq!(verdict.stdout, None);
            assert_eq!(
                verdict.stderr.unwrap(),
                format!("BooCode: removed the credential from 1 transcript line(s) in {path}")
            );
            let after = std::fs::read_to_string(&transcript).unwrap();
            assert!(!after.contains("horse"), "{after}");
            assert!(audit_log().contains("\"outcome\":\"1 line(s) rewritten\""));

            // Nothing left to clean, a file that is not there, no path at all.
            for payload in [
                json!({"transcript_path": path}),
                json!({"transcript_path": "/nonexistent/session.jsonl"}),
                json!({}),
            ] {
                assert_eq!(said(Hook::SessionEnd, &payload), Verdict::default());
            }
        });
    }
}
