//! Typing a secret into a command's password prompt, on a pty, with
//! the sudo broker: it answers one prompt, and only when the program
//! waiting at it is one the item lists and a real system binary.

use crate::item::Item;
use crate::scrub::Scrubbers;
use boocode_sudo::policy::Policy;
use boocode_sudo::pty::{self, Request};
use boocode_sudo::scrub::Scrubber;
use boocode_sudo::secret::Secret;
use std::time::Duration;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(
        "{0} lists no programs it may be typed into. Only the person can add them, \
         with `keep edit {0} --programs ssh,gpg`."
    )]
    NoPrograms(String),
    #[error("{0} has several lines, and a prompt takes one: use keep_run with as_file")]
    Lines(String),
    #[error(transparent)]
    Pty(#[from] pty::Error),
}

#[derive(Debug)]
pub struct Typed {
    pub exit_code: i32,
    pub output: String,
    pub timed_out: bool,
    pub truncated: bool,
    pub typed: usize,
    /// A prompt came from a program the item does not list, so nothing was typed.
    pub withheld_from: Vec<String>,
}

/// The command to type into.
pub struct Prompted<'a> {
    pub command: &'a str,
    /// A pattern for a prompt it does not recognise.
    pub prompt: Option<&'a str>,
    pub timeout: Duration,
}

/// Run the command, typing `secret` at its password prompt.
///
/// # Errors
///
/// When the item lists no programs, its value has several lines, or the command cannot be run on a pty.
pub fn run(
    item: &Item,
    secret: &Secret,
    job: &Prompted,
    others: &Scrubbers,
) -> Result<Typed, Error> {
    if item.programs.is_empty() {
        return Err(Error::NoPrograms(item.name.clone()));
    }
    if crate::store::check_value(secret.expose()).is_err() {
        return Err(Error::Lines(item.name.clone()));
    }
    let policy = Policy {
        extra_programs: item.programs.clone(),
        ..Policy::default()
    };
    let request = Request {
        command: job.command,
        shell: "/bin/bash",
        cwd: None,
        timeout: job.timeout,
        max_output: crate::run::MAX_OUTPUT,
        extra_prompt: job.prompt,
        max_injections: 1,
        policy: &policy,
    };
    let scrubber = Scrubber::new(secret);
    let done = pty::run(&request, secret, &scrubber)?;
    let (output, _) = others.bytes(done.output.as_bytes());
    Ok(Typed {
        exit_code: done.exit_code,
        output: String::from_utf8_lossy(&output).into_owned(),
        timed_out: done.timed_out,
        truncated: done.truncated,
        typed: done.injections,
        withheld_from: done.withheld_from,
    })
}
