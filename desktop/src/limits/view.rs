use super::{
    Input, Member, Pace, Pool, credits_line, even_left, left, now, pace, pools, resets_in,
};
use crate::{
    Action, Studio,
    controls::{BODY, CAPTION, Icon, LABEL, button, named, primary},
    settings::{Page, switch},
    theme::Colors,
};
use num_traits::ToPrimitive;
use omarchycode::{UsageAccount, UsageWindow};
use rune::{El, TextStyle, col, el, row, text};

const MEDIUM: TextStyle = TextStyle::new(13., 560.);
const SMALL: TextStyle = TextStyle::new(11., 520.);
const FIGURE: TextStyle = TextStyle::new(30., 620.);

fn act(input: Input) -> Action {
    Action::Limits(input)
}

fn pace_icon(p: Pace) -> (Icon, &'static str) {
    match p {
        Pace::Ahead => (
            Icon::TrendUp,
            "Ahead of pace: spending faster than the window elapses",
        ),
        Pace::On => (Icon::Even, "On pace with the window"),
        Pace::Under => (
            Icon::TrendDown,
            "Under pace: headroom left for the rest of the window",
        ),
    }
}

fn pace_mark(c: Colors, p: Pace) -> El {
    let (icon, label) = pace_icon(p);
    el().label(label).help(label).child(icon.draw(14., c.muted))
}

/// T3's numbered account avatar.
fn badge(c: Colors, index: usize) -> El {
    row()
        .w(16.)
        .h(16.)
        .radius(8.)
        .center()
        .fill(c.text.alpha(0.12))
        .child(
            text(format!("{}", index.saturating_add(1)))
                .font(SMALL)
                .color(c.text),
        )
}

impl Studio {
    /// The Usage limits page: Codex pooled across every linked `ChatGPT` account.
    pub fn limits_page(&self, mut list: El) -> El {
        let c = self.data.colors;
        let others: Vec<UsageAccount> = self
            .data
            .overview
            .providers
            .iter()
            .filter(|p| !self.data.usage.iter().any(|a| a.name == p.name))
            .filter(|p| self.data.usage.is_empty() || !self.is_codex(&p.name))
            .filter_map(single_account)
            .collect();
        if self.data.usage.is_empty() && others.is_empty() {
            return list.child(
                text("No provider on this device reports subscription limits.")
                    .font(BODY)
                    .color(c.muted),
            );
        }
        if !self.data.usage.is_empty() {
            list = list.child(self.limit_section("Codex", &self.data.usage, true));
        }
        for account in others.iter().take(16) {
            list =
                list.child(self.limit_section(&account.name, std::slice::from_ref(account), false));
        }
        list
    }

    fn is_codex(&self, name: &str) -> bool {
        self.data
            .profiles
            .iter()
            .any(|p| p.name == name && p.command == "codex")
    }

    fn limit_section(&self, title: &str, accounts: &[UsageAccount], codex: bool) -> El {
        let c = self.data.colors;
        let mut head = row()
            .center_y()
            .gap(8.)
            .child(self.provider_mark(title, 20.))
            .child(text(title.to_owned()).font(MEDIUM).color(c.text))
            .child(el().grow(1.));
        if codex {
            head = head.child(
                named(
                    "limits-add-account",
                    "Add ChatGPT account",
                    Icon::Add,
                    c,
                    Action::Account(crate::accounts::Input::New("Codex")),
                )
                .h(28.),
            );
        }
        let now = now();
        let mut section = col().gap(12.).child(head);
        for pool in pools(accounts).iter().take(8) {
            section = section.child(self.pool_card(pool, now));
        }
        if codex {
            section = section.child(self.account_list(accounts));
        }
        section
    }

