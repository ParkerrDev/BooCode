//! Telling an account that ran out of usage from any other provider error.
use crate::Error;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use time::{OffsetDateTime, UtcDateTime};

/// How a provider error reads once it is known to be about usage.
pub const OUT_OF_USAGE: &str = "This account is out of usage";
/// How long a limit without a reset time counts.
const UNKNOWN: i64 = 30 * 60;
/// The longest a reported reset is believed: a month and a day.
const LONGEST: i64 = 32 * 86_400;

/// A provider refused a turn for usage.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Limit {
    /// Unix seconds when it was refused.
    pub at: i64,
    /// When the provider said usage comes back.
    pub until: Option<i64>,
}

impl Limit {
    #[must_use]
    pub fn holds(&self, now: i64) -> bool {
        self.until
            .unwrap_or_else(|| self.at.saturating_add(UNKNOWN))
            > now
    }
}

const SIGNS: [&str; 14] = [
    "out of usage",
    "usage limit",
    "usage_limit",
    "usagelimitexceeded",
    "rate limit",
    "rate_limit",
    "rate-limit",
    "hit your limit",
    "session limit reached",
    "weekly limit reached",
    "quota exceeded",
    "exceeded your current quota",
    "insufficient_quota",
    "too many requests",
];

fn mentions(text: &str) -> bool {
    let text = text.to_ascii_lowercase();
    SIGNS.iter().any(|sign| text.contains(sign))
}

/// "2026-12-24 03:00 UTC", which [`limit`] reads back.
#[must_use]
pub fn moment(at: i64) -> Option<String> {
    let t = UtcDateTime::from_unix_timestamp(at).ok()?;
    Some(format!(
        "{:04}-{:02}-{:02} {:02}:{:02} UTC",
        t.year(),
        u8::from(t.month()),
        t.day(),
        t.hour(),
        t.minute()
    ))
}

fn parse_moment(text: &str) -> Option<i64> {
    let day = text.get(..10)?;
    let time = text.get(11..16)?;
    text.get(16..20).filter(|zone| *zone == " UTC")?;
    OffsetDateTime::parse(
        &format!("{day}T{time}:00Z"),
        &time::format_description::well_known::Rfc3339,
    )
    .ok()
    .map(OffsetDateTime::unix_timestamp)
}

/// The error for a turn the provider refused for usage.
pub(crate) fn exhausted_error(detail: &str, until: Option<i64>) -> Error {
    Error::Invalid(exhausted(detail, until))
}

/// One readable line for an account that ran out, with the provider's words.
#[must_use]
pub fn exhausted(detail: &str, until: Option<i64>) -> String {
    let detail = line(detail);
    let when = until
        .and_then(moment)
        .map_or_else(String::new, |t| format!(" until {t}"));
    let head = format!("{OUT_OF_USAGE}{when}.");
    if detail.is_empty() || detail.starts_with(OUT_OF_USAGE) {
        head
    } else {
        format!("{head} {detail}")
    }
}

/// A provider's words as one line of a readable length.
fn line(detail: &str) -> String {
    let words: Vec<_> = detail
        .split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|w| !w.is_empty())
        .collect();
    words.join(" ").chars().take(400).collect()
}

/// The error for any other failed turn: what happened, then the provider's
/// own reason, or `hint` when it gave none.
pub(crate) fn failed(what: &str, reason: &str, hint: &str) -> Error {
    let reason = line(reason);
    let reason = if reason.is_empty() { hint } else { &reason };
    Error::Invalid(format!("{what} {reason}").trim_end().to_owned())
}

/// What providers write when nobody is signed in.
const NOBODY: [&str; 8] = [
    "is signed out",
    "not logged in",
    "please run /login",
    "run `codex login`",
    "not authenticated",
    "not signed in",
    "no credentials found",
    "oauth token has expired",
];

/// Whether a provider error says that nobody is signed in to the account.
#[must_use]
pub fn signed_out(error: &str) -> bool {
    let error = error.to_ascii_lowercase();
    NOBODY.iter().any(|sign| error.contains(sign))
}

