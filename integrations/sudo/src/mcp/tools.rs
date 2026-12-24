//! The tools, as the client is told about them: nine on Omarchy, seven on
//! macOS, which has no Omarchy commands to find or run.
//!
//! Names, input schemas, annotations and descriptions are what the model
//! reads to choose a tool, so every word here is part of the interface.

use crate::config::Config;
use crate::platform::Platform;
use serde_json::{json, Value};

/// Whether a tool should force a human approval prompt on every call.
///
/// `anthropic/requiresUserInteraction` is the strongest control Claude Code
/// offers: it prompts even under `bypassPermissions`, cannot be pre-approved
/// by an allow rule, and offers no "don't ask again". For a tool that runs
/// arbitrary commands as root, that is the right default: the user gave up
/// typing a password, not oversight. `boocode sudo policy confirm off` turns it
/// off for people who want unattended operation.
fn confirm_meta(confirm: bool) -> Value {
    if confirm {
        json!({ "anthropic/requiresUserInteraction": true })
    } else {
        json!({})
    }
}

/// Every tool, narrowest first. Whether the ones that change the system ask
/// first is the user's setting, and on when there is no setting to read.
pub fn definitions() -> Vec<Value> {
    let confirm = Config::load().map_or(true, |c| c.policy.confirm_each_call);
    definitions_on(Platform::current(), confirm)
}

/// The tools for a client whose person is asked by BooCode, not by the client.
#[must_use]
pub fn offered() -> Vec<Value> {
    definitions_on(Platform::current(), false)
}

pub(super) fn definitions_on(platform: Platform, confirm: bool) -> Vec<Value> {
    match platform {
        Platform::Omarchy => vec![
            omarchy_commands(),
            omarchy_run(confirm),
            pkg(confirm),
            root_file(confirm),
            sudo_run(confirm),
            run_with_password(confirm),
            sudo_status(),
            sudo_revoke(),
            sudo_audit(),
        ],
        Platform::Mac => vec![
            mac_pkg(confirm),
            mac_root_file(confirm),
            mac_sudo_run(confirm),
            mac_run_with_password(confirm),
            mac_sudo_status(),
            sudo_revoke(),
            sudo_audit(),
        ],
    }
}

/// The input schema the command-running tools share.
fn command_schema(command: &str, reason: &str, extra: &Value) -> Value {
    let mut properties = json!({
        "command": { "type": "string", "description": command },
        "reason": { "type": "string", "description": reason },
        "cwd": { "type": "string", "description": "Working directory. Defaults to the current one." },
        "timeout_seconds": { "type": "integer", "minimum": 1, "maximum": 3600 },
    });
    if let (Some(all), Some(more)) = (properties.as_object_mut(), extra.as_object()) {
        for (key, value) in more {
            all.insert(key.clone(), value.clone());
        }
    }
    json!({
        "type": "object",
        "properties": properties,
        "required": ["command", "reason"],
        "additionalProperties": false,
    })
}

fn mac_pkg(confirm: bool) -> Value {
    json!({
        "name": "pkg",
        "title": "Install or remove Homebrew packages",
        "description": "\
    Install or remove packages with Homebrew: `brew install` and `brew uninstall`, formulae by \
    default, casks (apps) with `cask`. Homebrew runs as the user and keeps its files in a \
    prefix the user owns, so this rarely needs root at all; the stored credential is only \
    used if a cask's installer asks for sudo itself (a few ship a .pkg).

Use this instead of brew through Bash when the user asked for a package, so the install is \
    shown to them and recorded. Never run brew through sudo_run: Homebrew refuses to run as \
    root. Names only: options, versions and paths are refused; a tap is written \
    `user/tap/name`. Updating Homebrew or upgrading everything is not this tool.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "action": { "type": "string", "enum": ["add", "remove"] },
                "packages": {
                    "type": "array",
                    "items": { "type": "string" },
                    "minItems": 1,
                    "maxItems": 50,
                    "description": "Formula or cask names, one per element.",
                },
                "cask": { "type": "boolean", "description": "These are casks (apps such as firefox or visual-studio-code) rather than formulae." },
                "reason": { "type": "string", "description": "Why, in one sentence. Recorded in the audit log and shown to the user." },
                "max_prompts": {
                    "type": "integer",
                    "minimum": 1,
                    "maximum": 3,
                    "description": "How many sudo prompts to answer. Defaults to 1, which is enough for any one cask installer.",
                },
                "timeout_seconds": { "type": "integer", "minimum": 1, "maximum": 3600, "description": "Defaults to 15 minutes, 30 for a cask install." },
            },
            "required": ["action", "packages", "reason"],
            "additionalProperties": false,
        },
        "annotations": { "destructiveHint": true, "openWorldHint": true },
        "_meta": confirm_meta(confirm),
    })
}

