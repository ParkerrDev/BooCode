//! The commands a person runs at a terminal: storing the password, looking at
//! what is stored, destroying it, and running one command with it.

use crate::config::{self, Backend, Config};
use crate::platform::Platform;
use crate::policy::Policy;
use crate::report::Say;
use crate::scrub::Scrubber;
use crate::secret::{self, Secret};
use crate::{audit, person, pty, store, util};
use std::time::Duration;
use zeroize::Zeroizing;

/// How long sudo is given to say whether the password is right.
const VERIFY_TIMEOUT: Duration = Duration::from_secs(20);

/// How much of sudo's answer is kept; it has little to say.
const VERIFY_OUTPUT: usize = 8192;

/// Why a command could not be carried out.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("unknown backend {0:?}")]
    UnknownBackend(String),
    #[error("the two entries did not match. Nothing was stored.")]
    Mismatch,
    #[error(
        "sudo rejected that password, so it has NOT been stored. If your account \
         genuinely has no sudo rights but you still want BooCode for ssh/gpg, \
         re-run with --no-verify."
    )]
    Rejected,
    #[error("the keystore returned a different value than we stored")]
    Different,
    /// Carries the name of the keystore.
    #[error(
        "the {0} keystore accepted the credential but cannot read it back. \
         Is the keyring unlocked? Try: boocode sudo setup --backend vault"
    )]
    Unreadable(&'static str),
    #[error("usage: boocode sudo run -- <command>")]
    RunUsage,
    #[error(
        "`boocode sudo run` supplies the password without asking anyone, so it only works for a \
         person at a terminal, and there is no terminal here.\n\n\
         From an agent, use the BooCode MCP tools instead ({0}): they do the same and ask \
         the user first."
    )]
    NoTerminal(&'static str),
    #[error(transparent)]
    Config(#[from] config::Error),
    #[error(transparent)]
    Store(#[from] store::Error),
    #[error(transparent)]
    Secret(#[from] secret::Error),
    #[error(transparent)]
    Pty(#[from] pty::Error),
    #[error(transparent)]
    Person(#[from] person::Error),
}

// ---------------------------------------------------------------------------
// setup
// ---------------------------------------------------------------------------

/// `boocode sudo setup`: ask for the password at the terminal and store it.
///
/// # Errors
///
/// Fails when the two entries do not match or cannot be taken, when the
/// password is one BooCode will not store, when sudo rejects it, and when the
/// keystore cannot keep it.
pub fn run(args: &[String], out: &mut impl Say) -> Result<(), Error> {
    run_asking(args, out, person::read_password)
}

/// [`run`], with the questions put to `ask` instead of to the terminal.
///
/// # Errors
///
/// Fails when the two entries do not match or cannot be taken, when the
/// password is one BooCode will not store, when sudo rejects it, and when the
/// keystore cannot keep it.
pub fn run_asking(
    args: &[String],
    out: &mut impl Say,
    mut ask: impl FnMut(&str) -> Result<Zeroizing<Vec<u8>>, person::Error>,
) -> Result<(), Error> {
    let backend = chosen_backend(args)?;
    banner(&backend, out);

    let mut first = ask("Password: ")?;
    let again = ask("Confirm:  ")?;
    // The two copies are wiped when they go, on every way out of here.
    if first.as_slice() != again.as_slice() {
        return Err(Error::Mismatch);
    }
    drop(again);

    let secret = Secret::new(&mut first)?;
    secret.validate()?;

    // Confirm the credential actually works before committing it, so a typo
    // surfaces here rather than the first time the agent needs root.
    if !args.iter().any(|a| a == "--no-verify") {
        verification(&secret, out)?;
    }

    keep(&secret, backend, Policy::default())?;
    finish(&secret, out);
    Ok(())
}

/// Save a password a person typed into BooCode's own window, once sudo has
/// said it is right. The policy already in force stays, and so does the
/// keystore. An older copy in the keystore goes.
///
/// # Errors
///
/// Fails when the password is one that cannot be stored, when sudo rejects it,
/// and when the keystore cannot keep it.
pub fn save(typed: &mut Vec<u8>) -> Result<(), Error> {
    let secret = Secret::new(typed)?;
    secret.validate()?;
    if !verify(&secret, &Policy::default())? {
        return Err(Error::Rejected);
    }
    let before = Config::load().ok();
    let (backend, policy) = before.as_ref().map_or_else(
        || (store::detect_best(), Policy::default()),
        |c| (c.backend.clone(), c.policy.clone()),
    );
    keep(&secret, backend, policy)?;
    if let Some(old) = before {
        // The new one is in force; a copy that will not go is only litter.
        let _ = store::clear(&old.backend, &old.account);
    }
    Ok(())
}

/// Whether a password has been saved. Reads the configuration only, never the
/// keystore.
#[must_use]
pub fn saved() -> bool {
    Config::load().is_ok()
}

/// Put `secret` in the keystore, read it back, and write down where it is.
fn keep(secret: &Secret, backend: Backend, policy: Policy) -> Result<(), Error> {
    let account = config::random_token()?;
    store::store(&backend, &account, secret)?;
    read_back(&backend, &account, secret)?;
    let cfg = Config {
        backend,
        account,
        fingerprint: secret.fingerprint(&config::fingerprint_key()?)?,
        policy,
        version: 1,
    };
    cfg.save()?;
    audit::event(
        "setup",
        &format!("credential stored in {}", cfg.backend.as_str()),
    );
    Ok(())
}

/// The keystore asked for with `--backend`, or the best this machine has.
fn chosen_backend(args: &[String]) -> Result<Backend, Error> {
    match util::flag_value(args, "--backend").as_deref() {
        Some("keychain") => Ok(Backend::Keychain),
        Some("libsecret") => Ok(Backend::Libsecret),
        Some("vault") => Ok(Backend::Vault),
        Some(other) => Err(Error::UnknownBackend(other.to_string())),
        None => Ok(store::detect_best()),
    }
}

/// What setup is about to do, before it asks anything.
fn banner(backend: &Backend, out: &mut impl Say) {
    out.line("boocode sudo setup");
    out.line("=============\n");
    out.line("This stores your login password so that Claude Code can run what needs it on");
    for line in Platform::current().setup_scope() {
        out.line(line);
    }
    out.line(format!(
        "Keystore: {}. {}\n",
        backend.as_str(),
        backend.protection_summary()
    ));
}

/// Ask sudo whether the password is right, and say what it answered.
fn verification(secret: &Secret, out: &mut impl Say) -> Result<(), Error> {
    out.out("\nVerifying against sudo... ");
    match verify(secret, &Policy::default()) {
        Ok(true) => out.line("ok"),
        Ok(false) => {
            out.line("failed");
            return Err(Error::Rejected);
        }
        Err(e) => out.line(format!("skipped ({e})")),
    }
    Ok(())
}

/// Ask sudo to validate the credential without running anything.
///
/// `-k` discards any cached authentication first, so a currently-valid sudo
/// timestamp cannot make a wrong password look correct.
fn verify(secret: &Secret, policy: &Policy) -> Result<bool, pty::Error> {
    let scrubber = Scrubber::new(secret);
    let request = pty::Request {
        command: "sudo -k -v",
        shell: "/bin/sh",
        cwd: None,
        timeout: VERIFY_TIMEOUT,
        max_output: VERIFY_OUTPUT,
        extra_prompt: None,
        // One attempt: a wrong password retried three times counts as three
        // failures against the account lockout threshold.
        max_injections: 1,
        policy,
    };
    let outcome = pty::run(&request, secret, &scrubber)?;
    Ok(outcome.exit_code == 0)
}

/// Read it straight back. A keystore that silently accepts a write and
/// returns nothing (a locked keyring) must not look like success.
fn read_back(backend: &Backend, account: &str, secret: &Secret) -> Result<(), Error> {
    match store::load(backend, account)? {
        Some(check) if check.expose() == secret.expose() => Ok(()),
        Some(_) => Err(Error::Different),
        None => Err(Error::Unreadable(backend.as_str())),
    }
}

/// What to do next.
fn finish(secret: &Secret, out: &mut impl Say) {
    out.line("\nStored.\n");
    if !secret.is_locked() {
        out.line("Note: this system would not let BooCode pin the credential out of swap.");
        out.line("      It is still encrypted at rest, but could reach the swap file.\n");
    }
    out.line("Next:  boocode sudo install-claude    register the MCP server, hooks and skill");
    out.line("       boocode sudo doctor           check the security posture");
}

// ---------------------------------------------------------------------------
// status
// ---------------------------------------------------------------------------

/// `boocode sudo status`: what is configured. Never prints the credential.
///
/// # Errors
///
/// Fails when BooCode is not set up.
pub fn status(out: &mut impl Say) -> Result<(), Error> {
    let cfg = Config::load()?;
    let found = store::load(&cfg.backend, &cfg.account);
    let locked = matches!(
        found,
        Err(store::Error::Keychain(store::keychain::Error::Locked))
    );
    let present = found.is_ok_and(|s| s.is_some());

    out.line(format!(
        "credential:   {}",
        if present {
            "stored"
        } else if locked {
            "UNKNOWN (the login Keychain is locked in this session; an ssh login cannot open it)"
        } else {
            "MISSING"
        }
    ));
    out.line(format!("keystore:     {}", cfg.backend.as_str()));
    out.line(format!("fingerprint:  {}", cfg.fingerprint));
    out.line(format!("policy:       {:?}", cfg.policy.mode));
    out.line(format!("confirm each: {}", cfg.policy.confirm_each_call));
    out.line(format!("reason req'd: {}", cfg.policy.require_reason));
    out.line(format!("config:       {}", config::config_file().display()));
    out.line(format!("audit log:    {}", config::audit_file().display()));
    if !cfg.policy.deny.is_empty() {
        out.line(format!("deny list:    {}", cfg.policy.deny.join(", ")));
    }
    if !cfg.policy.allow.is_empty() {
        out.line(format!("allow list:   {}", cfg.policy.allow.join(", ")));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// revoke
// ---------------------------------------------------------------------------

/// `boocode sudo revoke [reason]`: destroy the credential everywhere it is kept.
pub fn revoke(args: &[String], out: &mut impl Say) {
    let account = Config::load().map(|c| c.account).unwrap_or_default();

    let notes = store::purge_everywhere(&account);
    // The configuration goes too. There is nothing to do about one that will
    // not go, and the credential itself is already gone.
    let _ = config::shred(&config::config_file());
    audit::event("revoked", args.first().map_or("manual", String::as_str));

    out.line("Credential destroyed.");
    for note in notes {
        out.line(format!("  {note}"));
    }
    out.line("\nNow change the password itself. Deleting our copy does not undo an exposure.");
    out.line("When you have, run `boocode sudo setup` to store the new one.");
}

// ---------------------------------------------------------------------------
// run
// ---------------------------------------------------------------------------

/// The command named by `boocode sudo run -- <command>`, or by all the words.
fn command_line(args: &[String]) -> String {
    match args.iter().position(|a| a == "--") {
        Some(at) => args
            .get(at.saturating_add(1)..)
            .unwrap_or_default()
            .join(" "),
        None => args.join(" "),
    }
}

/// `boocode sudo run -- <command>`, for a person at a terminal. Returns the
/// command's exit status.
///
/// This path supplies the credential with no policy and no approval prompt,
/// which is right for the person whose password it is and wrong for an agent:
/// a tool call that ran it would have everything `sudo_run` gives, minus the
/// part where the user is asked. So it is gated the same way as the settings
/// that weaken protection are. `present` is whether a person is at a terminal,
/// as [`person::at_a_terminal`] says.
///
/// # Errors
///
/// Fails when no command is given, when no person is at a terminal, when
/// BooCode is not set up or the credential cannot be had, and when the command
/// cannot be run.
pub fn run_command(args: &[String], present: bool, out: &mut impl Say) -> Result<i32, Error> {
    let command = command_line(args);
    if command.trim().is_empty() {
        return Err(Error::RunUsage);
    }
    if !present {
        audit::event("cli.run_blocked", "no controlling terminal");
        return Err(Error::NoTerminal(Platform::current().running_tools()));
    }

    let cfg = Config::load()?;
    let secret = store::load_configured(&cfg)?;
    let scrubber = Scrubber::new(&secret);

    let request = pty::Request {
        command: &command,
        shell: "/bin/sh",
        cwd: None,
        timeout: Duration::from_secs(cfg.policy.default_timeout_secs),
        max_output: cfg.policy.max_output_bytes,
        extra_prompt: None,
        max_injections: 1,
        policy: &cfg.policy,
    };
    let outcome = pty::run(&request, &secret, &scrubber)?;
    out.out(&outcome.output);
    if !outcome.withheld_from.is_empty() {
        out.err_line(format!(
            "BooCode: withheld the password: {} asked for it, and it is not on the allowed \
             program list. Add it with: boocode sudo policy program --add <name>",
            outcome.withheld_from.join(", ")
        ));
    }
    audit::record(&run_entry(command, &outcome), Some(&scrubber));
    Ok(outcome.exit_code)
}

/// The audit entry for a command run from the command line.
fn run_entry(command: String, outcome: &pty::Outcome) -> audit::Entry {
    audit::Entry {
        at: audit::now_rfc3339(),
        event: "cli.run".into(),
        command: Some(command),
        reason: Some("run from the command line by the user".into()),
        exit_code: Some(outcome.exit_code),
        outcome: None,
        credential_used: outcome.injections > 0,
        redactions: outcome.redactions,
        session: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::report::Report;
    use crate::testing;

    fn args(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| (*w).to_string()).collect()
    }

    /// Answers the questions put to it with `typed`, one after the other.
    fn typing(typed: &[&str]) -> impl FnMut(&str) -> Result<Zeroizing<Vec<u8>>, person::Error> {
        let mut answers = typed
            .iter()
            .map(|t| t.as_bytes().to_vec())
            .collect::<Vec<_>>()
            .into_iter();
        move |_prompt| Ok(Zeroizing::new(answers.next().unwrap_or_default()))
    }

    fn audit_log() -> String {
        std::fs::read_to_string(config::audit_file()).unwrap_or_default()
    }

    /// The banner, word for word.
    fn banner_text() -> String {
        let [one, two] = Platform::current().setup_scope();
        format!(
            "boocode sudo setup\n=============\n\n\
             This stores your login password so that Claude Code can run what needs it on\n\
             {one}\n{two}\n\
             Keystore: vault. Encrypted at rest with a machine-bound Argon2id key. Safe against \
             disk theft, backups, and file sync. A local attacker running as you can re-derive \
             the key.\n\n"
        )
    }

    #[test]
    fn the_banner_on_omarchy_is_word_for_word_what_it_was() {
        let [one, two] = Platform::Omarchy.setup_scope();
        assert_eq!(
            one,
            "Omarchy (Omarchy's own commands, packages, sudo, ssh, gpg, anything that"
        );
        assert_eq!(
            two,
            "prompts) without ever showing the password to the model.\n"
        );
    }

    #[test]
    fn setup_stores_the_password_in_the_vault_and_says_what_to_do_next() {
        testing::sandbox(|_| {
            let mut said = Report::new();
            let flags = args(&["--backend", "vault", "--no-verify"]);
            run_asking(
                &flags,
                &mut said,
                typing(&["a-good-password", "a-good-password"]),
            )
            .unwrap();

            let text = said.as_str();
            assert!(text.starts_with(&banner_text()), "{text}");
            assert!(text.contains("\nStored.\n\n"), "{text}");
            assert!(
                text.ends_with(
                    "Next:  boocode sudo install-claude    register the MCP server, hooks and skill\n\
                     \x20      boocode sudo doctor           check the security posture\n"
                ),
                "{text}"
            );
            assert_eq!(said.stderr(), "");

            let cfg = Config::load().unwrap();
            assert_eq!(cfg.backend, Backend::Vault);
            assert_eq!(cfg.account.len(), 18);
            assert_eq!(cfg.fingerprint.len(), 16);
            assert_eq!(
                store::load_configured(&cfg).unwrap().expose(),
                b"a-good-password"
            );
            let log = audit_log();
            assert!(log.contains("\"event\":\"setup\""), "{log}");
            assert!(
                log.contains("\"outcome\":\"credential stored in vault\""),
                "{log}"
            );
        });
    }

    #[test]
    fn two_entries_that_differ_store_nothing() {
        testing::sandbox(|_| {
            let mut said = Report::new();
            let flags = args(&["--backend", "vault", "--no-verify"]);
            let error = run_asking(&flags, &mut said, typing(&["one-password", "another-one"]))
                .unwrap_err();
            assert_eq!(
                error.to_string(),
                "the two entries did not match. Nothing was stored."
            );
            assert!(said.as_str().starts_with(&banner_text()));
            assert!(!said.as_str().contains("Stored."));
            assert_eq!(
                Config::load().unwrap_err().to_string(),
                "BooCode has no saved sudo password yet. Run: boocode sudo setup"
            );
            assert!(!config::vault_file().exists());
        });
    }

    #[test]
    fn a_password_elevate_will_not_hold_is_refused_before_anything_is_stored() {
        testing::sandbox(|_| {
            let flags = args(&["--backend", "vault", "--no-verify"]);
            let error =
                run_asking(&flags, &mut Report::new(), typing(&["abc", "abc"])).unwrap_err();
            assert!(
                error
                    .to_string()
                    .starts_with("credential is only 3 bytes. "),
                "{error}"
            );
            assert!(!config::vault_file().exists());
        });
    }

    #[test]
    fn a_backend_that_does_not_exist_is_refused_before_the_banner() {
        testing::sandbox(|_| {
            let mut said = Report::new();
            let error =
                run_asking(&args(&["--backend", "bogus"]), &mut said, typing(&[])).unwrap_err();
            assert_eq!(error.to_string(), "unknown backend \"bogus\"");
            assert!(said.is_empty());
        });
    }

    #[test]
    fn a_cancelled_question_is_where_setup_stops() {
        testing::sandbox(|_| {
            let flags = args(&["--backend", "vault", "--no-verify"]);
            let mut said = Report::new();
            let error =
                run_asking(&flags, &mut said, |_: &str| Err(person::Error::Cancelled)).unwrap_err();
            assert_eq!(error.to_string(), "cancelled");
            assert!(said.as_str().starts_with(&banner_text()));
            assert!(!config::vault_file().exists());
        });
    }

    #[test]
    fn status_says_what_is_configured_and_never_the_credential() {
        testing::sandbox(|home| {
            assert_eq!(
                status(&mut Report::new()).unwrap_err().to_string(),
                "BooCode has no saved sudo password yet. Run: boocode sudo setup"
            );

            let cfg = home.store_credential("a-credential-for-status");
            let mut said = Report::new();
            status(&mut said).unwrap();
            assert_eq!(
                said.as_str(),
                format!(
                    "credential:   stored\nkeystore:     vault\nfingerprint:  {}\n\
                     policy:       Guarded\nconfirm each: true\nreason req'd: true\n\
                     config:       {}\naudit log:    {}\n",
                    cfg.fingerprint,
                    config::config_file().display(),
                    config::audit_file().display()
                )
            );
            assert!(!said.as_str().contains("a-credential-for-status"));

            let mut with_lists = cfg;
            with_lists.policy.deny = vec!["userdel".into(), "reboot".into()];
            with_lists.policy.allow = vec!["systemctl".into()];
            with_lists.save().unwrap();
            let mut said = Report::new();
            status(&mut said).unwrap();
            assert!(said
                .as_str()
                .ends_with("deny list:    userdel, reboot\nallow list:   systemctl\n"));

            std::fs::remove_file(config::vault_file()).unwrap();
            let mut said = Report::new();
            status(&mut said).unwrap();
            assert!(said.as_str().starts_with("credential:   MISSING\n"));
        });
    }

    #[test]
    fn revoking_destroys_the_credential_and_the_configuration_and_says_so() {
        testing::sandbox(|home| {
            home.store_credential("a-credential-to-destroy");
            let mut said = Report::new();
            revoke(&args(&["leaked in a log"]), &mut said);
            assert_eq!(
                said.as_str(),
                "Credential destroyed.\n  cleared vault\n\n\
                 Now change the password itself. Deleting our copy does not undo an exposure.\n\
                 When you have, run `boocode sudo setup` to store the new one.\n"
            );
            assert!(!config::vault_file().exists());
            assert!(!config::salt_file().exists());
            assert!(!config::config_file().exists());
            assert!(audit_log().contains("\"outcome\":\"leaked in a log\""));

            // With nothing left to destroy it still says what it did.
            revoke(&[], &mut Report::new());
            assert!(audit_log().contains("\"outcome\":\"manual\""));
        });
    }

    #[test]
    fn the_command_is_what_follows_the_double_dash_or_else_all_of_the_words() {
        assert_eq!(command_line(&args(&["--", "ls", "-l"])), "ls -l");
        assert_eq!(command_line(&args(&["ls", "-l"])), "ls -l");
        assert_eq!(command_line(&args(&["x", "--", "y", "--", "z"])), "y -- z");
        assert_eq!(command_line(&args(&["--"])), "");
        assert_eq!(command_line(&[]), "");
    }

    #[test]
    fn running_a_command_with_the_password_needs_a_command_and_a_person() {
        testing::sandbox(|home| {
            home.store_credential("a-credential-for-running");
            for words in [&[][..], &["--"], &["   "]] {
                let error = run_command(&args(words), true, &mut Report::new()).unwrap_err();
                assert_eq!(error.to_string(), "usage: boocode sudo run -- <command>");
            }

            let mut said = Report::new();
            let error = run_command(&args(&["--", "id"]), false, &mut said).unwrap_err();
            assert_eq!(
                error.to_string(),
                format!(
                    "`boocode sudo run` supplies the password without asking anyone, so it only \
                     works for a person at a terminal, and there is no terminal here.\n\n\
                     From an agent, use the BooCode MCP tools instead ({}): they do the same \
                     and ask the user first.",
                    Platform::current().running_tools()
                )
            );
            assert!(said.is_empty());
            let log = audit_log();
            assert!(log.contains("\"event\":\"cli.run_blocked\""), "{log}");
            assert!(
                log.contains("\"outcome\":\"no controlling terminal\""),
                "{log}"
            );
            assert!(!log.contains("\"event\":\"cli.run\""));
        });
    }

    #[test]
    fn a_command_run_by_a_person_prints_its_output_and_returns_its_status() {
        testing::sandbox(|home| {
            home.store_credential("a-credential-for-running");
            let mut said = Report::new();
            let code = run_command(&args(&["--", "echo", "hello"]), true, &mut said).unwrap();
            assert_eq!(code, 0);
            assert_eq!(said.as_str(), "hello\r\n");
            assert_eq!(said.stderr(), "");

            let code = run_command(&args(&["--", "exit 3"]), true, &mut Report::new()).unwrap();
            assert_eq!(code, 3);

            let log = audit_log();
            assert!(log.contains("\"event\":\"cli.run\""), "{log}");
            assert!(log.contains("\"command\":\"echo hello\""), "{log}");
            assert!(
                log.contains("\"reason\":\"run from the command line by the user\""),
                "{log}"
            );
            assert!(log.contains("\"exit_code\":3"), "{log}");
            assert!(log.contains("\"credential_used\":false"), "{log}");
        });
    }

    #[test]
    fn a_prompt_from_a_program_that_may_not_have_the_password_is_said_to_have_been_withheld() {
        testing::sandbox(|home| {
            home.store_credential("a-credential-for-running");
            let mut said = Report::new();
            let command = args(&["--", "printf 'Password: '; read answer; echo got [$answer]"]);
            run_command(&command, true, &mut said).unwrap();
            assert!(
                said.stderr()
                    .starts_with("BooCode: withheld the password: "),
                "{}",
                said.stderr()
            );
            assert!(
                said.stderr().ends_with(
                    " asked for it, and it is not on the allowed program list. \
                     Add it with: boocode sudo policy program --add <name>\n"
                ),
                "{}",
                said.stderr()
            );
            assert!(!said.as_str().contains("a-credential-for-running"));
            assert!(audit_log().contains("\"credential_used\":false"));
        });
    }
}
