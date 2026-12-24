//! What is installed, and which browsers are connected, as lines to show.

use std::fs;
use std::path::Path;

use serde_json::Value;

use crate::client;
use crate::install::Layout;
use crate::local::find_program;
use crate::paths::{self, EXTENSION_ID, HOST_NAME};

/// One line of the report.
pub struct Check {
    pub ok: bool,
    pub what: String,
    pub detail: String,
}

fn check(ok: bool, what: &str, detail: impl Into<String>) -> Check {
    Check {
        ok,
        what: what.to_owned(),
        detail: detail.into(),
    }
}

fn host_manifest(path: &Path) -> Check {
    let Ok(text) = fs::read_to_string(path) else {
        return check(false, "host manifest", format!("missing: {}", path.display()));
    };
    let m: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    let exe = m.get("path").and_then(Value::as_str).unwrap_or("");
    let origin = format!("chrome-extension://{EXTENSION_ID}/");
    let allows = m
        .get("allowed_origins")
        .and_then(Value::as_array)
        .is_some_and(|a| a.iter().any(|o| o.as_str() == Some(&origin)));
    let runs = Path::new(exe).is_file();
    check(
        allows && runs,
        "host manifest",
        format!(
            "{} -> {exe}{}",
            path.display(),
            if runs { "" } else { " (missing)" }
        ),
    )
}

fn brave_running() -> bool {
    let Ok(rd) = fs::read_dir("/proc") else {
        return false;
    };
    rd.take(100_000)
        .filter_map(Result::ok)
        .any(|e| fs::read_to_string(e.path().join("comm")).is_ok_and(|c| c.trim() == "brave"))
}

/// The whole report.
#[must_use]
pub fn report(l: &Layout) -> Vec<Check> {
    let mut out = Vec::new();
    let exe = std::env::current_exe().map_or_default(|p| p.display().to_string());
    out.push(check(
        true,
        "program",
        format!("{exe} {}", env!("CARGO_PKG_VERSION")),
    ));
    let ext = l.extension_dir();
    let version = fs::read_to_string(ext.join("manifest.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|m| m.get("version").and_then(Value::as_str).map(str::to_owned));
    out.push(check(
        version.is_some(),
        "extension",
        version.map_or_else(
            || format!("not installed in {}", ext.display()),
            |v| format!("{v} in {} (id {EXTENSION_ID})", ext.display()),
        ),
    ));
    for dir in l.host_dirs() {
        out.push(host_manifest(&dir.join(format!("{HOST_NAME}.json"))));
    }
    let flags = fs::read_to_string(l.flags_file()).unwrap_or_default();
    let listed = flags.lines().any(|line| {
        line.trim_start()
            .strip_prefix("--load-extension=")
            .is_some_and(|v| v.split(',').any(|d| d.trim() == ext.to_string_lossy()))
    });
    out.push(check(
        listed,
        "brave-flags.conf",
        if listed {
            "loads the extension"
        } else {
            "the extension is not on its --load-extension line"
        },
    ));
    let live = client::discover(&paths::socket_dir());
    let names: Vec<String> = live.iter().map(|b| b.name.clone()).collect();
    let detail = if names.is_empty() {
        if brave_running() {
            "none: Brave is running but has not loaded the extension; restart it once".to_owned()
        } else {
            "none: Brave is not running".to_owned()
        }
    } else {
        names.join(", ")
    };
    out.push(check(!names.is_empty(), "connected", detail));
    helpers(&mut out);
    out
}

/// The programs some tools need, and where the audit log is.
fn helpers(out: &mut Vec<Check>) {
    let ytdlp = find_program("yt-dlp", &["/usr/bin"]);
    out.push(check(
        ytdlp.is_some(),
        "yt-dlp",
        ytdlp.map_or_else(
            || "not found: download_video will not work".to_owned(),
            |p| p.display().to_string(),
        ),
    ));
    let webapp = find_program("omarchy-launch-webapp", &["/usr/share/omarchy/bin"]);
    out.push(check(
        webapp.is_some(),
        "omarchy-launch-webapp",
        webapp.map_or_else(
            || "not found: webapp_open will not work".to_owned(),
            |p| p.display().to_string(),
        ),
    ));
    let audit = paths::state_dir().map_or_default(|d| d.join("audit.log").display().to_string());
    out.push(check(true, "audit log", audit));
}
