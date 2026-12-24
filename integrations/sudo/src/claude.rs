//! Registering BooCode with Claude Code: the MCP server, the hooks, and the
//! skill that tells the agent how to use them.
//!
//! `boocode sudo install-claude` does all three and `boocode sudo uninstall-claude`
//! undoes them. The stored credential is not part of either.

use crate::platform::Platform;
use crate::report::Say;
use crate::settings;
use crate::util;
use serde_json::Value;
use std::path::PathBuf;

/// The skill, as it ships for Omarchy. `{{ELEVATE_BIN}}` in it is where this
/// program is.
const SKILL: &str = include_str!("../skill/SKILL.md");

/// The same skill for macOS: Homebrew, the Keychain, and no Omarchy tools.
const SKILL_MAC: &str = include_str!("../skill/SKILL-macos.md");

/// The skill for `platform`, with `bin` put where it names this program.
#[must_use]
pub fn skill(platform: Platform, bin: &str) -> String {
    let text = match platform {
        Platform::Omarchy => SKILL,
        Platform::Mac => SKILL_MAC,
    };
    text.replace("{{ELEVATE_BIN}}", bin)
}

/// Why BooCode could not be registered with Claude Code, or taken out again.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("cannot run claude: {0}")]
    Run(std::io::Error),
    #[error(transparent)]
    Settings(#[from] settings::Error),
    #[error("cannot create {}: {why}", .path.display())]
    SkillDir { path: PathBuf, why: std::io::Error },
    #[error("cannot write the skill: {0}")]
    SkillWrite(std::io::Error),
}

/// Where everything is: this program, the `claude` command, and the two places
/// in Claude Code's own directory that BooCode writes to.
#[derive(Debug, Clone)]
pub struct Environment {
    /// Where this program is, as the hooks and the server will call it.
    pub bin: String,
    /// The `claude` command, when it is on `PATH`.
    pub claude: Option<String>,
    /// The user's Claude Code settings file.
    pub settings: PathBuf,
    /// Where the skill goes.
    pub skill_dir: PathBuf,
}

impl Environment {
    /// Look around: this process, `PATH`, and the home directory.
    #[must_use]
    pub fn detect() -> Self {
        Self {
            bin: current_binary(),
            claude: util::which("claude"),
            settings: settings::path(),
            skill_dir: settings::skill_dir(),
        }
    }
}

/// The program the places outside BooCode call back: `elevate`, the name they
/// have always used, which BooCode installs beside its own and which runs
/// `boocode sudo`.
#[must_use]
pub fn current_binary() -> String {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|dir| dir.join("elevate")))
        .filter(|p| p.exists())
        .or_else(|| util::which("elevate").map(PathBuf::from))
        .map_or_else(
            || "elevate".to_string(),
            |p| p.to_string_lossy().into_owned(),
        )
}

/// `boocode sudo install-claude`.
///
/// # Errors
///
/// Fails when `claude` cannot be run, when the settings cannot be read, parsed
/// or written, or when the skill cannot be written.
pub fn install(out: &mut impl Say) -> Result<(), Error> {
    install_in(&Environment::detect(), out)
}

/// `boocode sudo uninstall-claude`.
///
/// # Errors
///
/// Fails when the settings cannot be read, parsed or written.
pub fn uninstall(out: &mut impl Say) -> Result<(), Error> {
    uninstall_in(&Environment::detect(), out)
}

/// [`install`] somewhere other than where this process is.
///
/// # Errors
///
/// Fails when `claude` cannot be run, when the settings cannot be read, parsed
/// or written, or when the skill cannot be written.
pub fn install_in(env: &Environment, out: &mut impl Say) -> Result<(), Error> {
    register_server(env, out)?;
    install_hooks(env, out)?;
    install_skill(env, out)?;
    out.line("\nDone. Restart Claude Code (or run /reload) to pick this up.");
    Ok(())
}