    fn pool_card(&self, pool: &Pool<'_>, now: i64) -> El {
        let c = self.data.colors;
        let mut figure = row()
            .gap(8.)
            .center_y()
            .child(
                text(format!("{:.0}%", pool.remaining()))
                    .font(FIGURE)
                    .color(c.text),
            )
            .child(text("left").font(BODY).color(c.muted));
        if let Some(p) = pool.pace(now) {
            figure = figure.child(pace_mark(c, p));
        }
        let mut summary = col()
            .w(176.)
            .gap(4.)
            .child(text(pool.label.to_owned()).font(MEDIUM).color(c.text))
            .child(figure);
        if pool.members.len() > 1
            && let Some(back) = pool.best_restore()
        {
            summary = summary.child(text(format!("↻ +{back:.0}%")).font(SMALL).color(c.text));
        }
        let mut bars = row().grow(1.).min_w(0.).gap(4.).center_y();
        for member in pool.members.iter().take(32) {
            bars = bars.child(self.account_bar(pool, member, now));
        }
        let mut card = col()
            .gap(12.)
            .padding(16.)
            .radius(10.)
            .border(1., c.line.alpha(0.6))
            .child(row().gap(24.).center_y().child(summary).child(bars));
        if let Some(member) = pool.members.iter().find(|m| {
            self.accounts.limits.focus.as_ref()
                == Some(&(pool.label.to_owned(), m.account.name.clone()))
        }) {
            card = card.child(self.account_card(pool, member, now));
        }
        card.children(self.reset_status(pool))
    }

    fn reset_status(&self, pool: &Pool<'_>) -> Option<El> {
        let c = self.data.colors;
        let state = &self.accounts.limits;
        let first = pool.members.first()?;
        let (name, message) = match (&state.busy, &state.status) {
            (Some(name), _) => (name.clone(), "Using reset credit…".to_owned()),
            (None, Some((name, message))) => (name.clone(), message.clone()),
            _ => return None,
        };
        // One line per page: under the first pool that holds the account.
        (first.window.label == pool.label && pool.members.iter().any(|m| m.account.name == name))
            .then(|| {
                row()
                    .key("limits-status")
                    .role("status")
                    .gap(4.)
                    .child(text(name).font(SMALL).color(c.text))
                    .child(text(message).font(SMALL).color(c.muted).wrap())
            })
    }

    fn account_bar(&self, pool: &Pool<'_>, member: &Member<'_>, now: i64) -> El {
        let c = self.data.colors;
        let w = member.window;
        let share = left(w);
        let name = &member.account.name;
        let summary = resets_in(w, now).map_or_else(
            || format!("{name}: {share:.0}% left"),
            |r| format!("{name}: {share:.0}% left, resets in {r}"),
        );
        let mut bar = button(
            format!("limit-{}-{name}", pool.label),
            summary,
            c,
            act(Input::Focus(pool.label.to_owned(), name.clone())),
        )
        .grow(1.)
        .w(0.)
        .min_w(0.)
        .h(20.)
        .px(0.)
        .radius(6.)
        .fill(c.text.alpha(0.08));
        let gone = ((100. - share) / 100.).to_f32().unwrap_or(1.);
        if share > 0. {
            bar = bar.child(
                el().pin_frac(Some(0.), Some(0.), Some(gone), Some(0.))
                    .radius(6.)
                    .fill(c.text.alpha(0.35)),
            );
        }
        if let Some(even) = even_left(w, now) {
            let at = (even / 100.).clamp(0.01, 0.99).to_f32().unwrap_or(0.5);
            bar = bar.child(
                el().absolute_frac(at, 0.1)
                    .w(2.)
                    .h(16.)
                    .radius(1.)
                    .fill(c.text),
            );
        }
        bar.child(self.bar_label(pool, member, now))
    }

    fn bar_label(&self, pool: &Pool<'_>, member: &Member<'_>, now: i64) -> El {
        let c = self.data.colors;
        let mut label = row()
            .pin_frac(Some(0.), Some(0.), Some(0.), Some(0.))
            .px(8.)
            .gap(6.)
            .center_y();
        if pool.members.len() > 1 {
            label = label
                .child(badge(c, member.index))
                .child(
                    text(member.account.name.clone())
                        .font(SMALL)
                        .color(c.text)
                        .truncate()
                        .shrink()
                        .min_w(0.),
                )
                .child(
                    text(format!("{:.0}%", left(member.window)))
                        .font(SMALL)
                        .color(c.text),
                );
        }
        label = label.child(el().grow(1.));
        let credits = member.account.credits.unwrap_or_default();
        let back = resets_in(member.window, now);
        if back.is_none() && credits == 0 {
            return label;
        }
        let mut chip = row()
            .gap(4.)
            .px(6.)
            .radius(4.)
            .fill(c.background.alpha(0.85))
            .center_y();
        if let Some(back) = back {
            chip = chip.child(text(format!("↻ {back}")).font(SMALL).color(c.text));
        }
        if credits > 0 {
            chip = chip
                .child(Icon::Refresh.draw(11., c.text))
                .child(text(credits.to_string()).font(SMALL).color(c.text));
        }
        label.child(chip)
    }
}

