//! T3 Code's usage limits page: one pooled card per quota window, one bar per
//! `ChatGPT` account, an account card with reset credits and T3's confirmation.
mod view;

use crate::{Event, Studio};
use omarchycode::{UsageAccount, UsageWindow};
use rune::Tx;
use serde_json::Value;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

#[derive(Default)]
pub struct State {
    focus: Option<(String, String)>,
    review: Option<Review>,
    busy: Option<String>,
    status: Option<(String, String)>,
}

struct Review {
    name: String,
    token: Option<String>,
}

#[derive(Clone)]
pub enum Input {
    Focus(String, String),
    Use(String),
    Confirm,
    Cancel,
    SignIn(String),
}

pub enum Reply {
    Review(String, Result<Value, String>),
    Redeemed(String, Result<Value, String>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Pace {
    Ahead,
    On,
    Under,
}

pub struct Member<'a> {
    pub index: usize,
    pub account: &'a UsageAccount,
    pub window: &'a UsageWindow,
}

pub struct Pool<'a> {
    pub label: &'a str,
    pub members: Vec<Member<'a>>,
}

/// Three `ChatGPT` accounts for renders: two spent, one with credits, one signed out.
pub fn sample_accounts() -> Vec<UsageAccount> {
    let later = |minutes: i64| {
        OffsetDateTime::now_utc()
            .checked_add(time::Duration::minutes(minutes))
            .and_then(|t| t.format(&Rfc3339).ok())
    };
    let soon = |days: i64| later(days.saturating_mul(1440));
    let account = |name: &str, used: f64, credits: u64, days: i64| UsageAccount {
        name: name.into(),
        enabled: name != "Third",
        signed_in: true,
        plan: Some("Pro Lite".into()),
        status: "Current".into(),
        windows: vec![
            UsageWindow {
                label: "5h".into(),
                used: (used / 3.).round(),
                resets_at: later(130),
                minutes: Some(300),
            },
            UsageWindow {
                label: "Weekly".into(),
                used,
                resets_at: soon(days),
                minutes: Some(10_080),
            },
        ],
        credits: Some(credits),
        credit_expires: (credits > 0).then(|| soon(5)).flatten(),
    };
    let mut third = account("Third", 0., 0, 7);
    third.signed_in = false;
    third.windows.clear();
    third.status = "Signed out".into();
    vec![
        account("Main", 100., 0, 5),
        account("Hydronautica", 100., 2, 6),
        third,
    ]
}

impl State {
    pub fn reviewing(&self) -> bool {
        self.review.is_some()
    }

    /// The confirmation as it looks once the live offer has arrived.
    pub fn sample_review(&mut self, name: &str) {
        self.focus = None;
        self.review = Some(Review {
            name: name.into(),
            token: Some("sample".into()),
        });
    }
}

pub fn now() -> i64 {
    OffsetDateTime::now_utc().unix_timestamp()
}

fn ends(window: &UsageWindow) -> Option<i64> {
    let raw = window.resets_at.as_deref()?;
    Some(OffsetDateTime::parse(raw, &Rfc3339).ok()?.unix_timestamp())
}

pub fn left(window: &UsageWindow) -> f64 {
    (100. - window.used).clamp(0., 100.)
}

/// T3's even pace: how much of the window would be left if spending were even.
pub fn even_left(window: &UsageWindow, now: i64) -> Option<f64> {
    let span = i64::try_from(window.minutes?).ok()?.checked_mul(60)?;
    let remaining = ends(window)?.checked_sub(now)?.clamp(0, span);
    let share = f64::from(u32::try_from(remaining).ok()?) / f64::from(u32::try_from(span).ok()?);
    Some((share * 100.).round())
}

pub fn pace(window: &UsageWindow, now: i64) -> Option<Pace> {
    let gap = left(window) - even_left(window, now)?;
    Some(if gap < -5. {
        Pace::Ahead
    } else if gap > 5. {
        Pace::Under
    } else {
        Pace::On
    })
}

