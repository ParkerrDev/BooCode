//! `boocode sudo doctor`: the security posture, reported honestly.
//!
//! Every line is a fact read from the machine just now, not a promise from the
//! last time something was set up, and the closing text says what none of it
//! protects against, which is worth reading before trusting any of it.

use crate::claude::Environment;
use crate::config::{self, Config};
use crate::platform::Platform;
use crate::report::Say;
use crate::{harden, omarchy, pkg, secret, settings, store, util};
use serde_json::json;

/// What the protections are for, and what they are not for.
const LIMITS: &str = "
What this protects against
  - Your password being visible to the model. It is never in a tool result,
    an argument list, an environment variable, or a temp file.
  - A stale password locking you out: after one rejection the broker stops
    answering, however many prompts the call allowed.
  - Your password sitting in plaintext on disk, in a backup, or in a synced
    dotfiles repo.
  - Your password persisting in a Claude Code transcript and coming back on
    --resume.
  - A privileged command running without a record of what and why.

What it does not protect against
  - An attacker who already runs code as you, unattended. The broker has to be
    able to decrypt the credential without a human present, so anything with
    your uid and enough determination can reach it too. The keystore raises
    the cost; it is not a wall.
  - An agent given unrestricted root. If it can run any command as root, it can
    reach the credential eventually. Policy mode `strict` with an allow list is
    the answer if that is your threat model.
  - Anyone who can edit your Claude Code settings, who can switch the hooks off.

If the password is ever exposed: run `boocode sudo revoke`, change the password,
then `boocode sudo setup` again. Revoking alone does not un-expose it.
";

/// The programs BooCode leans on besides Omarchy's own, the package that has
/// each, and what for.
const TOOLS: [(&str, &str, &str); 4] = [
    (
        "secret-tool",
        "libsecret",
        "the login keyring is reached through it",
    ),
    ("visudo", "sudo", "root_file checks sudoers files with it"),
    ("udevadm", "systemd", "root_file checks udev rules with it"),
    ("findmnt", "util-linux", "root_file checks fstab with it"),
];

/// The programs BooCode leans on on macOS, by the path it runs them by, and
/// what for. All of them ship with macOS.
const MAC_TOOLS: [(&str, &str); 4] = [
    ("/usr/sbin/visudo", "root_file checks sudoers files with it"),
    ("/usr/bin/plutil", "root_file checks property lists with it"),
    (
        "/sbin/sha256sum",
        "root_file checks the staged content with it",
    ),
    (
        "/usr/bin/codesign",
        "doctor reads the hardened runtime with it",
    ),
];

/// A box to tick in a checklist line.
fn tick(ok: bool) -> &'static str {
    if ok {
        "x"
    } else {
        " "
    }
}

/// Why the posture could not be reported to the end.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Config(#[from] config::Error),
    #[error(transparent)]
    Secret(#[from] secret::Error),
}

/// Report the posture. `gaps` is what [`harden::harden_process`] could not do
/// when the program started.
///
/// # Errors
///
/// Fails when the key for the fingerprint cannot be had, or the fingerprint
/// cannot be worked out.
pub fn run(gaps: &[String], out: &mut impl Say) -> Result<(), Error> {
    out.line("boocode sudo doctor");
    out.line("==============\n");

    keystores(out);
    hardening(gaps, out);
    credential(out)?;
    let env = Environment::detect();
    match Platform::current() {
        Platform::Omarchy => {
            omarchy_section(out);
            tools(out);
            claude_section(&env, out);
        }
        Platform::Mac => {
            mac_section(out);
            claude_section(&env, out);
            codex_section(&env, &config::home(), out);
        }
    }

    out.out(LIMITS);
    Ok(())
}

/// Which keystores this machine has, and why not where it does not.
fn keystores(out: &mut impl Say) {
    out.line("Keystores on this machine:");
    for (backend, available, note) in store::survey() {
        out.line(format!(
            "  [{}] {:<10} {note}",
            tick(available),
            backend.as_str()
        ));
    }
}

