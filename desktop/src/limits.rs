//! T3 Code's usage limits page: one pooled card per quota window, one bar per
//! `ChatGPT` account, an account card with reset credits and T3's confirmation.
pub mod groups;
mod popup;
mod resets;
mod view;
pub use omarchycode::quota::{
    Member, Pace, Pool, credits_line, even_left, left, pace, pools, resets_in, single_account,
    time_until,
};

use crate::{Event, Studio};
use omarchycode::{UsageAccount, UsageWindow};
use rune::Tx;
use serde_json::Value;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

#[derive(Default)]
pub struct State {
    /// The usage popup over the sidebar's Usage button.
    pub open: bool,
    focus: Option<(String, String)>,
    review: Option<Review>,
    busy: Option<String>,
    status: Option<(String, String)>,
    /// Accounts just turned on or off, until the store says so too.
    pub switching: std::collections::BTreeMap<String, bool>,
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
    /// Open or close the usage popup.
    Toggle,
    Refresh,
    Page,
    Accounts,
    Providers,
    /// Claude Code's own reset menu, in a terminal.
    Claude(String),
}

pub enum Reply {
    Review(String, Result<Value, String>),
    Redeemed(String, Result<Value, String>),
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
        command: "codex".into(),
        added: true,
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
    /// Turns an account on or off. The switch moves at once, and a draft that
    /// would have started on an account turned off starts on another.
    pub fn switch_account(&mut self, name: String, on: bool) {
        self.accounts.limits.switching.insert(name.clone(), on);
        if !on && self.active.provider == name && self.blank_draft(&self.active) {
            let pool = self.pool_of(&name);
            let others = self.data.overview.providers.iter().take(64);
            // Another account of the same provider, before another provider.
            let next = others
                .filter(|p| p.name != name)
                .min_by_key(|p| self.pool_of(&p.name) != pool)
                .map(|p| p.name.clone());
            if let Some(next) = next {
                self.active.provider = next;
            }
        }
        self.write(crate::Change::Enable(name, on));
    }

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
            Input::Claude(name) => self.claude_resets(&name),
            Input::SignIn(name) => self.account_input(crate::accounts::Input::SignIn(name), tx),
            popup => self.usage_popup_input(&popup, tx),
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
            let cleared = |v: &Value| v.get("outcome").is_some_and(|o| o == "reset");
            if reply.as_ref().is_ok_and(cleared) {
                let _open = store.clear_account_limit(&name);
            }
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
            command: "codex".into(),
            added: true,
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
            .map_or_default(OffsetDateTime::unix_timestamp);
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