fn mac_root_file(confirm: bool) -> Value {
    json!({
        "name": "root_file",
        "title": "Create or replace a root-owned file",
        "description": "\
    Write a file only root may write on this Mac: a drop-in under /etc/sudoers.d, /etc/hosts, \
    /etc/pf.conf, a launchd job in /Library/LaunchDaemons, anything else under /etc, /Library \
    or /usr/local. Give the whole new content; the user is shown it before it is written.

It is staged beside the destination, checked by the tool that will read it where one \
    exists (visudo for sudoers, plutil for .plist, a parser for .json), and moved into place in \
    one step, so nothing ever reads half a file and a file that fails its check changes \
    nothing. The version it replaces is kept under /var/backups/elevate. An existing file \
    keeps its owner and mode unless `mode` says otherwise; a new one is root:wheel 0644; \
    sudoers files are always 0440.

Refused: anything outside /etc, /Library and /usr/local (the rest of the system is sealed \
    by System Integrity Protection), the account files (use dscl or sysadminctl), and a \
    directory that is not root's alone, which on most Macs includes /usr/local/bin when \
    Homebrew once lived there. The directory must exist.

Use this rather than a heredoc into tee through sudo_run. To change part of a file, read \
    it first and send the whole result.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "path": { "type": "string", "description": "Absolute path of the file." },
                "content": { "type": "string", "description": "The complete new content of the file." },
                "mode": { "type": "string", "description": "Octal permissions such as \"0755\". Omit to keep the existing file's, or 0644 for a new file." },
                "reason": { "type": "string", "description": "Why, in one sentence. Recorded in the audit log and shown to the user." },
            },
            "required": ["path", "content", "reason"],
            "additionalProperties": false,
        },
        "annotations": { "destructiveHint": true },
        "_meta": confirm_meta(confirm),
    })
}

fn mac_sudo_run(confirm: bool) -> Value {
    json!({
        "name": "sudo_run",
        "title": "Run a command as root",
        "description": "\
    Run a shell command as root. The user's password is supplied automatically from the \
    login Keychain; you never see it. Use this for what the narrower tools do not cover: \
    launchctl for system daemons, pfctl, log show for root-only logs, diskutil, mount, \
    chown and chmod on system files, softwareupdate, pmset, scutil, systemsetup.

First ask whether a narrower tool fits: packages (pkg, which is Homebrew as the user) or \
    writing a file (root_file). Those show the user what is happening more plainly than a \
    shell line does. Never run brew here: Homebrew refuses root.

The whole `command` string runs under `sh -c` as root, so pipes, redirects and && work. \
    Do not prefix it with `sudo` yourself. Output is stdout and stderr combined, because the \
    command runs on a real terminal. Some changes are refused by macOS itself whoever asks \
    (System Integrity Protection, privacy permissions): say so rather than looking for a way \
    around it.

Returns a non-zero `exit_code` rather than failing when the command itself fails; read \
    the output and respond to it. If authentication fails, the stored password is wrong, so \
    tell the user to run `boocode sudo setup` again rather than retrying.",
        "inputSchema": command_schema(
            "The command to run as root, without a `sudo` prefix.",
            "Why this needs root, in one sentence. Recorded in the audit log and shown to the user.",
            &json!({}),
        ),
        "annotations": { "destructiveHint": true, "openWorldHint": true },
        "_meta": confirm_meta(confirm),
    })
}