/// "3d 4h", "5h 12m" or "8m" until a moment, or None once it has passed.
pub fn span_until(at: i64, now: i64) -> Option<String> {
    let secs = at.checked_sub(now).filter(|s| *s > 0)?;
    let (days, hours, mins) = (secs / 86_400, secs % 86_400 / 3600, secs % 3600 / 60);
    Some(if days > 0 {
        format!("{days}d {hours}h")
    } else if hours > 0 {
        format!("{hours}h {mins}m")
    } else {
        format!("{}m", mins.max(1))
    })
}

pub fn resets_in(window: &UsageWindow, now: i64) -> Option<String> {
    span_until(ends(window)?, now)
}

pub fn expires_in(account: &UsageAccount, now: i64) -> Option<String> {
    let raw = account.credit_expires.as_deref()?;
    span_until(
        OffsetDateTime::parse(raw, &Rfc3339).ok()?.unix_timestamp(),
        now,
    )
}

pub fn credits_line(account: &UsageAccount, now: i64) -> String {
    let n = account.credits.unwrap_or_default();
    if n == 0 {
        return "No reset credits banked".into();
    }
    let noun = if n == 1 {
        "reset credit"
    } else {
        "reset credits"
    };
    expires_in(account, now).map_or_else(
        || format!("{n} {noun} banked"),
        |e| format!("{n} {noun} banked · next expires in {e}"),
    )
}

/// Windows pooled by label, shortest window first, members in account order.
pub fn pools(accounts: &[UsageAccount]) -> Vec<Pool<'_>> {
    let mut pools: Vec<Pool<'_>> = Vec::new();
    for (index, account) in accounts.iter().enumerate().take(32) {
        for window in account.windows.iter().take(8) {
            let member = Member {
                index,
                account,
                window,
            };
            match pools.iter_mut().find(|p| p.label == window.label) {
                Some(pool) => pool.members.push(member),
                None => pools.push(Pool {
                    label: &window.label,
                    members: vec![member],
                }),
            }
        }
    }
    pools.sort_by_key(|p| {
        p.members
            .first()
            .and_then(|m| m.window.minutes)
            .unwrap_or(u64::MAX)
    });
    pools
}

impl Pool<'_> {
    fn count(&self) -> f64 {
        f64::from(u32::try_from(self.members.len()).unwrap_or(1).max(1))
    }

    pub fn remaining(&self) -> f64 {
        (self.members.iter().map(|m| left(m.window)).sum::<f64>() / self.count()).round()
    }

    /// What one reset credit would give back to the pool, as T3 shows it.
    pub fn restores(&self, member: &Member<'_>) -> Option<f64> {
        (member.account.credits.unwrap_or_default() > 0 && member.window.used > 0.)
            .then(|| (member.window.used / self.count()).round())
    }

    pub fn best_restore(&self) -> Option<f64> {
        self.members
            .iter()
            .filter_map(|m| self.restores(m))
            .reduce(f64::max)
    }

    pub fn pace(&self, now: i64) -> Option<Pace> {
        let evens: Vec<f64> = self
            .members
            .iter()
            .filter_map(|m| even_left(m.window, now))
            .collect();
        let n = f64::from(u32::try_from(evens.len()).ok().filter(|n| *n > 0)?);
        let gap = self.remaining() - evens.iter().sum::<f64>() / n;
        Some(if gap < -5. {
            Pace::Ahead
        } else if gap > 5. {
            Pace::Under
        } else {
            Pace::On
        })
    }
}

fn outcome(result: &Result<Value, String>) -> String {
    let value = match result {
        Ok(value) => value,
        Err(message) => return message.clone(),
    };
    match value.get("outcome").and_then(Value::as_str).unwrap_or("") {
        "reset" => "Reset applied. Your windows have cleared.",
        "nothingToReset" => "Nothing to reset right now.",
        "noCredit" => "No reset credit left.",
        "alreadyRedeemed" => "That credit was already redeemed.",
        "unavailable" => "This account does not offer reset credits.",
        _ => "Could not use the reset credit.",
    }
    .into()
}

