//! Append-only record of every privileged action.
//!
//! The point is that the user can answer "what did the agent do as root last
//! Tuesday" without trusting the agent's own account of it. Entries are
//! written before the command runs (so a command that hangs or wedges the box
//! still leaves a trace) and completed afterwards.
//!
//! The log is scrubbed on the way in like everything else: an audit trail that
//! captured the credential would be the single worst place to leak it.

use crate::config;
use crate::report::Say;
use crate::scrub::Scrubber;
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt as _;

/// How many entries `boocode sudo audit` shows when it is not told.
const DEFAULT_LISTING: usize = 30;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entry {
    pub at: String,
    pub event: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outcome: Option<String>,
    /// Whether the credential was actually needed and supplied.
    #[serde(default)]
    pub credential_used: bool,
    /// Non-zero means the scrubber caught the credential in this command's
    /// output. Worth a look: something printed it back.
    #[serde(default)]
    pub redactions: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
}

/// Seconds since the Unix epoch, rendered as RFC 3339 in UTC.
///
/// Hand-rolled rather than pulling in a date crate: this is the only place
/// the tool needs a calendar, and a dependency that parses timezone databases
/// is a poor trade for one timestamp.
#[must_use]
pub fn now_rfc3339() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_secs()).ok())
        .unwrap_or(0);
    rfc3339(secs)
}

/// `secs` after the epoch, as a date and a time of day in UTC.
fn rfc3339(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let tod = secs.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        tod / 3600,
        (tod % 3600) / 60,
        tod % 60
    )
}

/// Howard Hinnant's `civil_from_days`, the standard branch-free conversion
/// from a day count to a proleptic Gregorian date.
///
/// Every intermediate value is small (a day within a 400-year era, a year
/// within it, a day or a month within a year), so none of this arithmetic can
/// reach a limit; it is written in the saturating forms so that the reader
/// does not have to check.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z.saturating_add(719_468);
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = doe
        .saturating_sub(doe / 1460)
        .saturating_add(doe / 36_524)
        .saturating_sub(doe / 146_096)
        / 365;
    let y = yoe.saturating_add(era.saturating_mul(400));
    let leap_days = (yoe / 4).saturating_sub(yoe / 100);
    let doy = doe.saturating_sub(yoe.saturating_mul(365).saturating_add(leap_days));
    let mp = doy.saturating_mul(5).saturating_add(2) / 153;
    let days_before_month = mp.saturating_mul(153).saturating_add(2) / 5;
    let d = doy.saturating_sub(days_before_month).saturating_add(1);
    let m = if mp < 10 {
        mp.saturating_add(3)
    } else {
        mp.saturating_sub(9)
    };
    let year = if m <= 2 { y.saturating_add(1) } else { y };
    // A month is 1 to 12 and a day 1 to 31, so both fit.
    (
        year,
        u32::try_from(m).unwrap_or(1),
        u32::try_from(d).unwrap_or(1),
    )
}

/// Append one entry. Never fails the caller's operation: a broken audit log is
/// a problem to report, not a reason to refuse to run.
pub fn record(entry: &Entry, scrubber: Option<&Scrubber>) {
    let mut entry = entry.clone();
    if scrubber.is_none() {
        // Free-text fields are caller-supplied and could contain the
        // credential. Without a scrubber there is no way to know, so drop them
        // rather than write plaintext to a file that outlives the session.
        // The event, timestamp and exit code are still recorded.
        entry.command = entry
            .command
            .map(|_| "(withheld: no scrubber available)".into());
        entry.reason = entry
            .reason
            .map(|_| "(withheld: no scrubber available)".into());
    }
    let Ok(mut line) = serde_json::to_vec(&entry) else {
        return;
    };
    if let Some(s) = scrubber {
        // An entry that cannot be redacted is not written: nothing goes into
        // this file unscrubbed.
        let Ok((clean, _)) = s.scrub(&line) else {
            return;
        };
        line = clean;
    }
    line.push(b'\n');

    let path = config::audit_file();
    if config::ensure_private_dir(&config::state_dir()).is_err() {
        return;
    }
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(&path)
    {
        // As above: a log that cannot be written does not stop the work.
        let _ = f.write_all(&line);
    }
}