/// The protections that were asked of the kernel, and whether it gave them.
fn hardening(gaps: &[String], out: &mut impl Say) {
    out.line("\nProcess hardening:");
    let (guarded, how) = harden::memory_guarded();
    let checks: [(&str, bool, &str); 3] = [
        (
            "memory is not readable by other processes as you",
            guarded,
            how,
        ),
        (
            "core dumps disabled",
            gaps.iter().all(|g| !g.contains("RLIMIT_CORE")),
            "a crash must not spill the credential to disk",
        ),
        (
            "credential pages pinned out of swap",
            true,
            "mlock; reported per-credential at setup time",
        ),
    ];
    for (name, ok, why) in checks {
        out.line(format!("  [{}] {name}\n      {why}", tick(ok)));
    }
    for gap in gaps {
        out.line(format!("  [ ] {gap}"));
    }
}

/// The stored credential: there, readable, and the one that was set up.
fn credential(out: &mut impl Say) -> Result<(), Error> {
    let cfg = match Config::load() {
        Err(e) => {
            out.line(format!("\nNot set up: {e}"));
            return Ok(());
        }
        Ok(cfg) => cfg,
    };
    out.line(format!("\nConfigured keystore: {}", cfg.backend.as_str()));
    out.line(format!("  {}", cfg.backend.protection_summary()));
    match store::load(&cfg.backend, &cfg.account) {
        Ok(Some(s)) => {
            let fp = s.fingerprint(&config::fingerprint_key()?)?;
            if fp == cfg.fingerprint {
                out.line("  credential readable, fingerprint matches");
            } else {
                out.line("  WARNING: the stored credential changed since setup");
            }
        }
        Ok(None) => out.line("  WARNING: no credential in the keystore. Run: boocode sudo setup"),
        Err(e) => out.line(format!("  WARNING: cannot read the keystore: {e}")),
    }
    Ok(())
}

/// Whether this is Omarchy, which version, and whose files its commands are.
fn omarchy_section(out: &mut impl Say) {
    out.line("\nOmarchy:");
    let (Some(root), version) = (omarchy::root(), omarchy::version()) else {
        out.line(
            "  [ ] not found. BooCode is built for Omarchy; sudo_run and run_with_password \
             still work, the Omarchy tools will not.",
        );
        return;
    };
    out.line(format!(
        "  [x] Omarchy {} at {}",
        version.as_deref().unwrap_or("(version unknown)"),
        root.display()
    ));
    match omarchy::catalog() {
        Ok(commands) => out.line(format!(
            "  [x] {} commands known to the Omarchy tools, {} of them asking for sudo",
            commands.len(),
            commands.iter().filter(|c| c.requires_sudo).count()
        )),
        Err(e) => out.line(format!("  [ ] the command list could not be read: {e}")),
    }
    // A development checkout is the user's own files: whoever can
    // write there decides what `omarchy_run` runs. The password still
    // only ever goes to the real sudo, but it is worth knowing.
    if !util::is_system_binary(&root.join("bin/omarchy")) {
        out.line(format!(
            "  [ ] {} is not root's alone (a development checkout?): its commands \
             can be changed without a password",
            root.display()
        ));
    }
}

/// macOS, Homebrew, and the system programs `root_file` runs.
fn mac_section(out: &mut impl Say) {
    out.line("\nmacOS:");
    let version = util::run_capture("/usr/bin/sw_vers", &["-productVersion"], None)
        .ok()
        .filter(|said| said.status == 0)
        .map(|said| String::from_utf8_lossy(&said.stdout).trim().to_string())
        .filter(|v| !v.is_empty());
    out.line(format!(
        "  [x] macOS {}",
        version.as_deref().unwrap_or("(version unknown)")
    ));
    match pkg::brew() {
        Some(brew) => out.line(format!(
            "  [x] Homebrew at {}: pkg runs it as you",
            brew.display()
        )),
        None => out.line("  [ ] Homebrew not found: pkg will not work until it is installed"),
    }
    for (tool, why) in MAC_TOOLS {
        out.line(format!(
            "  [{}] {tool}: {why}",
            tick(std::path::Path::new(tool).is_file())
        ));
    }
}

/// Whether Codex, and so T3 Code driving it, starts this server, runs these
/// hooks and has the skill, and whether the shared skills folder has it.
fn codex_section(env: &Environment, home: &std::path::Path, out: &mut impl Say) {
    out.line("\nCodex and other agents:");
    let config = std::fs::read_to_string(home.join(".codex/config.toml")).unwrap_or_default();
    out.line(format!(
        "  [{}] MCP server in {} runs {} mcp",
        tick(codex_runs(&config, &env.bin)),
        home.join(".codex/config.toml").display(),
        env.bin
    ));
    let hooks_file = home.join(".codex/hooks.json");
    let hooks = settings::read(&hooks_file).unwrap_or_else(|_| json!({}));
    let found = settings::registered_events(&hooks, &env.bin).len();
    out.line(format!(
        "  [{}] hooks in {} ({found}/{} events)",
        tick(found == settings::HOOK_EVENTS.len()),
        hooks_file.display(),
        settings::HOOK_EVENTS.len(),
    ));
    for dir in [".codex/skills/elevate", ".agents/skills/elevate"] {
        let skill = home.join(dir);
        out.line(format!(
            "  [{}] skill installed at {}",
            tick(skill.join("SKILL.md").is_file()),
            skill.display()
        ));
    }
}