/// Another provider's limits drawn the same way, as a pool of one.
fn single_account(p: &omarchycode::Provider) -> Option<UsageAccount> {
    let windows: Vec<UsageWindow> = p
        .limits
        .iter()
        .filter(|l| !l.credit)
        .filter_map(|l| {
            Some(UsageWindow {
                label: l.label.clone(),
                used: l.used?,
                resets_at: l.resets_at.clone(),
                minutes: None,
            })
        })
        .collect();
    (!windows.is_empty()).then(|| UsageAccount {
        name: p.name.clone(),
        enabled: true,
        signed_in: true,
        plan: None,
        status: p.usage_status.clone(),
        windows,
        credits: None,
        credit_expires: None,
    })
}

impl Studio {
    /// T3's segment popover, shown under the pool for the chosen account.
    fn account_card(&self, pool: &Pool<'_>, member: &Member<'_>, now: i64) -> El {
        let c = self.data.colors;
        let a = member.account;
        let w = member.window;
        let rule = || el().h(1.).w_full().fill(c.line.alpha(0.6));
        let mut facts = col().gap(4.);
        if let Some(plan) = &a.plan {
            facts = facts.child(fact(c, "Plan", plan.clone()));
        }
        facts = facts.child(fact(
            c,
            "Signed in",
            if a.signed_in {
                "This device"
            } else {
                "Signed out"
            }
            .into(),
        ));
        let mut window = col()
            .gap(4.)
            .child(fact(c, "Left", format!("{:.0}%", left(w))));
        if let Some(at) = &w.resets_at {
            let when = short_time(at);
            let value = resets_in(w, now).map_or(when.clone(), |r| format!("{when} · in {r}"));
            window = window.child(fact(c, "Resets", value));
        }
        if let Some(even) = even_left(w, now) {
            let line = fact(c, "Even pace", format!("{even:.0}% left by now"));
            window = window.child(line.children(pace(w, now).map(|p| pace_mark(c, p))));
        }
        if let Some(back) = pool.restores(member) {
            window = window.child(fact(c, "Restores", format!("+{back:.0}% of pool")));
        }
        let mut card = col()
            .key("limits-account")
            .w(288.)
            .gap(10.)
            .padding(12.)
            .radius(10.)
            .fill(c.rail)
            .border(1., c.line)
            .child(
                row()
                    .gap(8.)
                    .center_y()
                    .child(badge(c, member.index))
                    .child(text(a.name.clone()).font(MEDIUM).color(c.text).truncate()),
            )
            .child(rule())
            .child(facts)
            .child(rule())
            .child(window);
        if a.credits.is_some() {
            card = card.child(rule()).child(self.credit_row(a, now));
        }
        card
    }

    fn credit_row(&self, a: &UsageAccount, now: i64) -> El {
        let c = self.data.colors;
        let mut line = row().gap(12.).center_y().child(
            text(credits_line(a, now))
                .font(SMALL)
                .color(c.muted)
                .wrap()
                .shrink(),
        );
        if a.credits.unwrap_or_default() > 0 {
            let busy = self.accounts.limits.busy.is_some();
            line = line.child(el().grow(1.)).child(
                outline(
                    "limits-use-reset",
                    if busy { "Using…" } else { "Use reset" },
                    c,
                    act(Input::Use(a.name.clone())),
                )
                .disabled(busy),
            );
        }
        line
    }