fn mac_run_with_password(confirm: bool) -> Value {
    json!({
        "name": "run_with_password",
        "title": "Run a command that prompts for a password",
        "description": "\
    Run a command as the current user on a real terminal, answering any password prompt with \
the stored credential. You never see the password.

Use this for tools that ask for the user's own password themselves and refuse piped input: \
    ssh, scp, sftp, rsync over ssh, su, gpg, passwd, restic. These fail or hang under plain \
    Bash because they open the terminal directly. Prompts macOS draws in a window (a Touch \
    ID or authorization dialog) are not on a terminal and cannot be answered from here.

Only programs that plausibly want the *user's own* password are eligible. Tools that want \
    a third party's credential (git, curl, docker, mysql, psql) are refused, because the \
    password would be sent somewhere it does not belong. If one is refused, say so; do not \
look for a way around it.

The prompt is detected by the terminal turning echo off, which works regardless of \
    wording or language. If a tool uses an unusual prompt, pass `prompt_pattern`: a Rust \
regular expression matched against the last line of output.

Only useful when the credential is the same password the tool wants.",
        "inputSchema": command_schema(
            "The command to run, as the current user.",
            "Why this is needed, in one sentence. Recorded in the audit log.",
            &json!({
                "prompt_pattern": {
                    "type": "string",
                    "description": "Optional regex for an unrecognised password prompt, e.g. \"(?i)vault passphrase\".",
                },
                "max_prompts": {
                    "type": "integer",
                    "minimum": 1,
                    "maximum": 3,
                    "description": "How many password prompts to answer. Defaults to 1. Raise it only when the command legitimately asks more than once (two ssh hops, say), never to retry a rejected password.",
                },
            }),
        ),
        "annotations": { "destructiveHint": true, "openWorldHint": true },
        "_meta": confirm_meta(confirm),
    })
}

fn mac_sudo_status() -> Value {
    json!({
        "name": "sudo_status",
        "title": "Check the credential broker",
        "description": "\
    Report whether a credential is stored, which keystore holds it, what policy is in \
    force, and whether Homebrew is here. Never returns the credential itself. Call this first \
    if a privileged call was refused, to find out why.",
        "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false },
        "annotations": { "readOnlyHint": true },
    })
}

fn omarchy_commands() -> Value {
    json!({
        "name": "omarchy_commands",
        "title": "Find Omarchy's command for a job",
        "description": "\
    Search the commands this Omarchy has: what each does, the arguments it takes, an \
    example, and whether it needs sudo. The list comes from Omarchy itself, so it is right for the \
installed version.

Call it with no arguments for the groups (pkg, theme, install, restart, toggle, setup, \
    hw, ...), then with `group` or a few words in `query` for the commands. Look here before \
    reaching for pacman, systemctl or a config file: Omarchy has its own command for most \
    system changes (packages, themes, fonts, optional software, hardware toggles, DNS, the \
    firewall, restarting its components) and using it keeps the system in the state its \
updates expect.

Commands marked [sudo] go through omarchy_run. The rest run with plain Bash as \
    `omarchy <words>`. Nothing is run by this tool, so it asks for no approval.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "query": { "type": "string", "description": "Words to look for in the command, its summary or its group, e.g. \"hybrid gpu\" or \"dns\". All must match." },
                "group": { "type": "string", "description": "Only this group, e.g. \"pkg\", \"install\", \"restart\"." },
                "sudo_only": { "type": "boolean", "description": "Only commands that need sudo." },
                "limit": { "type": "integer", "minimum": 1, "maximum": 100, "description": "How many to list. Defaults to 30." },
            },
            "additionalProperties": false,
        },
        "annotations": { "readOnlyHint": true },
    })
}