impl Studio {
    pub fn limits(&mut self, input: Input, tx: &mut Tx) {
        let state = &mut self.accounts.limits;
        match input {
            Input::Focus(window, name) => {
                let next = Some((window, name));
                state.focus = if state.focus == next { None } else { next };
            }
            Input::Use(name) => self.review_reset(name),
            Input::Confirm => self.redeem_reset(),
            Input::Cancel => state.review = None,
            Input::SignIn(name) => self.account_input(crate::accounts::Input::SignIn(name), tx),
        }
    }

    fn review_reset(&mut self, name: String) {
        let Some(worker) = &self.worker else { return };
        let state = &mut self.accounts.limits;
        if state.busy.is_some() {
            return;
        }
        state.focus = None;
        state.status = None;
        state.review = Some(Review {
            name: name.clone(),
            token: None,
        });
        let job = worker.task(move |store| {
            let reply = store.reset_credit(&name, None).map_err(|e| e.to_string());
            Event::Reset(Reply::Review(name, reply))
        });
        if job.is_err() {
            self.accounts.limits.review = None;
        }
    }

    fn redeem_reset(&mut self) {
        let Some(worker) = &self.worker else { return };
        let state = &mut self.accounts.limits;
        let Some(Review {
            name,
            token: Some(token),
        }) = state.review.take()
        else {
            return;
        };
        state.busy = Some(name.clone());
        let job = worker.task(move |store| {
            let reply = store
                .reset_credit(&name, Some(&token))
                .map_err(|e| e.to_string());
            let _fresh = store.refresh_codex_usage(&name);
            Event::Reset(Reply::Redeemed(name, reply))
        });
        if job.is_err() {
            self.accounts.limits.busy = None;
        }
    }

    pub fn reset_reply(&mut self, reply: Reply) {
        let state = &mut self.accounts.limits;
        match reply {
            Reply::Review(name, Ok(value))
                if value.get("outcome").and_then(Value::as_str) == Some("review") =>
            {
                if let Some(review) = state.review.as_mut().filter(|r| r.name == name) {
                    review.token = value.get("review").and_then(Value::as_str).map(Into::into);
                }
            }
            Reply::Review(name, result) => {
                state.review = None;
                state.status = Some((name, outcome(&result)));
            }
            Reply::Redeemed(name, result) => {
                state.busy = None;
                state.status = Some((name, outcome(&result)));
                self.refresh();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account(name: &str, used: f64, credits: u64) -> UsageAccount {
        UsageAccount {
            name: name.into(),
            enabled: true,
            signed_in: true,
            plan: Some("Pro".into()),
            status: "Current".into(),
            windows: vec![UsageWindow {
                label: "Weekly".into(),
                used,
                resets_at: Some("2030-01-08T00:00:00Z".into()),
                minutes: Some(10_080),
            }],
            credits: Some(credits),
            credit_expires: None,
        }
    }

    #[test]
    fn pools_average_what_is_left_and_price_a_reset_against_the_pool() {
        let accounts = [
            account("A", 100., 1),
            account("B", 40., 0),
            account("C", 10., 0),
        ];
        let pools = pools(&accounts);
        let pool = pools
            .first()
            .map(|p| (p.label, p.remaining(), p.best_restore()));
        assert_eq!(pool, Some(("Weekly", 50., Some(33.))));
        let start = OffsetDateTime::parse("2030-01-01T00:00:00Z", &Rfc3339)
            .map(OffsetDateTime::unix_timestamp)
            .unwrap_or_default();
        let window = accounts.first().and_then(|a| a.windows.first());
        assert_eq!(window.and_then(|w| even_left(w, start)), Some(100.));
        assert_eq!(
            window.and_then(|w| resets_in(w, start)).as_deref(),
            Some("7d 0h")
        );
        assert!(window.and_then(|w| pace(w, start)) == Some(Pace::Ahead));
        assert_eq!(
            credits_line(&account("D", 0., 2), start),
            "2 reset credits banked"
        );
    }
}