    /// Easier account management: every linked `ChatGPT` account in one list.
    fn account_list(&self, accounts: &[UsageAccount]) -> El {
        let c = self.data.colors;
        let mut list = col().gap(2.);
        for (index, a) in accounts.iter().enumerate().take(32) {
            let detail = match (&a.plan, a.signed_in) {
                (_, false) => "Signed out".to_owned(),
                (Some(plan), true) if a.status == "Current" => plan.clone(),
                (Some(plan), true) => format!("{plan} · {}", a.status),
                (None, true) if a.status == "Current" => String::new(),
                (None, true) => a.status.clone(),
            };
            let mut line = row()
                .key(format!("limits-row-{}", a.name))
                .h(36.)
                .gap(10.)
                .center_y()
                .child(badge(c, index))
                .child(
                    text(a.name.clone())
                        .font(LABEL)
                        .color(c.text)
                        .truncate()
                        .shrink(),
                )
                .child(
                    text(detail)
                        .font(CAPTION)
                        .color(c.muted)
                        .truncate()
                        .shrink(),
                )
                .child(el().grow(1.));
            if !a.signed_in {
                line = line.child(outline(
                    format!("limits-sign-in-{}", a.name),
                    "Sign in",
                    c,
                    act(Input::SignIn(a.name.clone())),
                ));
            }
            line = line
                .child(text("Model picker").font(CAPTION).color(c.muted))
                .child(
                    button(
                        format!("limits-picker-{}", a.name),
                        if a.enabled {
                            "Hide from model picker"
                        } else {
                            "Show in model picker"
                        },
                        c,
                        Action::Enabled(a.name.clone(), !a.enabled),
                    )
                    .px(4.)
                    .h(28.)
                    .child(switch(c, a.enabled)),
                );
            list = list.child(line);
        }
        list.child(row().pt(4.).child(named(
            "limits-manage",
            "Manage accounts",
            Icon::People,
            c,
            Action::Section(Page::Accounts),
        )))
    }

    /// T3's alert dialog for spending a reset credit.
    /// T3's dimmed backdrop under the dialog.
    pub fn reset_scrim(&self, width: f32, height: f32) -> Option<El> {
        self.accounts.limits.review.as_ref()?;
        Some(
            el().key("limits-scrim")
                .w(width)
                .h(height)
                .pin(Some(0.), Some(0.), None, None)
                .fill(self.data.colors.background.alpha(0.6)),
        )
    }

    pub fn reset_dialog(&self, width: f32, height: f32) -> Option<El> {
        let review = self.accounts.limits.review.as_ref()?;
        let c = self.data.colors;
        let w = (width - 32.).min(448.);
        let h = 176.;
        let ready = review.token.is_some();
        let confirm = primary("limits-use-credit", "Use credit", c, act(Input::Confirm))
            .disabled(!ready)
            .group_opacity(if ready { 1. } else { 0.5 }, 1.);
        Some(
            col()
                .key("limits-dialog")
                .role("alertdialog")
                .label("Use a reset credit?")
                .w(w)
                .h(h)
                .padding(24.)
                .gap(10.)
                .radius(16.)
                .fill(c.rail.mix(c.text, 0.009))
                .border(1., c.text.alpha(0.14))
                .pin(Some((width - w) / 2.), Some((height - h) / 2.), None, None)
                .modal_tx(true, |s: &mut Self, tx| s.limits(Input::Cancel, tx))
                .child(text("Use a reset credit?").font(TextStyle::new(18., 610.)).color(c.text))
                .child(
                    text("This redeems one credit on your account and clears the current rate-limit windows. It cannot be undone.")
                        .font(BODY)
                        .color(c.muted)
                        .wrap(),
                )
                .child(el().grow(1.))
                .child(
                    row()
                        .gap(8.)
                        .child(el().grow(1.))
                        .child(outline("limits-cancel", "Cancel", c, act(Input::Cancel)).h(36.).px(15.))
                        .child(confirm),
                ),
        )
    }
}

/// "Dec 20, 01:46 UTC", short enough for the account card.
fn short_time(raw: &str) -> String {
    use time::{OffsetDateTime, UtcOffset, format_description::well_known::Rfc3339};
    let Some(t) = OffsetDateTime::parse(raw, &Rfc3339)
        .ok()
        .and_then(|t| t.checked_to_offset(UtcOffset::UTC))
    else {
        return raw.into();
    };
    let month = t.month().to_string();
    format!(
        "{} {}, {:02}:{:02} UTC",
        month.get(..3).unwrap_or(&month),
        t.day(),
        t.hour(),
        t.minute()
    )
}

fn fact(c: Colors, label: &'static str, value: String) -> El {
    row()
        .gap(12.)
        .child(text(label).font(SMALL).color(c.muted).w(72.))
        .child(
            text(value)
                .font(SMALL)
                .color(c.text)
                .wrap()
                .shrink()
                .min_w(0.),
        )
}

/// T3's outline `xs` button.
fn outline(key: impl Into<String>, label: &'static str, c: Colors, action: Action) -> El {
    button(key, label, c, action)
        .h(24.)
        .px(8.)
        .radius(8.)
        .border(1., c.line)
        .child(text(label).font(SMALL).color(c.text))
}
