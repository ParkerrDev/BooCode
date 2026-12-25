//! Usage limits as people read them: accounts grouped by provider, windows
//! pooled across accounts, and whether spending runs ahead of an even pace.
use crate::{Profile, Provider, UsageAccount, UsageWindow};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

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

fn ends(window: &UsageWindow) -> Option<i64> {
    let raw = window.resets_at.as_deref()?;
    Some(OffsetDateTime::parse(raw, &Rfc3339).ok()?.unix_timestamp())
}

#[must_use]
pub fn left(window: &UsageWindow) -> f64 {
    (100. - window.used).clamp(0., 100.)
}

/// T3's even pace: how much of the window would be left if spending were even.
#[must_use]
pub fn even_left(window: &UsageWindow, now: i64) -> Option<f64> {
    let span = i64::try_from(window.minutes?).ok()?.checked_mul(60)?;
    let remaining = ends(window)?.checked_sub(now)?.clamp(0, span);
    let share = f64::from(u32::try_from(remaining).ok()?) / f64::from(u32::try_from(span).ok()?);
    Some((share * 100.).round())
}

#[must_use]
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
#[must_use]
pub fn span_until(at: i64, now: i64) -> Option<String> {
    crate::fallback::span(at, now)
}

/// Seconds until a window starts over.
#[must_use]
pub fn seconds_left(window: &UsageWindow, now: i64) -> Option<i64> {
    ends(window)?.checked_sub(now).filter(|s| *s > 0)
}

#[must_use]
pub fn resets_in(window: &UsageWindow, now: i64) -> Option<String> {
    span_until(ends(window)?, now)
}

#[must_use]
pub fn expires_in(account: &UsageAccount, now: i64) -> Option<String> {
    let raw = account.credit_expires.as_deref()?;
    span_until(now.checked_add(time_until(raw, now)?)?, now)
}

/// Seconds until a written time, or None once it has passed.
#[must_use]
pub fn time_until(raw: &str, now: i64) -> Option<i64> {
    let at = OffsetDateTime::parse(raw, &Rfc3339).ok()?.unix_timestamp();
    at.checked_sub(now).filter(|left| *left > 0)
}

#[must_use]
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
/// An account that is turned off does not count towards what is left.
#[must_use]
pub fn pools(accounts: &[UsageAccount]) -> Vec<Pool<'_>> {
    let mut pools: Vec<Pool<'_>> = Vec::new();
    for (index, account) in accounts.iter().enumerate().take(32) {
        for window in account.windows.iter().take(8).filter(|_| account.enabled) {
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

    #[must_use]
    pub fn remaining(&self) -> f64 {
        (self.members.iter().map(|m| left(m.window)).sum::<f64>() / self.count()).round()
    }

    /// What one reset credit would give back to the pool, as T3 shows it.
    #[must_use]
    pub fn restores(&self, member: &Member<'_>) -> Option<f64> {
        (member.account.credits.unwrap_or_default() > 0 && member.window.used > 0.)
            .then(|| (member.window.used / self.count()).round())
    }

    #[must_use]
    pub fn best_restore(&self) -> Option<f64> {
        self.members
            .iter()
            .filter_map(|m| self.restores(m))
            .reduce(f64::max)
    }

    #[must_use]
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

pub struct Group {
    pub title: String,
    /// The provider's command, when it can hold several accounts.
    pub command: Option<&'static str>,
    pub accounts: Vec<UsageAccount>,
}

/// The window that runs out first.
#[must_use]
pub fn tightest(account: &UsageAccount) -> Option<&UsageWindow> {
    account
        .windows
        .iter()
        .min_by(|a, b| left(a).total_cmp(&left(b)))
}

impl Group {
    pub fn measured(&self) -> impl Iterator<Item = (&UsageAccount, &UsageWindow)> {
        self.accounts
            .iter()
            .take(32)
            .filter(|a| a.enabled)
            .filter_map(|a| Some((a, tightest(a)?)))
    }

    /// Percent left across the accounts, each by its tightest window.
    #[must_use]
    pub fn remaining(&self) -> Option<f64> {
        let shares: Vec<f64> = self.measured().map(|(_, w)| left(w)).collect();
        let n = u32::try_from(shares.len()).ok().filter(|n| *n > 0)?;
        Some((shares.iter().sum::<f64>() / f64::from(n)).round())
    }

    #[must_use]
    pub fn credits(&self) -> u64 {
        self.accounts
            .iter()
            .filter(|a| a.enabled)
            .filter_map(|a| a.credits)
            .fold(0, u64::saturating_add)
    }
}

fn several(command: &str) -> Option<&'static str> {
    crate::MULTI_ACCOUNT.into_iter().find(|c| *c == command)
}

/// The provider behind a command.
#[must_use]
pub fn title(command: &str) -> Option<&'static str> {
    match command {
        "codex" => Some("Codex"),
        "claude" => Some("Claude"),
        "opencode" => Some("OpenCode"),
        "agy" | "antigravity" => Some("Antigravity"),
        "grok" => Some("Grok"),
        _ => None,
    }
}

