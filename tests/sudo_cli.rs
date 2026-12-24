//! The command line as a person, or Claude Code, meets it: the built program
//! run as `boocode sudo` in a child process, in a home directory of its own.
//!
//! The child has no environment but the two variables that say where its files
//! are, so it finds no `secret-tool`, no `claude` and no real configuration,
//! and none of these runs can touch the keyring, `sudo`, or anything under the
//! real `~/.config/elevate` or `~/.local/state/elevate`. The commands that
//! would be dangerous even so (`run`, `mcp`, `setup`, `revoke`, `policy`) are
//! not run here at all; the library's own tests cover them in-process.

use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt as _;

mod harness {
    use anyhow::Context as _;
    use std::ffi::OsStr;
    use std::io::Write as _;
    use std::path::PathBuf;
    use std::process::{Command, Output, Stdio};

    /// A home directory that belongs to one test, and the program run in it.
    pub struct Home {
        pub dir: PathBuf,
    }

    impl Home {
        pub fn new(tag: &str) -> anyhow::Result<Self> {
            let dir =
                std::env::temp_dir().join(format!("elevate-cli-{tag}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir)?;
            Ok(Self { dir })
        }

        pub fn state(&self) -> PathBuf {
            self.dir.join("elevate")
        }

        /// Run the program with `args`, hand it `stdin`, and wait for it.
        pub fn boocode(&self, args: &[&OsStr], stdin: &[u8]) -> anyhow::Result<Output> {
            let mut child = Command::new(env!("CARGO_BIN_EXE_omarchycode"))
                .arg("sudo")
                .args(args)
                .env_clear()
                .env("HOME", &self.dir)
                .env("ELEVATE_HOME", self.state())
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()?;
            child.stdin.take().context("no pipe")?.write_all(stdin)?;
            Ok(child.wait_with_output()?)
        }

        pub fn run(&self, args: &[&str], stdin: &[u8]) -> anyhow::Result<Output> {
            let args: Vec<&OsStr> = args.iter().map(OsStr::new).collect();
            self.boocode(&args, stdin)
        }
    }

    impl Drop for Home {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    pub fn text(bytes: &[u8]) -> String {
        String::from_utf8_lossy(bytes).into_owned()
    }
}

use harness::{Home, text};

#[test]
fn no_arguments_and_help_say_the_same_thing_and_it_names_the_version() -> anyhow::Result<()> {
    let home = Home::new("help")?;
    let expected = boocode_sudo::usage::help();
    for args in [&[][..], &["help"], &["--help"], &["-h"]] {
        let out = home.run(args, b"")?;
        assert_eq!(text(&out.stdout), expected, "{args:?}");
        assert_eq!(text(&out.stderr), "", "{args:?}");
        assert_eq!(out.status.code(), Some(0), "{args:?}");
    }
    assert!(expected.starts_with("boocode sudo 0."));
    Ok(())
}

#[test]
fn the_version_is_one_line() -> anyhow::Result<()> {
    let home = Home::new("version")?;
    for flag in ["version", "--version", "-V"] {
        let out = home.run(&[flag], b"")?;
        let said = text(&out.stdout);
        assert!(said.starts_with("boocode sudo 0.") && said.lines().count() == 1);
        assert_eq!(out.status.code(), Some(0));
    }
    Ok(())
}

#[test]
fn a_command_it_does_not_know_is_an_error_that_points_at_help() -> anyhow::Result<()> {
    let home = Home::new("unknown")?;
    let out = home.run(&["frobnicate"], b"")?;
    assert_eq!(text(&out.stdout), "");
    assert_eq!(
        text(&out.stderr),
        "BooCode: unknown command \"frobnicate\". Run `boocode sudo help` for the list.\n"
    );
    assert_eq!(out.status.code(), Some(1));
    Ok(())
}

#[test]
fn an_argument_that_is_not_text_is_turned_away() -> anyhow::Result<()> {
    let home = Home::new("bytes")?;
    let out = home.boocode(&[OsStr::from_bytes(b"\xff\xfe")], b"")?;
    assert_eq!(
        text(&out.stderr),
        "BooCode: an argument is not valid UTF-8\n"
    );
    assert_eq!(out.status.code(), Some(1));
    Ok(())
}

#[test]
fn with_nothing_set_up_the_hooks_say_nothing_and_let_everything_through() -> anyhow::Result<()> {
    let home = Home::new("hooks")?;
    let payload = br#"{"hook_event_name":"PostToolUse","tool_name":"Bash","tool_input":{"command":"ls"},"tool_response":{"stdout":"x"},"prompt":"hi"}"#;
    for hook in [
        "pre-tool-use",
        "post-tool-use",
        "user-prompt-submit",
        "session-start",
        "session-end",
    ] {
        let out = home.run(&["hook", hook], payload)?;
        assert_eq!(text(&out.stdout), "", "{hook}");
        assert_eq!(text(&out.stderr), "", "{hook}");
        assert_eq!(out.status.code(), Some(0), "{hook}");
    }
    // Nor does one that is sent something unreadable.
    let out = home.run(&["hook", "pre-tool-use"], b"\xff\xfe not json")?;
    assert_eq!(
        (text(&out.stdout), out.status.code()),
        (String::new(), Some(0))
    );
    Ok(())
}

#[test]
fn a_hook_that_does_not_exist_is_an_error() -> anyhow::Result<()> {
    let home = Home::new("nohook")?;
    let out = home.run(&["hook", "bogus"], b"")?;
    assert_eq!(text(&out.stderr), "BooCode: unknown hook \"bogus\"\n");
    assert_eq!(out.status.code(), Some(1));

    let out = home.run(&["hook"], b"")?;
    assert_eq!(
        text(&out.stderr),
        "BooCode: usage: boocode sudo hook <pre-tool-use|post-tool-use|user-prompt-submit|\
         session-start|session-end>\n"
    );
    assert_eq!(out.status.code(), Some(1));
    Ok(())
}

#[test]
fn with_nothing_set_up_the_scrub_filter_passes_every_byte_through() -> anyhow::Result<()> {
    let home = Home::new("scrub")?;
    let input: &[u8] = b"plain text\n\xff\xfe\x00 and bytes that are not text\n";
    for flags in [
        &[][..],
        &["--detect"],
        &["--paranoid"],
        &["--paranoid", "--detect"],
    ] {
        let mut args = vec!["scrub"];
        args.extend_from_slice(flags);
        let out = home.run(&args, input)?;
        assert_eq!(out.stdout, input, "{flags:?}");
        assert_eq!(text(&out.stderr), "", "{flags:?}");
        assert_eq!(out.status.code(), Some(0), "{flags:?}");
    }
    Ok(())
}

#[test]
fn the_audit_listing_shows_the_last_entries_or_says_there_are_none() -> anyhow::Result<()> {
    let home = Home::new("audit")?;
    let log = home.state().join("audit.log");

    let out = home.run(&["audit"], b"")?;
    assert_eq!(
        text(&out.stdout),
        format!("No audit entries yet ({}).\n", log.display())
    );
    assert_eq!(out.status.code(), Some(0));

    std::fs::create_dir_all(home.state())?;
    let lines: Vec<String> = (1..=40)
        .map(|n| format!("{{\"event\":\"n{n}\"}}"))
        .collect();
    std::fs::write(&log, format!("{}\n\n", lines.join("\n")))?;

    let shown = |args: &[&str]| anyhow::Ok(text(&home.run(args, b"")?.stdout));
    // Thirty, newest last, when it is not told.
    assert_eq!(
        shown(&["audit"])?,
        format!("{}\n", lines.get(10..).unwrap_or_default().join("\n"))
    );
    assert_eq!(
        shown(&["audit", "-n", "2"])?,
        format!("{}\n", lines.get(38..).unwrap_or_default().join("\n"))
    );
    assert_eq!(
        shown(&["audit", "--lines", "1"])?,
        format!("{}\n", lines.last().map_or("", String::as_str))
    );
    // A number that is not one is as good as none.
    assert_eq!(shown(&["audit", "-n", "many"])?, shown(&["audit"])?);
    assert_eq!(shown(&["audit", "-n"])?, shown(&["audit"])?);
    Ok(())
}

#[test]
fn commands_that_need_a_credential_say_that_nothing_is_set_up() -> anyhow::Result<()> {
    let home = Home::new("unset")?;
    let status = home.run(&["status"], b"")?;
    assert_eq!(text(&status.stdout), "");
    assert_eq!(
        text(&status.stderr),
        "BooCode: BooCode has no saved sudo password yet. Run: boocode sudo setup\n"
    );
    assert_eq!(status.status.code(), Some(1));

    let usage = home.run(&["scrub-transcript"], b"")?;
    assert_eq!(
        text(&usage.stderr),
        "BooCode: usage: boocode sudo scrub-transcript [--all] [--dry-run] [FILE...]\n"
    );
    assert_eq!(usage.status.code(), Some(1));

    let all = home.run(&["scrub-transcript", "--all"], b"")?;
    assert_eq!(
        text(&all.stderr),
        "BooCode: BooCode has no saved sudo password yet. Run: boocode sudo setup\n"
    );
    assert_eq!(all.status.code(), Some(1));
    Ok(())
}

#[test]
fn registering_with_claude_code_and_taking_it_out_again_touches_only_the_home_it_is_given()
-> anyhow::Result<()> {
    let home = Home::new("claude")?;
    // Without the link beside the program, the name alone is what is called.
    let binary = std::path::Path::new("elevate");
    let settings = home.dir.join(".claude/settings.json");
    let skill = home.dir.join(".claude/skills/elevate");

    let out = home.run(&["install-claude"], b"")?;
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        format!(
            "`claude` is not on PATH; register the server yourself:\n  \
             claude mcp add -s user elevate -- {bin} mcp\n\
             installed 5 hooks into {settings}\n\
             installed the skill into {skill}\n\
             \nDone. Restart Claude Code (or run /reload) to pick this up.\n",
            bin = binary.display(),
            settings = settings.display(),
            skill = skill.display()
        )
    );
    let written = std::fs::read_to_string(&settings)?;
    assert!(written.contains(&format!(
        "\"command\": \"\\\"{}\\\" hook pre-tool-use\"",
        binary.display()
    )));
    assert!(skill.join("SKILL.md").is_file());

    // Doing it again leaves one of each.
    let again = home.run(&["install-claude"], b"")?;
    assert_eq!(again.status.code(), Some(0));
    assert_eq!(std::fs::read_to_string(&settings)?, written);

    let out = home.run(&["uninstall-claude"], b"")?;
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        format!(
            "removed the hooks from {}\nremoved the skill\n\
             \nThe stored credential is untouched. Run `boocode sudo revoke` to destroy it.\n",
            settings.display()
        )
    );
    assert!(!skill.exists());
    assert_eq!(
        std::fs::read_to_string(&settings)?,
        "{\n  \"hooks\": {}\n}\n"
    );
    Ok(())
}
