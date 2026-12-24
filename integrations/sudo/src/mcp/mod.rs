//! The MCP server.
//!
//! Newline-delimited JSON-RPC over stdin/stdout, per the MCP stdio transport.
//! Two rules matter and are easy to break:
//!
//! * **Nothing but protocol messages may go to stdout.** A single stray
//!   `println!` corrupts the stream and the client drops the connection. All
//!   diagnostics go to stderr.
//! * **Every message is one line.** Compact encoding, newline, flush.
//!
//! [`serve`] reads the lines from whatever it is given and writes the answers
//! to whatever it is given, and never to the process's own standard output:
//! the program hands it standard input and output, and the tests hand it
//! buffers. [`handle_line`] is the protocol itself: a line in, and what to say
//! to it.

mod call;
mod tools;

pub use call::{call_tool, Approve, Caller};
pub use tools::offered;

use crate::platform::Platform;
use crate::report::Say;
use crate::{config, omarchy, policy, pty, rootfile, scrub, store, util};
use serde_json::{json, Value};
use std::io::{BufRead, Write};

const PROTOCOL_VERSION: &str = "2025-11-25";

/// Loaded once per session, and kept under 2 KiB because Claude Code
/// truncates it there. With tool search on, this is the *only* description of
/// the server the model sees at session start: the tool schemas are deferred
/// until it goes looking.
const INSTRUCTIONS: &str = "\
Privileged work on Omarchy, without the password ever reaching you. The user's password is \
held in Omarchy's login keyring and typed by this server into the terminal of whatever asks \
for it. You never receive it and must not ask the user for it: messages containing it are \
blocked before they reach you.

Pick the narrowest tool:
- omarchy_commands: find Omarchy's own command for a job. No approval needed. Look here \
first: Omarchy has a command for most system changes, and that is the supported way.
- omarchy_run: run an Omarchy command that needs sudo (marked [sudo] in the listing). The \
ones that don't, run with plain Bash.
- pkg: install or remove packages, official or AUR. Never pacman or yay directly.
- root_file: create or replace a root-owned file, such as anything under /etc. It is \
checked, the old version kept, the swap atomic. Never a heredoc into tee.
- sudo_run: any other command as root: systemctl, journalctl, mount, ufw.
- run_with_password: a tool that prompts for the user's own password itself: ssh, scp, \
gpg, cryptsetup, restic.
- sudo_status, sudo_audit, and sudo_revoke, which destroys the stored credential: \
call it at once if the password is ever exposed.

Reach for these when a command fails with 'permission denied', 'must be root', 'a terminal \
is required to read the password', or hangs at a password prompt. Do not retry it in plain \
Bash, do not use pkexec, and do not ask the user to run it.

Omarchy's own files under /usr/share/omarchy are replaced by every update: never edit \
them, put changes in ~/.config. Every call is logged with the `reason` you give.";

/// [`INSTRUCTIONS`], for a Mac: the same broker, with Homebrew and the login
/// Keychain, and no Omarchy tools.
const MAC_INSTRUCTIONS: &str = "\
Privileged work on this Mac, without the password ever reaching you. The user's password is \
held in the login Keychain and typed by this server into the terminal of whatever asks for \
it. You never receive it and must not ask the user for it: messages containing it are \
blocked before they reach you.

Pick the narrowest tool:
- pkg: install or remove Homebrew formulae and casks. Homebrew runs as the user and rarely \
needs root; this asks the user first, records it, and answers a cask installer's sudo \
prompt if one comes. Never run brew as root.
- root_file: create or replace a root-owned file under /etc, /Library or /usr/local, such \
as a sudoers drop-in or a launchd job. It is checked, the old version kept, the swap \
atomic. Never a heredoc into tee.
- sudo_run: any other command as root: launchctl, pfctl, log show, diskutil, pmset.
- run_with_password: a tool that prompts for the user's own password itself: ssh, scp, \
su, gpg, restic.
- sudo_status, sudo_audit, and sudo_revoke, which destroys the stored credential: \
call it at once if the password is ever exposed.

Reach for these when a command fails with 'permission denied', 'Operation not permitted' \
for a root-owned file, 'a terminal is required to read the password', or hangs at a \
password prompt. Do not retry it in plain Bash, do not use osascript to ask for \
administrator privileges, and do not ask the user to run it.