/// An account as the list of enabled providers has it.
fn read(p: &Provider) -> UsageAccount {
    single_account(p).unwrap_or_else(|| UsageAccount {
        name: p.name.clone(),
        command: String::new(),
        added: false,
        enabled: true,
        signed_in: p.usage_status != "Not connected",
        plan: None,
        status: p.usage_status.clone(),
        windows: Vec::new(),
        credits: None,
        credit_expires: None,
    })
}

fn place(groups: &mut Vec<Group>, account: UsageAccount) {
    let name = title(&account.command).map_or_else(|| account.name.clone(), str::to_owned);
    match groups.iter_mut().find(|g| g.title == name) {
        Some(group) => group.accounts.push(account),
        None => groups.push(Group {
            title: name,
            command: several(&account.command),
            accounts: vec![account],
        }),
    }
}

/// Another provider's limits drawn the same way, as a pool of one.
#[must_use]
pub fn single_account(p: &Provider) -> Option<UsageAccount> {
    let windows: Vec<UsageWindow> = p
        .limits
        .iter()
        .filter(|l| !l.credit)
        .filter_map(|l| {
            Some(UsageWindow {
                label: l.label.clone(),
                used: l.used?,
                resets_at: l.resets_at.clone(),
                minutes: crate::fallback::window_minutes(&l.label),
            })
        })
        .collect();
    (!windows.is_empty()).then(|| UsageAccount {
        name: p.name.clone(),
        command: String::new(),
        added: false,
        enabled: true,
        signed_in: true,
        plan: None,
        status: p.usage_status.clone(),
        windows,
        // "2 free resets", as the usage reading words it.
        credits: p
            .limits
            .iter()
            .find(|l| l.credit)
            .and_then(|l| l.label.split_once(' ')?.0.parse().ok()),
        credit_expires: p
            .limits
            .iter()
            .find(|l| l.credit)
            .and_then(|l| l.resets_at.clone()),
    })
}

/// Every provider with an account that reports usage, or that could. `usage`
/// holds the `ChatGPT` accounts and those of the other providers.
#[must_use]
pub fn groups(
    (chatgpt, others): (&[UsageAccount], &[UsageAccount]),
    providers: &[Provider],
    profiles: &[Profile],
) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    for account in chatgpt.iter().chain(others) {
        // The command line's own account is read with the providers, which
        // also says when a reading has run out.
        let own = providers
            .iter()
            .find(|p| !account.added && p.name == account.name);
        let mut seen = own.map_or_else(|| account.clone(), read);
        seen.command.clone_from(&account.command);
        // The providers do not say what resets Claude Code has seen.
        if seen.credits.is_none() {
            seen.credits = account.credits;
            seen.credit_expires.clone_from(&account.credit_expires);
        }
        place(&mut groups, seen);
    }
    for provider in providers.iter().take(64) {
        let profile = profiles.iter().find(|p| p.name == provider.name);
        let command = profile.map_or("", |p| p.command.as_str());
        let listed = others.iter().any(|a| a.name == provider.name);
        if listed || (command == "codex" && !chatgpt.is_empty()) {
            continue;
        }
        let mut account = read(provider);
        // A provider that has limits shows without a reading right now.
        if account.windows.is_empty() && several(command).is_none() {
            continue;
        }
        command.clone_into(&mut account.command);
        place(&mut groups, account);
    }
    groups
}