pub fn event(name: &str, outcome: &str) {
    record(
        &Entry {
            at: now_rfc3339(),
            event: name.to_string(),
            command: None,
            reason: None,
            exit_code: None,
            outcome: Some(outcome.to_string()),
            credential_used: false,
            redactions: 0,
            session: std::env::var("ELEVATE_SESSION").ok(),
        },
        None,
    );
}

/// Most recent `limit` entries, newest last.
pub fn tail(limit: usize) -> Vec<String> {
    let Ok(raw) = std::fs::read_to_string(config::audit_file()) else {
        return Vec::new();
    };
    // From the end, so that no more than `limit` lines are ever held.
    let mut entries: Vec<String> = raw
        .lines()
        .rev()
        .filter(|l| !l.trim().is_empty())
        .take(limit)
        .map(str::to_string)
        .collect();
    entries.reverse();
    entries
}

/// `boocode sudo audit [-n N]`: the recent entries, or a line saying there are none.
pub fn listing(args: &[String], out: &mut impl Say) {
    let limit = args
        .iter()
        .position(|a| a == "-n" || a == "--lines")
        .and_then(|at| args.get(at.checked_add(1)?))
        .and_then(|v| v.parse().ok())
        .unwrap_or(DEFAULT_LISTING);

    let lines = tail(limit);
    if lines.is_empty() {
        out.line(format!(
            "No audit entries yet ({}).",
            config::audit_file().display()
        ));
        return;
    }
    for line in lines {
        out.line(line);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn epoch_renders_correctly() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
    }

    #[test]
    fn handles_leap_days() {
        // 2024-02-29 is day 19782 of the epoch.
        assert_eq!(civil_from_days(19_782), (2024, 2, 29));
        // 2000-03-01, just past the 400-year leap rule.
        assert_eq!(civil_from_days(11_017), (2000, 3, 1));
    }

    #[test]
    fn dates_on_both_sides_of_every_kind_of_year_boundary() {
        for (days, date) in [
            (-1, (1969, 12, 31)),
            (58, (1970, 2, 28)),
            (59, (1970, 3, 1)),
            (364, (1970, 12, 31)),
            (365, (1971, 1, 1)),
            // 1900 was not a leap year; 2000 was.
            (-25_509, (1900, 2, 28)),
            (-25_508, (1900, 3, 1)),
            (11_016, (2000, 2, 29)),
            (20_736, (2026, 10, 10)),
            (47_540, (2100, 2, 28)),
            (47_541, (2100, 3, 1)),
        ] {
            assert_eq!(civil_from_days(days), date, "day {days}");
        }
    }

    #[test]
    fn a_timestamp_is_a_date_and_a_time_of_day_in_utc() {
        assert_eq!(rfc3339(0), "1970-01-01T00:00:00Z");
        assert_eq!(rfc3339(86_399), "1970-01-01T23:59:59Z");
        assert_eq!(rfc3339(1_791_654_360), "2026-10-10T17:46:00Z");
        assert_eq!(rfc3339(951_782_400), "2000-02-29T00:00:00Z");
        // and the one the clock gives has that shape too
        let now = now_rfc3339();
        assert_eq!(now.len(), 20, "{now}");
        assert!(now.ends_with('Z') && now.contains('T'), "{now}");
    }

    #[test]
    fn an_entry_is_one_line_of_json_without_the_fields_it_does_not_have() {
        let entry = Entry {
            at: "2026-10-10T17:46:00Z".into(),
            event: "sudo_run".into(),
            command: Some("systemctl restart bluetooth".into()),
            reason: None,
            exit_code: Some(0),
            outcome: Some("ok".into()),
            credential_used: true,
            redactions: 0,
            session: None,
        };
        assert_eq!(
            serde_json::to_string(&entry).unwrap(),
            "{\"at\":\"2026-10-10T17:46:00Z\",\"event\":\"sudo_run\",\
             \"command\":\"systemctl restart bluetooth\",\"exit_code\":0,\"outcome\":\"ok\",\
             \"credential_used\":true,\"redactions\":0}"
        );
    }
}
