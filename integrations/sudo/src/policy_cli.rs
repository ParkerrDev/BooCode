//! `boocode sudo policy`: looking at and changing what the agent may run.
//!
//! Everything that makes the agent's reach wider is gated on a person being at
//! a terminal; everything that narrows it is not, because nothing is gained by
//! making it hard to turn protections on.

use crate::config::{self, Config};
use crate::person;
use crate::policy::{self, Mode};
use crate::report::Say;
use crate::util::flag_value;

/// Programs that are never let near the password, however they are asked for.
///
/// An interpreter will run whatever it is given, and a command it runs reads
/// the password straight off the terminal: exactly what the list of programs
/// that may be typed into exists to prevent.
const INTERPRETERS: &[&str] = &[
    "sh", "bash", "zsh", "fish", "dash", "ksh", "csh", "tcsh", "python", "python3", "perl", "ruby",
    "node", "env", "xargs",
];

/// Why the policy could not be shown or changed.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Carries the whole of the usage line.
    #[error("{0}")]
    Usage(&'static str),
    #[error(
        "{0:?} is an interpreter: allowing it would let any command it runs \
         read the password straight off the terminal, which is exactly what \
         this list prevents. Refused."
    )]
    Interpreter(String),
    #[error("unknown policy command {0:?}. Try: show, mode, confirm, program, deny, allow")]
    Unknown(String),
    /// The policy could not be written out as JSON.
    #[error("{0}")]
    Encode(serde_json::Error),
    #[error(transparent)]
    Config(#[from] config::Error),
    #[error(transparent)]
    Person(#[from] person::Error),
}

/// `boocode sudo policy ...`. `present` is whether a person is at a terminal, as
/// [`person::at_a_terminal`] says.
///
/// # Errors
///
/// Fails when no password is saved, when the words are not ones
/// `boocode sudo policy` knows, when a change that weakens the protections is asked for and
/// no person is at a terminal, when an interpreter is added to the programs,
/// and when the configuration cannot be written.
pub fn run(args: &[String], present: bool, out: &mut impl Say) -> Result<(), Error> {
    let mut cfg = Config::load()?;
    match args.first().map(String::as_str) {
        None | Some("show") => {
            let shown = serde_json::to_string_pretty(&cfg.policy).map_err(Error::Encode)?;
            out.line(shown);
            Ok(())
        }
        Some("mode") => mode(&mut cfg, args, present, out),
        Some("confirm") => confirm(&mut cfg, args, present, out),
        Some("program") => program(&mut cfg, args, present, out),
        Some(name @ ("deny" | "allow")) => list(&mut cfg, name, args, present, out),
        Some(other) => Err(Error::Unknown(other.to_string())),
    }
}

fn mode(cfg: &mut Config, args: &[String], present: bool, out: &mut impl Say) -> Result<(), Error> {
    let mode = match args.get(1).map(String::as_str) {
        Some("permissive") => Mode::Permissive,
        Some("guarded") => Mode::Guarded,
        Some("strict") => Mode::Strict,
        _ => {
            return Err(Error::Usage(
                "usage: boocode sudo policy mode <permissive|guarded|strict>",
            ))
        }
    };
    if mode == Mode::Permissive && cfg.policy.mode != Mode::Permissive {
        person::require_human("mode permissive", present)?;
    }
    cfg.policy.mode = mode;
    cfg.save()?;
    out.line(format!("policy mode is now {mode:?}"));
    Ok(())
}

fn confirm(
    cfg: &mut Config,
    args: &[String],
    present: bool,
    out: &mut impl Say,
) -> Result<(), Error> {
    let on = match args.get(1).map(String::as_str) {
        Some("on") => true,
        Some("off") => false,
        _ => return Err(Error::Usage("usage: boocode sudo policy confirm <on|off>")),
    };
    if !on && cfg.policy.confirm_each_call {
        person::require_human("confirm off", present)?;
    }
    cfg.policy.confirm_each_call = on;
    cfg.save()?;
    out.line(format!(
        "per-call approval is {}. Restart Claude Code for this to take effect.",
        if on {
            "on"
        } else {
            "OFF, so privileged commands will run unattended"
        }
    ));
    Ok(())
}

/// The programs the password may be typed into, beyond the built-in ones.
///
/// Adding a program here decides what BooCode will type the password into. An
/// agent that could add `sh` would hand itself the credential, so this is the
/// most sensitive switch there is.
fn program(
    cfg: &mut Config,
    args: &[String],
    present: bool,
    out: &mut impl Say,
) -> Result<(), Error> {
    let add = flag_value(args, "--add");
    let remove = flag_value(args, "--remove");
    if add.is_none() && remove.is_none() {
        out.line(format!("built in: {}", policy::DEFAULT_PROGRAMS.join(", ")));
        out.line(format!(
            "added:    {}",
            cfg.policy.extra_programs.join(", ")
        ));
        return Ok(());
    }
    if let Some(v) = add {
        person::require_human(&format!("program --add {v}"), present)?;
        let v = v.to_lowercase();
        if INTERPRETERS.contains(&v.as_str()) {
            return Err(Error::Interpreter(v));
        }
        cfg.policy.extra_programs.push(v);
    }
    if let Some(v) = remove {
        let v = v.to_lowercase();
        cfg.policy.extra_programs.retain(|e| e != &v);
    }
    cfg.policy.extra_programs.sort();
    cfg.policy.extra_programs.dedup();
    let shown = cfg.policy.extra_programs.join(", ");
    cfg.save()?;
    out.line(format!("added programs: {shown}"));
    Ok(())
}

/// The `deny` list (substrings that cause a refusal) or the `allow` list
/// (leading words permitted in strict mode).
fn list(
    cfg: &mut Config,
    name: &str,
    args: &[String],
    present: bool,
    out: &mut impl Say,
) -> Result<(), Error> {
    let add = flag_value(args, "--add");
    let remove = flag_value(args, "--remove");

    // Shrinking the deny list, or growing the strict-mode allow list,
    // both widen what the agent may run.
    if name == "deny" && remove.is_some() {
        person::require_human("deny --remove", present)?;
    }
    if name == "allow" && add.is_some() {
        person::require_human("allow --add", present)?;
    }

    let entries = if name == "deny" {
        &mut cfg.policy.deny
    } else {
        &mut cfg.policy.allow
    };
    if let Some(v) = add {
        entries.push(v);
    }
    if let Some(v) = remove {
        entries.retain(|e| e != &v);
    }
    entries.sort();
    entries.dedup();
    let shown = entries.join(", ");
    cfg.save()?;
    out.line(format!("{name} list: {shown}"));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::report::Report;
    use crate::testing;

    fn args(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| (*w).to_string()).collect()
    }

    /// What `boocode sudo policy <words>` said and whether it went through.
    fn policy(words: &[&str], present: bool) -> (Result<(), Error>, String) {
        let mut said = Report::new();
        let result = run(&args(words), present, &mut said);
        (result, said.as_str().to_string())
    }

    #[test]
    fn nothing_is_set_up_until_something_is() {
        testing::sandbox(|_| {
            let (result, _) = policy(&["show"], true);
            assert_eq!(
                result.unwrap_err().to_string(),
                "BooCode has no saved sudo password yet. Run: boocode sudo setup"
            );
        });
    }

    #[test]
    fn the_policy_is_shown_as_it_is_kept() {
        testing::sandbox(|home| {
            home.store_credential("a-credential-for-policy");
            let (result, shown) = policy(&[], false);
            result.unwrap();
            let value: serde_json::Value = serde_json::from_str(&shown).unwrap();
            assert_eq!(value["mode"], "guarded");
            assert_eq!(value["confirm_each_call"], true);
            assert_eq!(value["require_reason"], true);
            assert_eq!(policy(&["show"], false).1, shown);
        });
    }

    #[test]
    fn what_widens_the_reach_needs_a_person_and_what_narrows_it_does_not() {
        testing::sandbox(|home| {
            home.store_credential("a-credential-for-policy");

            let (result, _) = policy(&["mode", "permissive"], false);
            assert_eq!(
                result.unwrap_err().to_string(),
                "mode permissive weakens BooCode's protections, so it has to be run by a person \
                 at a terminal. There is no controlling terminal here.\n\nIf you meant to do \
                 this, run it yourself in your shell:\n  boocode sudo policy mode permissive"
            );
            assert_eq!(Config::load().unwrap().policy.mode, Mode::Guarded);
            let log = std::fs::read_to_string(config::audit_file()).unwrap();
            assert!(log.contains("\"event\":\"policy.weaken_blocked\""), "{log}");
            assert!(log.contains("\"outcome\":\"mode permissive\""), "{log}");

            assert_eq!(
                policy(&["mode", "strict"], false).1,
                "policy mode is now Strict\n"
            );
            assert_eq!(Config::load().unwrap().policy.mode, Mode::Strict);
            policy(&["mode", "permissive"], true).0.unwrap();
            assert_eq!(Config::load().unwrap().policy.mode, Mode::Permissive);
            // Permissive to permissive is not a change in the protection.
            assert!(policy(&["mode", "permissive"], false).0.is_ok());
        });
    }

    #[test]
    fn approval_can_be_turned_off_only_by_a_person_and_on_by_anyone() {
        testing::sandbox(|home| {
            home.store_credential("a-credential-for-policy");
            assert!(policy(&["confirm", "off"], false).0.is_err());
            assert!(Config::load().unwrap().policy.confirm_each_call);

            let (result, said) = policy(&["confirm", "off"], true);
            result.unwrap();
            assert_eq!(
                said,
                "per-call approval is OFF, so privileged commands will run unattended. \
                 Restart Claude Code for this to take effect.\n"
            );
            // Already off, so it asks nobody to leave it off.
            assert!(policy(&["confirm", "off"], false).0.is_ok());
            assert_eq!(
                policy(&["confirm", "on"], false).1,
                "per-call approval is on. Restart Claude Code for this to take effect.\n"
            );
            assert_eq!(
                policy(&["confirm", "maybe"], true)
                    .0
                    .unwrap_err()
                    .to_string(),
                "usage: boocode sudo policy confirm <on|off>"
            );
        });
    }

    #[test]
    fn programs_to_type_the_password_into_are_a_person_s_decision_and_never_an_interpreter() {
        testing::sandbox(|home| {
            home.store_credential("a-credential-for-policy");
            assert!(policy(&["program", "--add", "mytool"], false).0.is_err());
            assert_eq!(
                policy(&["program", "--add", "MyTool"], true).1,
                "added programs: mytool\n"
            );
            assert_eq!(
                policy(&["program", "--add", "another"], true).1,
                "added programs: another, mytool\n"
            );
            let (_, shown) = policy(&["program"], false);
            assert!(shown.starts_with("built in: "), "{shown}");
            assert!(shown.ends_with("added:    another, mytool\n"), "{shown}");
            assert_eq!(
                policy(&["program", "--remove", "MYTOOL"], false).1,
                "added programs: another\n"
            );
            for shell in ["sh", "BASH", "python3", "env", "xargs"] {
                let (result, _) = policy(&["program", "--add", shell], true);
                assert!(
                    result
                        .unwrap_err()
                        .to_string()
                        .contains("is an interpreter: allowing it"),
                    "{shell}"
                );
            }
        });
    }

    #[test]
    fn the_deny_and_allow_lists_widen_only_in_a_persons_hands() {
        testing::sandbox(|home| {
            home.store_credential("a-credential-for-policy");
            assert_eq!(
                policy(&["deny", "--add", "userdel"], false).1,
                "deny list: userdel\n"
            );
            assert_eq!(
                policy(&["deny", "--add", "chmod -R"], false).1,
                "deny list: chmod -R, userdel\n"
            );
            assert!(policy(&["deny", "--remove", "userdel"], false).0.is_err());
            assert_eq!(
                policy(&["deny", "--remove", "userdel"], true).1,
                "deny list: chmod -R\n"
            );
            assert!(policy(&["allow", "--add", "systemctl"], false).0.is_err());
            assert_eq!(
                policy(&["allow", "--add", "systemctl"], true).1,
                "allow list: systemctl\n"
            );
            assert_eq!(
                policy(&["allow", "--remove", "systemctl"], false).1,
                "allow list: \n"
            );
        });
    }

    #[test]
    fn a_word_it_does_not_know_is_said_so_in_so_many_words() {
        testing::sandbox(|home| {
            home.store_credential("a-credential-for-policy");
            assert_eq!(
                policy(&["frobnicate"], true).0.unwrap_err().to_string(),
                "unknown policy command \"frobnicate\". Try: show, mode, confirm, program, deny, allow"
            );
            assert_eq!(
                policy(&["mode", "reckless"], true)
                    .0
                    .unwrap_err()
                    .to_string(),
                "usage: boocode sudo policy mode <permissive|guarded|strict>"
            );
        });
    }
}
