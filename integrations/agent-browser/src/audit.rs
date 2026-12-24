//! The audit log: one JSON line per tool call, in
//! `~/.local/state/agent-browser/audit.log`, mode 0600. At 10 MiB it moves to
//! `audit.log.1` and a new one starts.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Map, Value, json};

const ROTATE_AT: u64 = 10 * 1024 * 1024;
const REDACTED: &str = "[redacted]";

pub struct Audit {
    path: PathBuf,
}

impl Audit {
    #[must_use]
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Appends one entry. A log that cannot be written must not stop the
    /// tool, so the error is returned for the caller to report, not raised.
    ///
    /// # Errors
    /// When the folder or file cannot be written.
    pub fn write(&self, entry: &Value) -> std::io::Result<()> {
        if let Some(dir) = self.path.parent() {
            crate::paths::private_dir(dir).map_err(std::io::Error::other)?;
        }
        if fs::metadata(&self.path).is_ok_and(|m| m.len() > ROTATE_AT) {
            let _ = fs::rename(&self.path, self.path.with_extension("log.1"));
        }
        let mut f = OpenOptions::new()
            .create(true)
            .append(true)
            .mode(0o600)
            .open(&self.path)?;
        let mut line = serde_json::to_vec(entry).map_err(std::io::Error::other)?;
        line.push(b'\n');
        f.write_all(&line)
    }
}

/// Seconds since the epoch, with milliseconds.
#[must_use]
pub fn timestamp() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

/// Whether typed text in these arguments must be kept out of the log: the
/// extension said the field is a password, or the call failed before it could
/// say, or the arguments themselves point at a password field.
#[must_use]
pub fn must_redact(tool: &str, args: &Map<String, Value>, sensitive: bool, failed: bool) -> bool {
    if !matches!(tool, "type" | "fill" | "cdp" | "dialog") {
        return false;
    }
    if sensitive || (failed && tool != "dialog") {
        return true;
    }
    let mentions = |k: &str| {
        args.get(k)
            .and_then(Value::as_str)
            .is_some_and(|s| s.to_lowercase().contains("pass"))
    };
    mentions("selector") || mentions("ref_label")
}

/// The arguments as logged: typed text replaced when it must be.
#[must_use]
pub fn logged_args(tool: &str, args: &Map<String, Value>, redact: bool) -> Value {
    let mut out = args.clone();
    if redact {
        for key in ["text", "value", "params"] {
            if out.contains_key(key) {
                out.insert(key.to_owned(), json!(REDACTED));
            }
        }
    }
    // Screenshot data and file contents never go in; paths do.
    if tool == "set_headers"
        && let Some(Value::Object(h)) = out.get_mut("headers")
    {
        {
            for (k, v) in h.iter_mut() {
                let lk = k.to_lowercase();
                if lk.contains("auth") || lk.contains("cookie") || lk.contains("token") || lk.contains("key")
                {
                    *v = json!(REDACTED);
                }
            }
        }
    }
    Value::Object(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[expect(clippy::needless_pass_by_value, reason = "tests pass json! literals")]
    fn args(v: Value) -> Map<String, Value> {
        v.as_object().cloned().unwrap_or_default()
    }

    #[test]
    fn redaction_rules() {
        let a = args(json!({ "ref": "e1", "text": "hunter2" }));
        assert!(must_redact("type", &a, true, false));
        assert!(
            must_redact("fill", &a, false, true),
            "a failed fill could have been a password"
        );
        assert!(!must_redact("type", &a, false, false));
        assert!(!must_redact("click", &a, true, false));
        let p = args(json!({ "selector": "input[name=password]", "text": "x" }));
        assert!(must_redact("type", &p, false, false));
        let logged = logged_args("type", &a, true);
        assert_eq!(logged.get("text"), Some(&json!(REDACTED)));
        assert_eq!(logged.get("ref"), Some(&json!("e1")));
        let h = args(json!({ "headers": { "Authorization": "Bearer x", "X-Trace": "1" } }));
        let lh = logged_args("set_headers", &h, false);
        assert_eq!(lh.pointer("/headers/Authorization"), Some(&json!(REDACTED)));
        assert_eq!(lh.pointer("/headers/X-Trace"), Some(&json!("1")));
    }

    #[test]
    fn writes_private_lines() -> Result<(), Box<dyn std::error::Error>> {
        use std::os::unix::fs::PermissionsExt;
        let t = tempfile::tempdir()?;
        let log = Audit::new(t.path().join("state/audit.log"));
        log.write(&json!({ "tool": "tabs" }))?;
        log.write(&json!({ "tool": "click" }))?;
        let text = fs::read_to_string(log.path())?;
        assert_eq!(text.lines().count(), 2);
        assert_eq!(fs::metadata(log.path())?.permissions().mode() & 0o777, 0o600);
        Ok(())
    }
}