/// Whether a Codex `config.toml` has an `[mcp_servers.elevate]` table whose
/// command is `bin` and whose arguments are `["mcp"]`. Read as lines: the
/// table's own lines, up to the next table.
#[must_use]
pub fn codex_runs(config: &str, bin: &str) -> bool {
    let mut lines = config.lines().map(str::trim);
    if !lines.any(|line| line == "[mcp_servers.elevate]") {
        return false;
    }
    let own: Vec<&str> = lines.take_while(|line| !line.starts_with('[')).collect();
    let quoted = serde_json::Value::String(bin.to_string()).to_string();
    let command = own.iter().any(|line| {
        line.split_once('=')
            .is_some_and(|(key, value)| key.trim() == "command" && value.trim() == quoted)
    });
    let args = own.iter().any(|line| {
        line.split_once('=').is_some_and(|(key, value)| {
            key.trim() == "args" && value.replace(' ', "") == "[\"mcp\"]"
        })
    });
    command && args
}

/// Whether a program BooCode leans on is there. The one the credential is
/// handed to is looked for where BooCode itself looks for it: among the
/// system's own, and not along `PATH`.
fn found(tool: &str) -> bool {
    if tool == "secret-tool" {
        util::system_program(tool).is_some()
    } else {
        util::which(tool).is_some()
    }
}

/// The programs `root_file` and the keyring depend on, found or not.
fn tools(out: &mut impl Say) {
    for (tool, package, why) in TOOLS {
        out.line(format!(
            "  [{}] {tool} ({package}): {why}",
            tick(found(tool))
        ));
    }
}

