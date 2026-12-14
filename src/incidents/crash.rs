//! The crash prompt Omarchy gives `OpenCode` or Claude Code from its
//! "Click to diagnose with AI" notification (`omarchy-agent-crash`), word
//! for word, followed by what `coredumpctl info` recorded. P3 Code puts it in
//! the composer as an unsent draft.

use std::process::{Command, Stdio};

const FIELD: usize = 256;
const LOG_LINES: usize = 120;
const LOG_BYTES: usize = 16_384;

/// What systemd-coredump recorded for one crash. Unknown fields read
/// `unknown`, as in Omarchy's script.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Crash {
    pub pid: u32,
    pub process: String,
    pub binary: String,
    pub signal: String,
    pub time: String,
    pub logs: String,
}

fn field(value: Option<&str>) -> String {
    let value = value.map(str::trim).filter(|v| !v.is_empty() && *v != "-");
    value.map_or_else(
        || "unknown".into(),
        |v| v.chars().filter(|c| !c.is_control()).take(FIELD).collect(),
    )
}

fn coredumpctl(args: &[&str]) -> String {
    Command::new("coredumpctl")
        .args(args)
        .args(["--no-pager", "--no-legend"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()
        .filter(|out| out.status.success())
        .map(|out| String::from_utf8_lossy(&out.stdout).into_owned())
        .unwrap_or_default()
}

/// Keep the first lines of `coredumpctl info`, enough for the stack trace.
fn bounded(info: &str) -> String {
    let mut logs = String::new();
    for line in info.lines().take(LOG_LINES) {
        if logs.len().saturating_add(line.len()) >= LOG_BYTES {
            break;
        }
        logs.push_str(line.trim_end());
        logs.push('\n');
    }
    logs.trim_end().to_owned()
}

/// A value from `coredumpctl info`, such as `Executable`.
fn info_field<'a>(info: &'a str, name: &str) -> Option<&'a str> {
    info.lines()
        .take(64)
        .find_map(|line| line.trim_start().strip_prefix(name)?.strip_prefix(':'))
        .map(str::trim)
}

impl Crash {
    /// Gather the facts as Omarchy does, filling what the caller lacks from
    /// `coredumpctl`. A rotated-away core only costs those fields.
    #[must_use]
    pub fn gather(
        pid: u32,
        process: Option<&str>,
        binary: Option<&str>,
        signal: Option<&str>,
    ) -> Self {
        let id = pid.to_string();
        let info = coredumpctl(&["info", &id]);
        let listed = coredumpctl(&["list", &id]);
        let time = listed.lines().last().map(|line| {
            line.split_whitespace()
                .take(4)
                .collect::<Vec<_>>()
                .join(" ")
        });
        let process = process.map(str::to_owned).or_else(|| {
            info_field(&info, "PID")
                .and_then(|v| v.split_once('(')?.1.strip_suffix(')'))
                .map(str::to_owned)
        });
        let binary = binary.or_else(|| info_field(&info, "Executable"));
        let signal = signal.map(str::to_owned).or_else(|| {
            let raw = info_field(&info, "Signal")?;
            let name = raw.split_once('(')?.1.split_once(')')?.0;
            Some(format!("SIG{name}"))
        });
        Self {
            pid,
            process: field(process.as_deref()),
            binary: field(binary),
            signal: field(signal.as_deref()),
            time: field(time.as_deref()),
            logs: bounded(&info),
        }
    }

    /// Omarchy's prompt with the skill path it would use, then the logs.
    #[must_use]
    pub fn prompt(&self) -> String {
        let root = std::env::var("OMARCHY_PATH").unwrap_or_else(|_| "/usr/share/omarchy".into());
        let skill = format!("{root}/default/agents/skills/omarchy-diagnose-crash/SKILL.md");
        let mut prompt = format!(
            "A process crashed on this Omarchy machine and I want to know why.

What systemd-coredump recorded:
  process:  {}
  PID:      {}
  binary:   {}
  signal:   {}
  time:     {}

Use the omarchy-diagnose-crash skill: it covers how to investigate, what to report, and
when a crash is worth reporting upstream to Omarchy. If your harness has no skill
mechanism, read the skill files directly and follow them instead:

  {skill}",
            self.process, self.pid, self.binary, self.signal, self.time
        );
        if !self.logs.is_empty() {
            prompt.push_str("\n\nLogs from coredumpctl info:\n\n");
            prompt.push_str(&self.logs);
        }
        prompt
    }
}

#[cfg(test)]
mod tests {
    use super::{Crash, bounded, info_field};

    const INFO: &str = "           PID: 392034 (simplex)\n        Signal: 6 (ABRT) si_code: SI_TKILL\n    Executable: /opt/simplex/bin/simplex\n       Message: Process 392034 dumped core.\n                #0  0x0 raise (libc.so.6)";

    #[test]
    fn reads_the_fields_omarchy_shows() {
        assert_eq!(
            info_field(INFO, "Executable"),
            Some("/opt/simplex/bin/simplex")
        );
        assert_eq!(info_field(INFO, "PID"), Some("392034 (simplex)"));
        assert!(bounded(INFO).ends_with("raise (libc.so.6)"));
    }

    #[test]
    fn the_prompt_matches_omarchy_then_adds_the_logs() {
        let crash = Crash {
            pid: 7,
            process: "simplex".into(),
            binary: "/opt/simplex/bin/simplex".into(),
            signal: "SIGABRT".into(),
            time: "unknown".into(),
            logs: "Stack trace".into(),
        };
        let prompt = crash.prompt();
        assert!(prompt.starts_with(
            "A process crashed on this Omarchy machine and I want to know why.\n\nWhat systemd-coredump recorded:\n  process:  simplex\n  PID:      7\n"
        ));
        assert!(prompt.contains(
            "omarchy-diagnose-crash/SKILL.md\n\nLogs from coredumpctl info:\n\nStack trace"
        ));
    }
}