fn omarchy_run(confirm: bool) -> Value {
    json!({
        "name": "omarchy_run",
        "title": "Run an Omarchy command that needs sudo",
        "description": "\
    Run one of Omarchy's own commands on a real terminal, as the user, answering the sudo \
prompt it raises with the stored credential. You never see the password.

Use it for the commands omarchy_commands marks [sudo] (`omarchy update`, \
    `omarchy toggle hybrid gpu`, the `omarchy install ...` and `omarchy setup ...` families, \
    `omarchy plymouth ...`), which fail under plain Bash because sudo has no terminal to ask on. \
    An Omarchy command that does not need sudo runs fine with Bash; send it there.

Give the words that follow `omarchy`, one per element: [\"toggle\", \"hybrid\", \"gpu\"]. \
    They are passed as they are, with no shell in between, so nothing needs quoting and \
pipes or redirects are not available.

Commands that open a menu or ask questions cannot be answered from here and will time \
    out; look for the form that takes its answer as an argument. For packages use pkg.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "args": {
                    "type": "array",
                    "items": { "type": "string" },
                    "minItems": 1,
                    "description": "The words after `omarchy`, one per element, arguments included.",
                },
                "reason": { "type": "string", "description": "Why this is needed, in one sentence. Recorded in the audit log and shown to the user." },
                "max_prompts": {
                    "type": "integer",
                    "minimum": 1,
                    "maximum": 3,
                    "description": "How many sudo prompts to answer. Defaults to 1. Raise it only for a command that runs long enough for sudo to ask again.",
                },
                "cwd": { "type": "string" },
                "timeout_seconds": { "type": "integer", "minimum": 1, "maximum": 3600 },
            },
            "required": ["args", "reason"],
            "additionalProperties": false,
        },
        "annotations": { "destructiveHint": true, "openWorldHint": true },
        "_meta": confirm_meta(confirm),
    })
}

fn pkg(confirm: bool) -> Value {
    json!({
        "name": "pkg",
        "title": "Install or remove packages",
        "description": "\
    Install or remove packages the Omarchy way: `omarchy pkg add` for the official \
    repositories, `omarchy pkg aur add` for the AUR, `omarchy pkg drop` to remove. Packages already \
    in the wanted state are skipped, nothing asks for confirmation, and an install is \
verified afterwards. The sudo prompt is answered with the stored credential.

Use this instead of pacman or yay through sudo_run. Set `aur` only for a package that \
    is not in the official repositories (`pacman -Si <name>` finds nothing): AUR packages are \
    built on this machine from recipes anyone can publish, so say in `reason` which package \
    and why it has to be that one.

Names only: versions, groups, options and paths are refused. A system upgrade is not \
    this tool; that is `omarchy update` through omarchy_run.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "action": { "type": "string", "enum": ["add", "remove"] },
                "packages": {
                    "type": "array",
                    "items": { "type": "string" },
                    "minItems": 1,
                    "maxItems": 50,
                    "description": "Package names, one per element.",
                },
                "aur": { "type": "boolean", "description": "Install from the AUR instead of the official repositories. Ignored when removing." },
                "reason": { "type": "string", "description": "Why, in one sentence. Recorded in the audit log and shown to the user." },
                "timeout_seconds": { "type": "integer", "minimum": 1, "maximum": 3600, "description": "Defaults to 15 minutes, 30 for the AUR." },
            },
            "required": ["action", "packages", "reason"],
            "additionalProperties": false,
        },
        "annotations": { "destructiveHint": true, "openWorldHint": true },
        "_meta": confirm_meta(confirm),
    })
}