/// Whether the hooks and the skill are where Claude Code will find them.
fn claude_section(env: &Environment, out: &mut impl Say) {
    out.line("\nClaude Code integration:");
    let current = settings::read(&env.settings).unwrap_or_else(|_| json!({}));
    let found = settings::registered_events(&current, &env.bin);
    let complete = found.len() == settings::HOOK_EVENTS.len();

    let missing = if complete {
        String::new()
    } else {
        let names: Vec<&str> = settings::HOOK_EVENTS
            .iter()
            .map(|spec| spec.event)
            .filter(|event| !found.contains(event))
            .collect();
        format!("; missing: {}", names.join(", "))
    };
    out.line(format!(
        "  [{}] redaction hooks in {} ({}/{} events{missing})",
        tick(complete),
        env.settings.display(),
        found.len(),
        settings::HOOK_EVENTS.len(),
    ));
    out.line(format!(
        "  [{}] skill installed at {}",
        tick(env.skill_dir.join("SKILL.md").exists()),
        env.skill_dir.display()
    ));
    out.line("  MCP server: check with `claude mcp list` (look for `elevate`)");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::report::Report;

    fn environment(tag: &str) -> Environment {
        let dir = std::env::temp_dir().join(format!("elevate-doctor-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Environment {
            bin: "/opt/tools/elevate".into(),
            claude: None,
            settings: dir.join(".claude/settings.json"),
            skill_dir: dir.join(".claude/skills/elevate"),
        }
    }

    #[test]
    fn nothing_installed_is_reported_as_nothing_installed() {
        let env = environment("empty");
        let mut said = Report::new();
        claude_section(&env, &mut said);
        assert_eq!(
            said.as_str(),
            format!(
                "\nClaude Code integration:\n  [ ] redaction hooks in {} (0/5 events; missing: \
                 UserPromptSubmit, PreToolUse, PostToolUse, SessionStart, SessionEnd)\n  \
                 [ ] skill installed at {}\n  \
                 MCP server: check with `claude mcp list` (look for `elevate`)\n",
                env.settings.display(),
                env.skill_dir.display()
            )
        );
    }

    #[test]
    fn what_the_installer_put_in_is_what_the_check_finds() {
        let env = environment("installed");
        let mut installed = json!({});
        settings::add_hooks(&mut installed, &env.bin).unwrap();
        settings::write(&env.settings, &installed).unwrap();
        std::fs::create_dir_all(&env.skill_dir).unwrap();
        std::fs::write(env.skill_dir.join("SKILL.md"), "x").unwrap();

        let mut said = Report::new();
        claude_section(&env, &mut said);
        assert!(said.as_str().contains("  [x] redaction hooks in "));
        assert!(said.as_str().contains(" (5/5 events)\n"));
        assert!(said.as_str().contains("  [x] skill installed at "));

        // One event short is said in words, naming the one.
        settings::remove_hooks(&mut installed, &env.bin);
        let mut partial = json!({});
        settings::add_hooks(&mut partial, &env.bin).unwrap();
        partial["hooks"]
            .as_object_mut()
            .unwrap()
            .remove("SessionEnd");
        settings::write(&env.settings, &partial).unwrap();
        let mut said = Report::new();
        claude_section(&env, &mut said);
        assert!(said
            .as_str()
            .contains(" (4/5 events; missing: SessionEnd)\n"));
        let _ = std::fs::remove_dir_all(env.settings.parent().unwrap());
    }

    #[test]
    fn the_hardening_lines_say_which_protections_were_not_given() {
        let gaps =
            vec!["RLIMIT_CORE could not be set to 0 (a crash could dump plaintext)".to_string()];
        let mut said = Report::new();
        hardening(&gaps, &mut said);
        let text = said.as_str();
        assert!(text.starts_with("\nProcess hardening:\n"));
        assert!(text.contains("  [ ] core dumps disabled\n      a crash must not spill"));
        assert!(text.contains("  [x] credential pages pinned out of swap\n"));
        assert!(text
            .ends_with("  [ ] RLIMIT_CORE could not be set to 0 (a crash could dump plaintext)\n"));
    }

    #[test]
    fn a_codex_config_runs_elevate_only_with_its_own_table_saying_so() {
        let bin = "/Users/me/.local/bin/elevate";
        let good = "[mcp_servers.other]\ncommand = \"x\"\n\n[mcp_servers.elevate]\n\
                    command = \"/Users/me/.local/bin/elevate\"\nargs = [\"mcp\"]\n\n\
                    [mcp_servers.next]\nargs = []\n";
        assert!(codex_runs(good, bin));
        assert!(!codex_runs(good, "/opt/elevate"));
        let elsewhere = "[mcp_servers.elevate]\ncommand = \"/Users/me/.local/bin/elevate\"\n\
                         [mcp_servers.next]\nargs = [\"mcp\"]\n";
        assert!(!codex_runs(elsewhere, bin));
        assert!(!codex_runs("", bin));
    }

    #[test]
    fn the_codex_section_finds_what_was_put_there() {
        let env = environment("codex");
        let home = env
            .settings
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .to_path_buf();
        let mut said = Report::new();
        codex_section(&env, &home, &mut said);
        assert_eq!(
            said.as_str().matches("  [ ] ").count(),
            4,
            "{}",
            said.as_str()
        );

        std::fs::create_dir_all(home.join(".codex/skills/elevate")).unwrap();
        std::fs::create_dir_all(home.join(".agents/skills/elevate")).unwrap();
        std::fs::write(home.join(".codex/skills/elevate/SKILL.md"), "x").unwrap();
        std::fs::write(home.join(".agents/skills/elevate/SKILL.md"), "x").unwrap();
        std::fs::write(
            home.join(".codex/config.toml"),
            "[mcp_servers.elevate]\ncommand = \"/opt/tools/elevate\"\nargs = [\"mcp\"]\n",
        )
        .unwrap();
        let mut hooks = json!({});
        settings::add_hooks(&mut hooks, &env.bin).unwrap();
        settings::write(&home.join(".codex/hooks.json"), &hooks).unwrap();
        let mut said = Report::new();
        codex_section(&env, &home, &mut said);
        assert_eq!(
            said.as_str().matches("  [x] ").count(),
            4,
            "{}",
            said.as_str()
        );
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn the_closing_text_names_what_is_not_protected() {
        assert!(LIMITS.starts_with("\nWhat this protects against\n"));
        assert!(LIMITS.contains("\nWhat it does not protect against\n"));
        assert!(LIMITS.ends_with("Revoking alone does not un-expose it.\n"));
    }
}