System Integrity Protection seals /System, /usr (but /usr/local) and /bin even from root: \
a refusal there is macOS's, not BooCode's. Every call is logged with the `reason` you give.";

/// What the client is told about the server at the start of a session.
#[must_use]
pub fn instructions() -> &'static str {
    instructions_for(Platform::current())
}

fn instructions_for(platform: Platform) -> &'static str {
    match platform {
        Platform::Omarchy => INSTRUCTIONS,
        Platform::Mac => MAC_INSTRUCTIONS,
    }
}

/// Why a tool call came to nothing.
///
/// The message is the tool's result, with `isError` set, so each one is
/// written for the model to read and act on.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("no such tool: {0}")]
    NoSuchTool(String),
    #[error("`command` is required")]
    CommandRequired,
    #[error("`{0}` is required: an array of strings")]
    WordsRequired(&'static str),
    #[error("every element of `{0}` must be a string")]
    WordNotAString(&'static str),
    #[error("an element of `{0}` is not usable as an argument")]
    WordUnusable(&'static str),
    #[error("`{0}` is empty")]
    WordsEmpty(&'static str),
    /// Carries the words that were given, and what to try instead.
    #[error("`omarchy {words}` is not a command this Omarchy has.\n\n{hint}")]
    NotACommand { words: String, hint: String },
    #[error("`args` names no command: give the words after `omarchy`")]
    NoCommandWords,
    #[error("`action` is required: \"add\" or \"remove\"")]
    ActionRequired,
    #[error("that is more than 50 packages; split it into separate calls")]
    TooManyPackages,
    #[error(
        "{0:?} is not a package name. Give names only: no versions, options, \
         groups or paths."
    )]
    NotAPackage(String),
    #[error(
        "{name} is not removed by this tool: {why}. If the user really wants it gone, \
         say what that will break and let them decide; it would be a deliberate \
         `pacman -R` through sudo_run, not a step on the way to something else."
    )]
    Protected { name: String, why: &'static str },
    #[error(
        "Homebrew is not installed (no brew in /opt/homebrew/bin or /usr/local/bin). \
         Tell the user; installing Homebrew is theirs to decide."
    )]
    NoBrew,
    #[error("`action` must be \"add\" or \"remove\", not {0:?}")]
    BadAction(String),
    #[error("`path` is required")]
    PathRequired,
    #[error("`content` is required")]
    ContentRequired,
    #[error("BooCode refused this command.\n\n{0}")]
    Refused(policy::Refused),
    /// The person, or the thread's access level, said no.
    #[error("{0}")]
    Declined(String),
    #[error(transparent)]
    Config(#[from] config::Error),
    #[error(transparent)]
    Store(#[from] store::Error),
    #[error(transparent)]
    Pty(#[from] pty::Error),
    #[error(transparent)]
    Omarchy(#[from] omarchy::Error),
    #[error(transparent)]
    Rootfile(#[from] rootfile::Error),
    #[error(transparent)]
    Scrub(#[from] scrub::Error),
}

/// What became of one line from the client.
#[derive(Debug)]
pub enum Handled {
    /// A response: the one line to write to stdout.
    Reply(String),
    /// A blank line, or a notification. Nothing is said back.
    Nothing,
    /// Not JSON. It is skipped, and worth a line on stderr.
    Unparseable(serde_json::Error),
}

/// Runs one tool: the parameters of a `tools/call` request in, its result out.
pub type Call<'a> = dyn Fn(&Value) -> Value + 'a;

/// Take one line from a client that asks the person itself.
#[must_use]
pub fn handle_line(line: &str) -> Handled {
    answer(line, &|params| {
        call_tool(params, &Caller::asks_itself(params))
    })
}

/// Take one line from the client and decide what to say to it.
fn answer(line: &str, call: &Call) -> Handled {
    if line.trim().is_empty() {
        return Handled::Nothing;
    }

    let request: Value = match serde_json::from_str(line) {
        Ok(v) => v,
        Err(e) => return Handled::Unparseable(e),
    };

    // A message without an `id` is a notification: act on it, answer
    // nothing. Replying to one is a protocol violation.
    let Some(id) = request.get("id") else {
        return Handled::Nothing;
    };
    let method = request
        .get("method")
        .and_then(Value::as_str)
        .unwrap_or_default();
    // Claude Code omits `params` entirely on tools/list, so this must
    // tolerate its absence rather than erroring.
    let params = request.get("params").cloned().unwrap_or(json!({}));

    let response = match method {
        "initialize" => ok(id, &initialize(&params)),
        "tools/list" => ok(id, &json!({ "tools": tools::definitions() })),
        "tools/call" => ok(id, &call(&params)),
        "ping" => ok(id, &json!({})),
        // Declared no resources/prompts capability, but some clients ask
        // anyway; an empty list is friendlier than an error.
        "resources/list" => ok(id, &json!({ "resources": [] })),
        "prompts/list" => ok(id, &json!({ "prompts": [] })),
        other => error(id, -32601, &format!("method not found: {other}")),
    };
    Handled::Reply(response.to_string())
}

/// Why the server stopped before its client was done with it.
#[derive(Debug, thiserror::Error)]
pub enum ServeError {
    #[error("cannot write to stdout: {0}")]
    Write(std::io::Error),
    #[error("cannot flush stdout: {0}")]
    Flush(std::io::Error),
}

/// Serve one client: answer each line from `input` on `output` until the
/// client closes the pipe. Diagnostics go to `log`, which is standard error.
///
/// Every answer is one line, written and flushed before the next is read.
///
/// # Errors
///
/// Fails when an answer cannot be written or flushed to `output`. A line that
/// cannot be read ends the session, and is not a failure.
pub fn serve(
    input: &mut impl BufRead,
    output: &mut impl Write,
    log: &mut impl Say,
) -> Result<(), ServeError> {
    serve_with(input, output, log, &|params| {
        call_tool(params, &Caller::asks_itself(params))
    })
}

/// [`serve`], with the tools run by `call`.
///
/// # Errors
///
/// The same as [`serve`].
pub fn serve_with(
    input: &mut impl BufRead,
    output: &mut impl Write,
    log: &mut impl Say,
    call: &Call,
) -> Result<(), ServeError> {
    log.err_line(format!(
        "BooCode MCP server {} starting",
        env!("CARGO_PKG_VERSION")
    ));

    // One request per line, for as long as the client keeps the pipe open.
    // That is the point of a server and there is no count to put on it; each
    // pass waits for the client's next line, and a line that cannot be read
    // ends it.
    loop {
        let line = match util::read_line(input) {
            Ok(Some(line)) => line,
            Ok(None) => break,
            Err(e) => {
                log.err_line(format!("BooCode: stdin read failed: {e}"));
                break;
            }
        };
        match answer(&line, call) {
            Handled::Nothing => {}
            Handled::Unparseable(e) => {
                log.err_line(format!("BooCode: ignoring unparseable message: {e}"));
            }
            Handled::Reply(reply) => {
                writeln!(output, "{reply}").map_err(ServeError::Write)?;
                output.flush().map_err(ServeError::Flush)?;
            }
        }
    }

    log.err_line("BooCode MCP server stopping");
    Ok(())
}

fn ok(id: &Value, result: &Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn error(id: &Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

fn initialize(params: &Value) -> Value {
    // Echo the client's protocol version when we understand it, so a newer
    // Claude Code does not have to downgrade us.
    let version = params
        .get("protocolVersion")
        .and_then(Value::as_str)
        .unwrap_or(PROTOCOL_VERSION);

    json!({
        "protocolVersion": version,
        "capabilities": { "tools": { "listChanged": false } },
        "serverInfo": {
            "name": "elevate",
            "title": match Platform::current() {
                Platform::Omarchy => "BooCode credential broker for Omarchy",
                Platform::Mac => "BooCode credential broker for macOS",
            },
            "version": env!("CARGO_PKG_VERSION"),
        },
        "instructions": instructions(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instructions_fit_the_two_kilobyte_budget() {
        for text in [INSTRUCTIONS, MAC_INSTRUCTIONS] {
            assert!(
                text.len() < 2048,
                "Claude Code truncates server instructions at 2 KiB; this is {}",
                text.len()
            );
        }
    }

    #[test]
    fn each_system_introduces_exactly_the_tools_it_offers() {
        for platform in [Platform::Omarchy, Platform::Mac] {
            let text = instructions_for(platform);
            let offered: Vec<String> = tools::definitions_on(platform, true)
                .iter()
                .map(|t| t["name"].as_str().unwrap().to_string())
                .collect();
            for name in &offered {
                assert!(text.contains(name.as_str()), "{platform:?}: {name}");
            }
            for name in ["omarchy_commands", "omarchy_run"] {
                assert_eq!(
                    text.contains(name),
                    offered.iter().any(|n| n == name),
                    "{platform:?}: {name}"
                );
            }
        }
    }

    #[test]
    fn a_mac_is_not_offered_the_omarchy_tools_even_by_name() {
        if Platform::current() != Platform::Mac {
            return;
        }
        crate::testing::sandbox(|_| {
            for name in ["omarchy_commands", "omarchy_run"] {
                let out = call::call_tool(
                    &json!({ "name": name, "arguments": {} }),
                    &Caller::asks_itself(&Value::Null),
                );
                assert_eq!(out["isError"], true);
                assert_eq!(out["content"][0]["text"], format!("no such tool: {name}"));
            }
        });
    }

    #[test]
    fn every_tool_named_in_the_instructions_exists_and_the_other_way_round() {
        crate::testing::sandbox(|_| {
            let names: Vec<String> = tools::definitions()
                .iter()
                .map(|t| t["name"].as_str().unwrap().to_string())
                .collect();
            for name in &names {
                assert!(
                    instructions().contains(name.as_str()),
                    "{name} is not introduced"
                );
            }
            // Called with nothing, these stop at a missing argument before they
            // do anything. The rest act on no arguments at all (revoke destroys
            // the real credential) and are left alone.
            for name in [
                "omarchy_run",
                "pkg",
                "root_file",
                "sudo_run",
                "run_with_password",
            ]
            .into_iter()
            .filter(|name| Platform::current().has_omarchy_tools() || *name != "omarchy_run")
            {
                assert!(
                    names.iter().any(|n| n == name),
                    "{name} is dispatched but not defined"
                );
                let out = call::call_tool(
                    &json!({ "name": name, "arguments": {} }),
                    &Caller::asks_itself(&Value::Null),
                );
                assert_eq!(out["isError"], true);
                let text = out["content"][0]["text"].as_str().unwrap();
                assert!(
                    !text.contains("no such tool"),
                    "{name} is defined but not dispatched"
                );
            }
        });
    }

    #[test]
    fn initialize_echoes_the_clients_protocol_version() {
        let reply = initialize(&json!({ "protocolVersion": "2025-11-25" }));
        assert_eq!(reply["protocolVersion"], "2025-11-25");
        assert_eq!(reply["capabilities"]["tools"]["listChanged"], false);
    }

    #[test]
    fn initialize_falls_back_when_the_client_sends_no_version() {
        assert_eq!(initialize(&json!({}))["protocolVersion"], PROTOCOL_VERSION);
    }

    #[test]
    fn every_response_is_a_single_line() {
        crate::testing::sandbox(|_| {
            // The stdio transport frames on newlines, so an embedded one would
            // split a message in half.
            let reply = ok(&json!(1), &json!({ "tools": tools::definitions() }));
            assert!(!reply.to_string().contains('\n'));
        });
    }

    /// What the server says to `line`, which has to be one line itself.
    fn reply(line: &str) -> Value {
        match handle_line(line) {
            Handled::Reply(text) => {
                assert!(!text.contains('\n'), "a reply of more than one line");
                serde_json::from_str(&text).unwrap()
            }
            other => panic!("no reply to {line}: {other:?}"),
        }
    }

    /// The handshake Claude Code sends, message for message, and what the
    /// workflow in `.github` asserts about the answers.
    #[test]
    fn the_handshake_claude_code_sends_is_answered_message_for_message() {
        crate::testing::sandbox(|_| {
            let init = reply(
                r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{"roots":{"listChanged":true},"elicitation":{}},"clientInfo":{"name":"claude-code","version":"2.1.220"}}}"#,
            );
            assert_eq!(init["jsonrpc"], "2.0");
            assert_eq!(init["id"], 0);
            assert_eq!(init["result"]["protocolVersion"], "2025-11-25");
            assert_eq!(init["result"]["serverInfo"]["name"], "elevate");
            assert_eq!(
                init["result"]["serverInfo"]["version"],
                env!("CARGO_PKG_VERSION")
            );
            assert_eq!(init["result"]["instructions"], instructions());

            // A notification is acted on and never answered.
            assert!(matches!(
                handle_line(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#),
                Handled::Nothing
            ));

            // No `params` at all, which is how Claude Code asks for the tools.
            let list = reply(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#);
            let names: Vec<&str> = list["result"]["tools"]
                .as_array()
                .unwrap()
                .iter()
                .map(|tool| tool["name"].as_str().unwrap())
                .collect();
            let expected: Vec<String> = tools::definitions_on(Platform::current(), true)
                .iter()
                .map(|tool| tool["name"].as_str().unwrap().to_string())
                .collect();
            assert_eq!(names, expected);
            if Platform::current() == Platform::Omarchy {
                assert_eq!(
                    names,
                    [
                        "omarchy_commands",
                        "omarchy_run",
                        "pkg",
                        "root_file",
                        "sudo_run",
                        "run_with_password",
                        "sudo_status",
                        "sudo_revoke",
                        "sudo_audit",
                    ]
                );
            }
        });
    }

    #[test]
    fn what_is_not_a_request_is_not_answered() {
        assert!(matches!(handle_line(""), Handled::Nothing));
        assert!(matches!(handle_line("   \t"), Handled::Nothing));
        assert!(matches!(handle_line("not json"), Handled::Unparseable(_)));
        assert!(matches!(
            handle_line(r#"{"method":"ping"}"#),
            Handled::Nothing
        ));
    }

    #[test]
    fn the_small_methods_answer_in_the_shapes_the_protocol_gives_them() {
        assert_eq!(
            reply(r#"{"id":"a","method":"ping"}"#),
            json!({ "jsonrpc": "2.0", "id": "a", "result": {} })
        );
        assert_eq!(
            reply(r#"{"id":2,"method":"resources/list"}"#)["result"],
            json!({ "resources": [] })
        );
        assert_eq!(
            reply(r#"{"id":3,"method":"prompts/list"}"#)["result"],
            json!({ "prompts": [] })
        );
        assert_eq!(
            reply(r#"{"id":4,"method":"nope/nothing"}"#),
            json!({
                "jsonrpc": "2.0",
                "id": 4,
                "error": { "code": -32601, "message": "method not found: nope/nothing" },
            })
        );
        // A request that names no method names an unknown one.
        assert_eq!(
            reply(r#"{"id":5}"#)["error"]["message"],
            "method not found: "
        );
        // A null id is still an id, and gets its answer.
        assert_eq!(reply(r#"{"id":null,"method":"ping"}"#)["id"], Value::Null);
    }

    /// The bytes on the wire: the compact encoding, keys in the order
    /// `serde_json` writes them, nothing else.
    #[test]
    fn a_reply_is_one_compact_line_of_json() {
        let Handled::Reply(text) = handle_line(r#"{"id":7,"method":"ping"}"#) else {
            panic!("ping was not answered");
        };
        assert_eq!(text, r#"{"id":7,"jsonrpc":"2.0","result":{}}"#);
    }

    #[test]
    fn a_tool_that_fails_is_a_result_the_model_can_read_not_a_protocol_error() {
        let out =
            reply(r#"{"id":9,"method":"tools/call","params":{"name":"nope","arguments":{}}}"#);
        assert_eq!(
            out["result"],
            json!({
                "content": [{ "type": "text", "text": "no such tool: nope" }],
                "isError": true,
            })
        );
        assert!(out.get("error").is_none());
    }

    // -----------------------------------------------------------------------
    // The loop that reads a client's lines and answers them.
    // -----------------------------------------------------------------------

    /// What `serve` wrote to its output and its log for the client's `input`.
    fn served(input: &str) -> (Vec<String>, String) {
        let mut output = Vec::new();
        let mut log = crate::report::Report::new();
        serve(&mut input.as_bytes(), &mut output, &mut log).unwrap();
        let lines = String::from_utf8(output)
            .unwrap()
            .lines()
            .map(str::to_string)
            .collect();
        assert_eq!(
            log.as_str(),
            "",
            "nothing but protocol goes to the output side"
        );
        (lines, log.stderr().to_string())
    }

    /// Nine tools on Omarchy, seven where Omarchy's own are not offered.
    fn tools_offered_here() -> usize {
        if Platform::current().has_omarchy_tools() {
            9
        } else {
            7
        }
    }

    #[test]
    fn every_line_with_an_id_is_answered_with_one_line_and_the_rest_are_not() {
        crate::testing::sandbox(|_| {
            let (lines, log) = served(concat!(
                r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-11-25"}}"#,
                "\n",
                r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
                "\n",
                "\n",
                "   \n",
                r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#,
                "\n",
                r#"{"jsonrpc":"2.0","id":"two","method":"ping"}"#,
                "\n",
                "this is not json\n",
                r#"{"jsonrpc":"2.0","id":3,"method":"resources/list"}"#,
                "\n",
                r#"{"jsonrpc":"2.0","id":4,"method":"prompts/list"}"#,
                "\n",
                r#"{"jsonrpc":"2.0","id":5,"method":"no/such/method"}"#,
                "\n",
                r#"{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"sudo_run","arguments":{}}}"#,
            ));

            let replies: Vec<Value> = lines
                .iter()
                .map(|line| serde_json::from_str(line).unwrap())
                .collect();
            let ids = Value::Array(replies.iter().map(|r| r["id"].clone()).collect());
            assert_eq!(ids, json!([0, 1, "two", 3, 4, 5, 6]));
            assert_eq!(replies[0]["result"]["serverInfo"]["name"], "elevate");
            let offered = replies[1]["result"]["tools"].as_array().unwrap().len();
            assert_eq!(offered, tools_offered_here());
            assert_eq!(replies[2]["result"], json!({}));
            assert_eq!(replies[3]["result"], json!({"resources": []}));
            assert_eq!(replies[4]["result"], json!({"prompts": []}));
            assert_eq!(replies[5]["error"]["code"], -32601);
            assert_eq!(
                replies[5]["error"]["message"],
                "method not found: no/such/method"
            );
            // The last line had no newline at the end, and is answered all the same.
            assert_eq!(replies[6]["result"]["isError"], true);
            assert_eq!(
                replies[6]["result"]["content"][0]["text"],
                "`command` is required"
            );

            let version = env!("CARGO_PKG_VERSION");
            assert!(
                log.starts_with(&format!("BooCode MCP server {version} starting\n")),
                "{log}"
            );
            assert!(
                log.contains(
                    "BooCode: ignoring unparseable message: expected ident at line 1 column 2\n"
                ),
                "{log}"
            );
            assert!(log.ends_with("BooCode MCP server stopping\n"), "{log}");
        });
    }

    #[test]
    fn a_line_that_is_not_text_ends_the_session_the_way_it_always_did() {
        let mut output = Vec::new();
        let mut log = crate::report::Report::new();
        let input: &[u8] = b"\xff\xfe\n{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}\n";
        serve(&mut &input[..], &mut output, &mut log).unwrap();
        assert!(output.is_empty(), "the ping after it was never read");
        assert!(
            log.stderr()
                .contains("BooCode: stdin read failed: stream did not contain valid UTF-8\n"),
            "{}",
            log.stderr()
        );
        assert!(log.stderr().ends_with("BooCode MCP server stopping\n"));
    }

    /// A place to write that cannot be written to.
    struct Broken;

    impl Write for Broken {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::Error::from(std::io::ErrorKind::BrokenPipe))
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn an_answer_that_cannot_be_written_ends_the_session_with_an_error() {
        let mut log = crate::report::Report::new();
        let input = r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;
        let error = serve(&mut input.as_bytes(), &mut Broken, &mut log).unwrap_err();
        assert_eq!(error.to_string(), "cannot write to stdout: broken pipe");
        assert!(!log.stderr().contains("stopping"));
    }
}