/// [`uninstall`] somewhere other than where this process is.
///
/// # Errors
///
/// Fails when the settings cannot be read, parsed or written.
pub fn uninstall_in(env: &Environment, out: &mut impl Say) -> Result<(), Error> {
    if let Some(claude) = &env.claude {
        // Removing a server that was never registered is not a failure, and
        // the line below is said either way, as it always was.
        let _ = util::run_capture(claude, &["mcp", "remove", "elevate", "-s", "user"], None);
        out.line("removed the MCP server");
    }

    let mut current = settings::read(&env.settings)?;
    settings::remove_hooks(&mut current, &env.bin);
    settings::write(&env.settings, &current)?;
    out.line(format!("removed the hooks from {}", env.settings.display()));

    // A skill directory that is not there, or will not go, leaves nothing for
    // this to do about it.
    let _ = std::fs::remove_dir_all(&env.skill_dir);
    out.line("removed the skill");
    out.line("\nThe stored credential is untouched. Run `boocode sudo revoke` to destroy it.");
    Ok(())
}

/// Register the MCP server, if there is a `claude` to register it with.
fn register_server(env: &Environment, out: &mut impl Say) -> Result<(), Error> {
    let bin = &env.bin;
    // MCP servers live in ~/.claude.json under a shape that has changed
    // before, so let the CLI own it rather than editing the file ourselves.
    let Some(claude) = &env.claude else {
        out.line("`claude` is not on PATH; register the server yourself:");
        out.line(format!("  claude mcp add -s user elevate -- {bin} mcp"));
        return Ok(());
    };
    // Out with any earlier registration first, so that this one replaces it;
    // there may be none, and then the CLI's complaint is not ours to pass on.
    let _ = util::run_capture(claude, &["mcp", "remove", "elevate", "-s", "user"], None);
    let added = util::run_capture(
        claude,
        &["mcp", "add", "-s", "user", "elevate", "--", bin, "mcp"],
        None,
    )
    .map_err(Error::Run)?;
    if added.status == 0 {
        out.line("registered the MCP server (user scope)");
    } else {
        out.line(format!(
            "could not register the MCP server: {}",
            String::from_utf8_lossy(&added.stderr).trim()
        ));
        out.line(format!(
            "  run this yourself:  claude mcp add -s user elevate -- {bin} mcp"
        ));
    }
    Ok(())
}

/// Put the five hooks into the settings, keeping a copy of what was there.
fn install_hooks(env: &Environment, out: &mut impl Say) -> Result<(), Error> {
    let mut current: Value = settings::read(&env.settings)?;
    settings::backup(&env.settings, &current)?;
    settings::add_hooks(&mut current, &env.bin)?;
    settings::write(&env.settings, &current)?;
    out.line(format!(
        "installed {} hooks into {}",
        settings::HOOK_EVENTS.len(),
        env.settings.display()
    ));
    Ok(())
}