fn root_file(confirm: bool) -> Value {
    json!({
        "name": "root_file",
        "title": "Create or replace a root-owned file",
        "description": "\
    Write a file only root may write: a rule under /etc/udev/rules.d, a systemd unit, a \
    drop-in under /etc/sudoers.d, /etc/fstab, a script in /usr/local/bin. Give the whole new \
    content; the user is shown it before it is written.

It is staged beside the destination, checked by the tool that will read it where one \
    exists (visudo for sudoers, udevadm verify for udev rules, findmnt --verify for fstab, a \
    parser for .json), and moved into place in one step, so nothing ever reads half a file and \
    a file that fails its check changes nothing. The version it replaces is kept under \
    /var/backups/elevate. An existing file keeps its owner and mode unless `mode` says \
    otherwise; a new one is root:root 0644; sudoers files are always 0440.

Refused: the account databases (use usermod, passwd, gpasswd), anything under \
    /usr/share/omarchy (the next update replaces it; change ~/.config instead), and a \
directory that is not root's alone. The directory must exist.

Use this rather than a heredoc into tee through sudo_run. To change part of a file, read \
    it first and send the whole result.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "path": { "type": "string", "description": "Absolute path of the file." },
                "content": { "type": "string", "description": "The complete new content of the file." },
                "mode": { "type": "string", "description": "Octal permissions such as \"0755\". Omit to keep the existing file's, or 0644 for a new file." },
                "reason": { "type": "string", "description": "Why, in one sentence. Recorded in the audit log and shown to the user." },
            },
            "required": ["path", "content", "reason"],
            "additionalProperties": false,
        },
        "annotations": { "destructiveHint": true },
        "_meta": confirm_meta(confirm),
    })
}

fn sudo_run(confirm: bool) -> Value {
    json!({
        "name": "sudo_run",
        "title": "Run a command as root",
        "description": "\
    Run a shell command as root. The user's password is supplied automatically from \
    Omarchy's login keyring; you never see it. Use this for what the narrower tools do not cover: \
    systemctl, journalctl and other root-only logs, mounting, the firewall, udevadm, \
permissions.

First ask whether a narrower tool fits: an Omarchy command (omarchy_commands, then \
    omarchy_run), packages (pkg), or writing a file (root_file). Those show the user what is \
happening more plainly than a shell line does.

The whole `command` string runs under `sh -c` as root, so pipes, redirects and && work. \
    Do not prefix it with `sudo` yourself. Output is stdout and stderr combined, because the \
command runs on a real terminal.

Returns a non-zero `exit_code` rather than failing when the command itself fails; read \
    the output and respond to it. If authentication fails, the stored password is wrong, so \
    tell the user to run `boocode sudo setup` again rather than retrying.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "command": {
                    "type": "string",
                    "description": "The command to run as root, without a `sudo` prefix.",
                },
                "reason": {
                    "type": "string",
                    "description": "Why this needs root, in one sentence. Recorded in the audit log and shown to the user.",
                },
                "cwd": { "type": "string", "description": "Working directory. Defaults to the current one." },
                "timeout_seconds": { "type": "integer", "minimum": 1, "maximum": 3600 },
            },
            "required": ["command", "reason"],
            "additionalProperties": false,
        },
        "annotations": { "destructiveHint": true, "openWorldHint": true },
        "_meta": confirm_meta(confirm),
    })
}

fn run_with_password(confirm: bool) -> Value {
    json!({
        "name": "run_with_password",
        "title": "Run a command that prompts for a password",
        "description": "\
    Run a command as the current user on a real terminal, answering any password prompt with \
the stored credential. You never see the password.

Use this for tools that ask for a password themselves and refuse piped input: ssh, scp, \
    rsync-over-ssh, sftp, su, gpg, passwd, cryptsetup, openconnect, ansible (BECOME \
    password), smbclient, restic. These fail or hang under plain Bash because they open the \
terminal directly. For Omarchy's own commands use omarchy_run.

Only programs that plausibly want the *user's own* password are eligible. Tools that want \
    a third party's credential (git, curl, docker, mysql, psql) are refused, because the \
    password would be sent somewhere it does not belong. If one is refused, say so; do not \
look for a way around it.

The prompt is detected by the terminal turning echo off, which works regardless of \
    wording or language. If a tool uses an unusual prompt, pass `prompt_pattern`: a Rust \
regular expression matched against the last line of output.

Only useful when the credential is the same password the tool wants.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "command": { "type": "string", "description": "The command to run, as the current user." },
                "reason": { "type": "string", "description": "Why this is needed, in one sentence. Recorded in the audit log." },
                "prompt_pattern": {
                    "type": "string",
                    "description": "Optional regex for an unrecognised password prompt, e.g. \"(?i)vault passphrase\".",
                },
                "max_prompts": {
                    "type": "integer",
                    "minimum": 1,
                    "maximum": 3,
                    "description": "How many password prompts to answer. Defaults to 1. Raise it only when the command legitimately asks more than once (two ssh hops, say), never to retry a rejected password, which risks locking the account.",
                },
                "cwd": { "type": "string" },
                "timeout_seconds": { "type": "integer", "minimum": 1, "maximum": 3600 },
            },
            "required": ["command", "reason"],
            "additionalProperties": false,
        },
        "annotations": { "destructiveHint": true, "openWorldHint": true },
        "_meta": confirm_meta(confirm),
    })
}

