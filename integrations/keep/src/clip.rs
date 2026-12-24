//! The person's own copy of a value: on the clipboard, marked sensitive so
//! clipboard histories leave it out, and gone again after a while.

use boocode_sudo::secret::Secret;
use std::io::Write as _;
use std::process::{Command, Stdio};

/// Put `secret` on the clipboard for `seconds`.
///
/// # Errors
///
/// When `wl-copy` cannot be started or refuses the value.
pub fn copy(secret: &Secret, seconds: u64) -> std::io::Result<()> {
    let mut child = Command::new("setsid")
        .args(["-f", "timeout", &seconds.to_string()])
        .args(["wl-copy", "--foreground", "--sensitive"])
        .args(["--type", "text/plain"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    if let Some(mut pipe) = child.stdin.take() {
        pipe.write_all(secret.expose())?;
    }
    if child.wait()?.success() {
        Ok(())
    } else {
        Err(std::io::Error::other("wl-copy did not start"))
    }
}