/// Install the skill, with this program's path filled in.
fn install_skill(env: &Environment, out: &mut impl Say) -> Result<(), Error> {
    let dir = &env.skill_dir;
    std::fs::create_dir_all(dir).map_err(|why| Error::SkillDir {
        path: dir.clone(),
        why,
    })?;
    let body = skill(Platform::current(), &env.bin);
    std::fs::write(dir.join("SKILL.md"), body).map_err(Error::SkillWrite)?;
    out.line(format!("installed the skill into {}", dir.display()));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::report::Report;
    use std::os::unix::fs::PermissionsExt as _;

    /// A directory of its own, with a `claude` in it that writes down what it
    /// was asked and answers with `status`.
    fn world(tag: &str, status: i32, complaint: &str) -> (Environment, PathBuf) {
        let dir = std::env::temp_dir().join(format!("elevate-claude-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join("asked");
        let fake = dir.join("claude");
        std::fs::write(
            &fake,
            format!(
                "#!/bin/sh\necho \"$*\" >>'{}'\n[ \"$2\" = add ] && echo '{complaint}' >&2\n\
                 [ \"$2\" = add ] && exit {status}\nexit 0\n",
                log.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        // A process another test starts can hold the new file open for a
        // moment, and until it lets go the file cannot be run.
        for _ in 0..100 {
            if std::process::Command::new(&fake).status().is_ok() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let _ = std::fs::remove_file(&log);
        let env = Environment {
            bin: "/opt/tools/elevate".into(),
            claude: Some(fake.to_string_lossy().into_owned()),
            settings: dir.join("home/.claude/settings.json"),
            skill_dir: dir.join("home/.claude/skills/elevate"),
        };
        (env, dir)
    }

    #[test]
    fn installing_registers_the_server_the_hooks_and_the_skill() {
        let (env, dir) = world("install", 0, "");
        let mut said = Report::new();
        install_in(&env, &mut said).unwrap();

        let settings_path = env.settings.display();
        let skill_path = env.skill_dir.display();
        assert_eq!(
            said.as_str(),
            format!(
                "registered the MCP server (user scope)\n\
                 installed 5 hooks into {settings_path}\n\
                 installed the skill into {skill_path}\n\
                 \nDone. Restart Claude Code (or run /reload) to pick this up.\n"
            )
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("asked")).unwrap(),
            "mcp remove elevate -s user\nmcp add -s user elevate -- /opt/tools/elevate mcp\n"
        );
        let written = settings::read(&env.settings).unwrap();
        assert_eq!(
            settings::registered_events(&written, &env.bin).len(),
            settings::HOOK_EVENTS.len()
        );
        let skill = std::fs::read_to_string(env.skill_dir.join("SKILL.md")).unwrap();
        assert!(skill.contains("/opt/tools/elevate"));
        assert!(!skill.contains("{{ELEVATE_BIN}}"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn each_system_gets_its_own_skill_and_the_mac_one_names_no_omarchy_tool() {
        let linux = skill(Platform::Omarchy, "/opt/tools/elevate");
        let mac = skill(Platform::Mac, "/opt/tools/elevate");
        assert!(linux.contains("`omarchy_run`"));
        assert!(mac.contains("Homebrew"));
        for omarchy in [
            "omarchy_run",
            "omarchy_commands",
            "pacman",
            "/usr/share/omarchy",
        ] {
            assert!(!mac.contains(omarchy), "the macOS skill mentions {omarchy}");
        }
        for text in [&linux, &mac] {
            assert!(text.starts_with("---\nname: elevate\ndescription: "));
            assert!(text.contains("/opt/tools/elevate setup"));
            assert!(!text.contains("{{ELEVATE_BIN}}"));
            assert!(!text.contains('\u{2014}') && !text.contains('\u{2013}'));
        }
    }

    #[test]
    fn a_registration_that_fails_says_so_and_the_rest_goes_ahead() {
        let (env, dir) = world("fails", 3, "already exists");
        let mut said = Report::new();
        install_in(&env, &mut said).unwrap();
        assert!(said.as_str().starts_with(
            "could not register the MCP server: already exists\n  run this yourself:  \
             claude mcp add -s user elevate -- /opt/tools/elevate mcp\ninstalled 5 hooks into "
        ));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn without_a_claude_command_the_person_is_told_what_to_run() {
        let (mut env, dir) = world("noclaude", 0, "");
        env.claude = None;
        let mut said = Report::new();
        install_in(&env, &mut said).unwrap();
        assert!(said.as_str().starts_with(
            "`claude` is not on PATH; register the server yourself:\n  claude mcp add -s user \
             elevate -- /opt/tools/elevate mcp\ninstalled 5 hooks into "
        ));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn uninstalling_takes_out_what_installing_put_in_and_nothing_else() {
        let (env, dir) = world("uninstall", 0, "");
        settings::write(
            &env.settings,
            &serde_json::json!({"model": "x", "hooks": {"Stop": [{"hooks": []}]}}),
        )
        .unwrap();
        install_in(&env, &mut Report::new()).unwrap();

        let mut said = Report::new();
        uninstall_in(&env, &mut said).unwrap();
        assert_eq!(
            said.as_str(),
            format!(
                "removed the MCP server\nremoved the hooks from {}\nremoved the skill\n\
                 \nThe stored credential is untouched. Run `boocode sudo revoke` to destroy it.\n",
                env.settings.display()
            )
        );
        assert_eq!(
            settings::read(&env.settings).unwrap(),
            serde_json::json!({"model": "x", "hooks": {"Stop": [{"hooks": []}]}})
        );
        assert!(!env.skill_dir.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_that_are_not_json_stop_the_install_before_anything_is_changed() {
        let (env, dir) = world("badjson", 0, "");
        std::fs::create_dir_all(env.settings.parent().unwrap()).unwrap();
        std::fs::write(&env.settings, "{ nope").unwrap();
        let mut said = Report::new();
        let error = install_in(&env, &mut said).unwrap_err();
        assert!(error.to_string().contains("is not valid JSON"), "{error}");
        // The server had been registered by then; the settings were not touched.
        assert!(said.as_str().starts_with("registered the MCP server"));
        assert_eq!(std::fs::read_to_string(&env.settings).unwrap(), "{ nope");
        assert!(!env.skill_dir.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