fn sudo_status() -> Value {
    json!({
        "name": "sudo_status",
        "title": "Check the credential broker",
        "description": "\
    Report whether a credential is stored, which keystore holds it, what policy is in \
    force, and which Omarchy this is. Never returns the credential itself. Call this first if \
    a privileged call was refused, to find out why.",
        "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false },
        "annotations": { "readOnlyHint": true },
    })
}

fn sudo_revoke() -> Value {
    json!({
        "name": "sudo_revoke",
        "title": "Destroy the stored credential",
        "description": "\
    Immediately delete the stored credential from every keystore. Call this without waiting \
    for permission if the password has been exposed: printed into output, written to a file, \
    pasted into the conversation. Revoking is always safe: the worst case is the user runs \
    `boocode sudo setup` again. Also tell the user to change the password, because deleting our \
    copy does not un-expose it.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "reason": { "type": "string", "description": "What happened. Recorded in the audit log." },
            },
            "required": ["reason"],
            "additionalProperties": false,
        },
        "annotations": { "destructiveHint": true, "idempotentHint": true },
    })
}

fn sudo_audit() -> Value {
    json!({
        "name": "sudo_audit",
        "title": "Recent privileged actions",
        "description": "Show the most recent entries from the audit log: what ran, why, and whether it succeeded.",
        "inputSchema": {
            "type": "object",
            "properties": { "limit": { "type": "integer", "minimum": 1, "maximum": 200 } },
            "additionalProperties": false,
        },
        "annotations": { "readOnlyHint": true },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Both systems' tools, for the checks that hold for every one of them.
    fn everywhere(confirm: bool) -> Vec<Value> {
        let mut all = definitions_on(Platform::Omarchy, confirm);
        all.extend(definitions_on(Platform::Mac, confirm));
        all
    }

    #[test]
    fn tool_descriptions_fit_the_two_kilobyte_budget() {
        crate::testing::sandbox(|_| {
            for tool in definitions().into_iter().chain(everywhere(true)) {
                let name = tool["name"].as_str().unwrap();
                let len = tool["description"].as_str().unwrap().len();
                assert!(
                    len < 2048,
                    "{name} description is {len} bytes, over the 2 KiB cap"
                );
            }
        });
    }

    #[test]
    fn tool_names_are_valid_and_schemas_are_objects() {
        crate::testing::sandbox(|_| {
            for tool in definitions().into_iter().chain(everywhere(true)) {
                let name = tool["name"].as_str().unwrap();
                assert!(
                    name.chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-')),
                    "{name} has characters MCP does not allow in a tool name"
                );
                assert_eq!(tool["inputSchema"]["type"], "object", "{name}");
            }
        });
    }

    #[test]
    fn everything_that_can_change_the_system_asks_first() {
        crate::testing::sandbox(|_| {
            for tool in definitions() {
                let name = tool["name"].as_str().unwrap();
                let read_only = tool["annotations"]["readOnlyHint"] == true;
                let asks = tool["_meta"]["anthropic/requiresUserInteraction"] == true;
                // revoke only ever removes our own copy of the credential, and has
                // to work without waiting on anyone
                if read_only || name == "sudo_revoke" {
                    assert!(!asks, "{name} has no reason to interrupt");
                } else if Config::load().map_or(true, |c| c.policy.confirm_each_call) {
                    assert!(asks, "{name} can change the system without asking");
                }
            }
        });
    }

    /// The five that can change the system, in the order they are listed.
    const ASKING: [&str; 5] = [
        "omarchy_run",
        "pkg",
        "root_file",
        "sudo_run",
        "run_with_password",
    ];

    #[test]
    fn the_tools_are_these_nine_in_this_order() {
        let names: Vec<String> = definitions_on(Platform::Omarchy, true)
            .iter()
            .map(|tool| tool["name"].as_str().unwrap().to_string())
            .collect();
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

    #[test]
    fn a_mac_is_offered_seven_and_no_omarchy_tool() {
        let names: Vec<String> = definitions_on(Platform::Mac, true)
            .iter()
            .map(|tool| tool["name"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(
            names,
            [
                "pkg",
                "root_file",
                "sudo_run",
                "run_with_password",
                "sudo_status",
                "sudo_revoke",
                "sudo_audit",
            ]
        );
        for tool in definitions_on(Platform::Mac, true) {
            let text = tool.to_string().to_lowercase();
            for word in ["omarchy", "pacman", "aur", "/usr/share"] {
                assert!(!text.contains(word), "{}: {word}", tool["name"]);
            }
        }
        let pkg = &definitions_on(Platform::Mac, true)[0];
        assert!(pkg["description"]
            .as_str()
            .unwrap()
            .contains("rarely needs root"));
        assert!(pkg["inputSchema"]["properties"].get("cask").is_some());
    }

    #[test]
    fn approval_is_asked_for_exactly_when_the_setting_says_so() {
        for (confirm, meta) in [
            (true, json!({ "anthropic/requiresUserInteraction": true })),
            (false, json!({})),
        ] {
            for tool in everywhere(confirm) {
                let name = tool["name"].as_str().unwrap();
                if ASKING.contains(&name) {
                    assert_eq!(tool["_meta"], meta, "{name}");
                } else {
                    assert!(tool.get("_meta").is_none(), "{name} carries a `_meta`");
                }
            }
        }
    }

    #[test]
    fn each_tool_says_what_kind_of_tool_it_is() {
        for tool in everywhere(true) {
            let name = tool["name"].as_str().unwrap();
            let expected = match name {
                "omarchy_commands" | "sudo_status" | "sudo_audit" => {
                    json!({ "readOnlyHint": true })
                }
                "root_file" => json!({ "destructiveHint": true }),
                "sudo_revoke" => json!({ "destructiveHint": true, "idempotentHint": true }),
                _ => json!({ "destructiveHint": true, "openWorldHint": true }),
            };
            assert_eq!(tool["annotations"], expected, "{name}");
            assert!(tool["title"]
                .as_str()
                .is_some_and(|title| !title.is_empty()));
        }
    }

    #[test]
    fn every_schema_is_closed_and_names_what_it_requires() {
        for tool in everywhere(true) {
            let name = tool["name"].as_str().unwrap();
            let schema = &tool["inputSchema"];
            assert_eq!(schema["additionalProperties"], false, "{name}");
            let required = match name {
                "omarchy_run" => json!(["args", "reason"]),
                "pkg" => json!(["action", "packages", "reason"]),
                "root_file" => json!(["path", "content", "reason"]),
                "sudo_run" | "run_with_password" => json!(["command", "reason"]),
                "sudo_revoke" => json!(["reason"]),
                _ => Value::Null,
            };
            assert_eq!(schema["required"], required, "{name}");
            // Everything required is a property the schema describes.
            for key in required.as_array().into_iter().flatten() {
                let key = key.as_str().unwrap();
                assert!(schema["properties"].get(key).is_some(), "{name}: {key}");
            }
        }
    }
}