/// Read a provider error. `Some` when it says the account is out of usage or
/// rate limited, with the reset time when the text carries one.
#[must_use]
pub fn limit(error: &str, now: i64) -> Option<Limit> {
    if !mentions(error) {
        return None;
    }
    let until = error
        .split_once(" until ")
        .and_then(|(_, rest)| parse_moment(rest))
        // Older Claude Code writes "usage limit reached|1766545200".
        .or_else(|| error.rsplit_once('|')?.1.trim().parse().ok())
        .filter(|at| *at > now && *at < now.saturating_add(LONGEST));
    Some(Limit { at: now, until })
}

fn text<'a>(v: &'a Value, path: &str) -> Option<&'a str> {
    v.pointer(path).and_then(Value::as_str)
}

/// Codex's failed turn, whatever the reason.
pub(crate) fn codex_failed(turn: &Value) -> Error {
    let reason = text(turn, "/params/turn/error/message").unwrap_or_default();
    failed("Codex stopped before completing the turn.", reason, "")
}

/// Claude Code's failed result, whatever the reason.
pub(crate) fn claude_failed(result: &Value) -> Error {
    let reason = text(result, "/result")
        .or_else(|| text(result, "/errors/0"))
        .unwrap_or_default();
    let hint = "Check account and model settings.";
    failed("Claude Code did not complete the turn.", reason, hint)
}

/// `OpenCode`'s error event, whatever the reason.
pub(crate) fn opencode_failed(event: &Value) -> Error {
    let hint = "Check account, model and project settings.";
    failed("OpenCode failed.", opencode_words(event), hint)
}

fn opencode_words(event: &Value) -> &str {
    text(event, "/error/data/message")
        .or_else(|| text(event, "/error/message"))
        .unwrap_or_default()
}

/// Codex's failed turn, when usage was the reason.
pub(crate) fn codex(turn: &Value) -> Option<Error> {
    let info = turn.pointer("/params/turn/error/codexErrorInfo");
    let message = text(turn, "/params/turn/error/message").unwrap_or_default();
    let named = info.is_some_and(|v| mentions(&v.to_string()));
    (named || mentions(message)).then(|| exhausted_error(message, None))
}

/// The reset time in Claude Code's rate limit event, when it refused a request.
pub(crate) fn claude_event(event: &Value) -> Option<i64> {
    text(event, "/rate_limit_info/status").filter(|s| *s == "rejected")?;
    event
        .pointer("/rate_limit_info/resetsAt")
        .and_then(Value::as_i64)
}

/// Claude Code's failed result, when usage was the reason.
pub(crate) fn claude(result: &Value, until: Option<i64>) -> Option<Error> {
    let message = text(result, "/result").unwrap_or_default();
    let refused = result.get("api_error_status").and_then(Value::as_u64) == Some(429);
    if until.is_none() && !refused && !mentions(message) {
        return None;
    }
    let until = until.or_else(|| message.rsplit_once('|')?.1.trim().parse().ok());
    let message = message.split('|').next().unwrap_or_default();
    Some(exhausted_error(message, until))
}

