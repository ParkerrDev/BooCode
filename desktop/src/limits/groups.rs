//! Every account with usage, grouped by provider, and the sidebar's bars:
//! one row per provider, one segment per account.
use super::{Input, credits_line, left, now, resets_in};
use crate::{
    Action, Studio,
    controls::{CAPTION, Icon, button},
    theme::Colors,
};
use num_traits::ToPrimitive;
pub use omarchycode::quota::{Group, title};
use omarchycode::{UsageAccount, UsageWindow, fallback::NEARLY_OUT, quota};
use rune::{El, el, row, text};

/// One line per account, for the row's tip.
fn summary(group: &Group, now: i64) -> String {
    let mut lines = Vec::new();
    if let Some(share) = group.remaining() {
        lines.push(format!("{share:.0}% left"));
    }
    for (account, window) in group.measured() {
        let mut line = format!(
            "{}: {:.0}% of {} left",
            account.name,
            left(window),
            window.label
        );
        if let Some(time) = resets_in(window, now) {
            line = format!("{line}, resets in {time}");
        }
        if account.credits.unwrap_or_default() > 0 {
            line = format!("{line}. {}", credits_line(account, now));
        }
        lines.push(line);
    }
    lines.join("\n")
}

/// A ticket and how many resets are ready to use.
pub fn ticket(c: Colors, credits: u64) -> El {
    row()
        .center_y()
        .gap(3.)
        .h(16.)
        .px(5.)
        .radius(c.soft(5.))
        .fill(c.signal.alpha(0.18))
        .child(Icon::Ticket.draw(12., c.signal))
        .child(text(credits.to_string()).font(CAPTION).color(c.text))
}

fn segment(c: Colors, account: &UsageAccount, window: &UsageWindow) -> El {
    let share = left(window);
    let low = share < NEARLY_OUT;
    let mut bar = el().grow(1.).w(0.).min_w(3.).h(8.).radius(3.).fill(if low {
        c.error.alpha(0.3)
    } else {
        c.text.alpha(0.12)
    });
    if share > 0. {
        let gone = ((100. - share) / 100.).to_f32().unwrap_or(1.);
        bar = bar.child(
            el().pin_frac(Some(0.), Some(0.), Some(gone), Some(0.))
                .radius(3.)
                .fill(if low { c.error } else { c.text.alpha(0.6) }),
        );
    }
    if account.credits.unwrap_or_default() > 0 {
        bar = bar.border(1., c.signal);
    }
    bar
}

/// What the button that adds an account says.
pub fn add_label(command: &str) -> &'static str {
    match command {
        "codex" => "Add ChatGPT account",
        "claude" => "Add Claude account",
        "opencode" => "Add OpenCode account",
        "agy" => "Add Antigravity account",
        "grok" => "Add Grok account",
        _ => "Add account",
    }
}

impl Studio {
    /// Every provider with an account that reports usage, or that could.
    pub fn usage_groups(&self) -> Vec<Group> {
        let mut groups = quota::groups(
            (&self.data.usage, &self.data.accounts),
            &self.data.overview.providers,
            &self.data.profiles,
        );
        for account in groups.iter_mut().flat_map(|g| &mut g.accounts) {
            if let Some(on) = self.accounts.limits.switching.get(&account.name) {
                account.enabled = *on;
            }
        }
        groups
    }

    /// The sidebar's usage: a row per provider that opens the usage popup.
    pub fn usage_rows(&self, rail: El) -> El {
        let mut rail = rail.children(self.reset_line());
        let c = self.data.colors;
        let now = now();
        for group in self.usage_groups().iter().take(4) {
            let Some(share) = group.remaining() else {
                continue;
            };
            let mut bars = row().grow(1.).min_w(40.).gap(3.).center_y();
            for (account, window) in group.measured() {
                bars = bars.child(segment(c, account, window));
            }
            let credits = group.credits();
            let ready = if credits > 0 {
                ", usage reset available"
            } else {
                ""
            };
            // The pool's own mark: an account can be named anything.
            let known = title(&group.title.to_ascii_lowercase()).is_some();
            let first = group.accounts.first().map_or("", |a| a.name.as_str());
            let mark = if known { group.title.as_str() } else { first };
            let mut line = button(
                format!("quota-{}", group.title),
                format!("{} usage: {share:.0}% left{ready}", group.title),
                c,
                Action::Limits(Input::Toggle),
            )
            .h(25.)
            .help(summary(group, now))
            .child(self.provider_mark(mark, 14.))
            .child(
                text(group.title.clone())
                    .font(CAPTION)
                    .color(c.text)
                    .w(66.)
                    .shrink_by(0.)
                    .truncate(),
            )
            .child(bars)
            .child(text(format!("{share:.0}%")).font(CAPTION).color(c.muted));
            if credits > 0 {
                line = line.child(ticket(c, credits));
            }
            rail = rail.child(line);
        }
        rail
    }
}