/// `OpenCode`'s error event, when usage was the reason.
pub(crate) fn opencode(event: &Value) -> Option<Error> {
    let message = opencode_words(event);
    let refused = event
        .pointer("/error/data/statusCode")
        .and_then(Value::as_u64)
        == Some(429);
    (refused || mentions(message)).then(|| exhausted_error(message, None))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const NOW: i64 = 1_766_500_000;

    #[test]
    fn only_usage_errors_count() {
        for text in [
            "You've hit your usage limit. Try again in 3 days.",
            "Claude AI usage limit reached|1766545200",
            "Provider ended (exit status: 1). 429 Too Many Requests",
            "Provider ended (exit status: 1). RateLimitError: rate_limit_exceeded",
        ] {
            assert!(limit(text, NOW).is_some(), "{text}");
        }
        for text in [
            "Codex stopped before completing the turn",
            "Reply exceeds size limit",
            "Codex event limit reached",
            "Provider ended (exit status: 1). Permission denied",
            "Stopped",
        ] {
            assert!(limit(text, NOW).is_none(), "{text}");
        }
        assert_eq!(
            limit("Claude AI usage limit reached|1766545200", NOW).and_then(|l| l.until),
            Some(1_766_545_200)
        );
    }

    #[test]
    fn a_signed_out_account_is_not_an_empty_one() {
        for text in [
            "ChatGPT is signed out. Sign in once and send it again.",
            "Not logged in. Please run /login",
        ] {
            assert!(signed_out(text), "{text}");
            assert_eq!(limit(text, NOW), None, "{text}");
        }
        assert!(!signed_out("You've hit your usage limit."));
    }

    #[test]
    fn a_failed_turn_keeps_the_reason_the_provider_gave() {
        let turn = json!({"params":{"turn":{"error":{"message":"The model\nis not available."}}}});
        assert_eq!(
            codex_failed(&turn).to_string(),
            "Codex stopped before completing the turn. The model is not available."
        );
        let result = json!({"is_error":true,"result":"Not logged in. Please run /login"});
        assert!(signed_out(&claude_failed(&result).to_string()));
        let quiet = opencode_failed(&json!({"type":"error"})).to_string();
        assert_eq!(
            quiet,
            "OpenCode failed. Check account, model and project settings."
        );
    }

    #[test]
    fn the_reset_time_survives_the_error_text() {
        let until = NOW - NOW % 60 + 7_200;
        let text = exhausted("You've hit your\nlimit", Some(until));
        assert!(text.starts_with("This account is out of usage until 2025-12-23"));
        assert_eq!(limit(&text, NOW).and_then(|l| l.until), Some(until));
        // A date long gone or absurdly far is not believed.
        assert_eq!(limit(&text, until + 1).and_then(|l| l.until), None);
        let far = exhausted("", Some(NOW + LONGEST * 2));
        assert_eq!(limit(&far, NOW).and_then(|l| l.until), None);
    }

    #[test]
    fn a_limit_without_a_time_is_retried_later() {
        let open = Limit {
            at: NOW,
            until: None,
        };
        assert!(open.holds(NOW + 60));
        assert!(!open.holds(NOW + UNKNOWN));
        let dated = Limit {
            at: NOW,
            until: Some(NOW + 9_000),
        };
        assert!(dated.holds(NOW + UNKNOWN));
        assert!(!dated.holds(NOW + 9_000));
    }

    #[test]
    fn each_harness_event_is_understood() {
        let turn = json!({"params":{"turn":{"status":"failed","error":{
            "message":"You've hit your usage limit.","codexErrorInfo":"usageLimitExceeded"}}}});
        assert!(codex(&turn).is_some_and(|e| limit(&e.to_string(), NOW).is_some()));
        let other = json!({"params":{"turn":{"status":"failed","error":{
            "message":"stream disconnected","codexErrorInfo":{"httpConnectionFailed":{}}}}}});
        assert!(codex(&other).is_none());

        let event = json!({"type":"rate_limit_event","rate_limit_info":{
            "status":"rejected","resetsAt":NOW + 3_600,"rateLimitType":"five_hour"}});
        assert_eq!(claude_event(&event), Some(NOW + 3_600));
        let allowed = json!({"rate_limit_info":{"status":"allowed","resetsAt":NOW}});
        assert_eq!(claude_event(&allowed), None);
        let failed = json!({"is_error":true,"result":"Prompt is too long"});
        assert!(claude(&failed, None).is_none());
        let spent = json!({"is_error":true,"result":"You've hit your limit"});
        let error = claude(&spent, Some(NOW + 3_600)).map(|e| e.to_string());
        assert!(error.is_some_and(|e| limit(&e, NOW).is_some_and(|l| l.until.is_some())));

        let open =
            json!({"error":{"name":"APIError","data":{"message":"Slow down","statusCode":429}}});
        assert!(opencode(&open).is_some());
        let auth = json!({"error":{"data":{"message":"Invalid key","statusCode":401}}});
        assert!(opencode(&auth).is_none());
    }
}
