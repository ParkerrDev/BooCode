//! T3 Code's usage view as a popup over the sidebar's Usage button: the same
//! sections, bars, reset times, pace, accounts and reset credits, in the
//! one-column layout T3 uses where there is little room.
use super::{
    Input, Member, Pool, even_left,
    groups::{Group, add_label, ticket},
    left, now, pools, resets_in,
    view::{FIGURE, MEDIUM, SMALL, act, badge, outline, pace_mark, quiet_status},
};
use crate::{
    Action, Panel, Studio,
    controls::{BODY, CAPTION, Icon, LABEL, TITLE, button, named, small},
    settings::Page,
    theme::Colors,
};
use num_traits::ToPrimitive;
use omarchycode::{UsageAccount, fallback::NEARLY_OUT};
use rune::{Align, El, ScrollSpec, Side, Tx, col, el, row, text};

const WIDTH: f32 = 384.;
const HEIGHT: f32 = 580.;

/// One account's share of a window: what is left, and a tick at even pace.
fn segment(c: Colors, member: &Member<'_>, now: i64) -> El {
    let share = left(member.window);
    let mut bar = el()
        .grow(1.)
        .w(0.)
        .min_w(0.)
        .h(20.)
        .radius(c.soft(6.))
        .fill(c.text.alpha(0.08));
    if share > 0. {
        let gone = ((100. - share) / 100.).to_f32().unwrap_or(1.);
        bar = bar.child(
            el().pin_frac(Some(0.), Some(0.), Some(gone), Some(0.))
                .radius(c.soft(6.))
                .fill(c.text.alpha(0.35)),
        );
    }
    if let Some(even) = even_left(member.window, now) {
        let at = (even / 100.).clamp(0.01, 0.99).to_f32().unwrap_or(0.5);
        bar = bar.child(
            el().absolute_frac(at, 0.1)
                .w(2.)
                .h(16.)
                .radius(1.)
                .fill(c.text),
        );
    }
    if member.account.credits.unwrap_or_default() > 0 {
        bar = bar.border(1., c.signal);
    }
    bar.child(
        row()
            .pin_frac(Some(0.), Some(0.), Some(0.), Some(0.))
            .center()
            .child(
                text(member.index.saturating_add(1).to_string())
                    .font(SMALL)
                    .color(c.text),
            ),
    )
}

impl Studio {
    /// The popup's own presses. The rest of [`Input`] is shared with the page.
    pub(super) fn usage_popup_input(&mut self, input: &Input, tx: &mut Tx) {
        match input {
            Input::Toggle => {
                let open = !self.accounts.limits.open;
                self.close_menus();
                self.accounts.limits.open = open;
            }
            Input::Refresh => {
                self.accounts.next_usage = None;
                self.refresh_limits(tx);
                self.refresh();
            }
            Input::Page => self.open_limits(tx),
            Input::Accounts => {
                self.show(Panel::Settings, tx);
                self.set_section(Page::Accounts);
            }
            Input::Providers => self.show(Panel::Providers, tx),
            _ => (),
        }
    }

    /// The full usage page, on its limits.
    pub fn open_limits(&mut self, tx: &mut Tx) {
        self.show(Panel::Settings, tx);
        self.set_section(Page::Usage);
        self.accounts.statistics.metric = crate::statistics::Metric::Limits;
    }

    pub fn usage_popup(&self) -> Option<El> {
        let state = &self.accounts.limits;
        if !state.open || self.panel.is_some_and(|p| self.popup(p)) || state.reviewing() {
            return None;
        }
        let c = self.data.colors;
        let now = now();
        let mut list = col()
            .key("usage-list")
            .w_full()
            .min_h(0.)
            .shrink()
            .scroll(ScrollSpec::default())
            .px(12.)
            .pb(12.)
            .gap(18.);
        let groups = self.usage_groups();
        if groups.is_empty() {
            list = list.child(
                text("No provider on this device reports subscription limits.")
                    .font(BODY)
                    .color(c.muted)
                    .wrap(),
            );
        }
        for group in groups.iter().take(16) {
            list = list.child(self.usage_section(group, now));
        }
        Some(
            self.attach(
                c.popover(col().key("usage-popup").w(WIDTH).max_h(HEIGHT))
                    .role("dialog")
                    .label("Usage")
                    .modal_tx(true, |s: &mut Self, _| s.accounts.limits.open = false)
                    .child(self.usage_head())
                    .child(list)
                    .child(el().h(1.).w_full().fill(c.line.alpha(0.6)))
                    .child(self.usage_foot()),
                "providers",
                (Side::Top, Align::Center, 6.),
            ),
        )
    }

    fn usage_head(&self) -> El {
        let c = self.data.colors;
        let busy = self.accounts.usage_pending;
        row()
            .h(44.)
            .pl(12.)
            .pr(8.)
            .gap(2.)
            .center_y()
            .child(text("Usage").font(TITLE).color(c.text))
            .child(el().grow(1.))
            .children(busy.then(|| text("Refreshing…").font(CAPTION).color(c.muted)))
            .child(
                small(
                    "usage-refresh",
                    "Refresh limits",
                    Icon::Refresh,
                    c,
                    act(Input::Refresh),
                )
                .disabled(busy),
            )
            .child(self.popout_usage())
            .child(small(
                "usage-page",
                "Open the full page",
                Icon::Out,
                c,
                act(Input::Page),
            ))
    }

    fn usage_foot(&self) -> El {
        let c = self.data.colors;
        row()
            .h(42.)
            .px(6.)
            .gap(2.)
            .center_y()
            .child(
                named(
                    "usage-accounts",
                    "Manage accounts",
                    Icon::People,
                    c,
                    act(Input::Accounts),
                )
                .h(28.),
            )
            .child(
                named(
                    "usage-providers",
                    "Providers",
                    Icon::Sliders,
                    c,
                    act(Input::Providers),
                )
                .h(28.),
            )
    }

    fn provider_head(&self, group: &Group) -> El {
        let c = self.data.colors;
        let mut head = row()
            .center_y()
            .gap(8.)
            .child(self.group_mark(group, 20.))
            .child(
                text(group.title.clone())
                    .font(TITLE)
                    .color(c.text)
                    .truncate()
                    .shrink(),
            )
            .child(el().grow(1.));
        head = head.children(self.reset_head(group));
        if let Some(command) = group.command {
            head = head.child(
                small(
                    format!("usage-add-{command}"),
                    add_label(command),
                    Icon::Add,
                    c,
                    Action::Account(crate::accounts::Input::New(command)),
                )
                .w(24.)
                .h(24.),
            );
        }
        head
    }

    /// The resets a provider has. Only Claude Code can use its own, so there
    /// the same words lead to it, or an icon that asks it for one.
    fn reset_head(&self, group: &Group) -> Option<El> {
        let c = self.data.colors;
        let credits = group.credits();
        let ready = |a: &&UsageAccount| a.credits.unwrap_or_default() > 0;
        let mut on = group.accounts.iter().filter(|a| a.enabled);
        let claude = on.clone().find(ready).or_else(|| on.next());
        let claude = claude.filter(|_| group.command == Some("claude"));
        let open = claude.map(|a| act(Input::Claude(a.name.clone())));
        if credits == 0 {
            let label = "Check for a usage reset";
            let icon = small("claude-resets", label, Icon::Ticket, c, open?);
            return Some(icon.w(24.).h(24.));
        }
        let words = if credits == 1 {
            "Usage reset available"
        } else {
            "Usage resets available"
        };
        let line = match open {
            Some(open) => button("claude-resets", "Use it in Claude Code", c, open)
                .help("Use it in Claude Code")
                .h(24.)
                .px(4.),
            None => row().center_y(),
        };
        Some(
            line.gap(8.)
                .child(text(words).font(CAPTION).color(c.text))
                .child(ticket(c, credits)),
        )
    }

    fn usage_section(&self, group: &Group, now: i64) -> El {
        let mut section = col()
            .key(format!("usage-section-{}", group.title))
            .gap(10.)
            .child(self.provider_head(group));
        for pool in pools(&group.accounts).iter().take(8) {
            section = section.child(self.window_card(pool, now));
        }
        for account in group
            .accounts
            .iter()
            .filter(|a| a.windows.is_empty() || !a.enabled)
            .take(16)
        {
            section = section.child(self.quiet_account(account));
        }
        section
    }

    /// T3's `PoolWindowCard` in one column.
    fn window_card(&self, pool: &Pool<'_>, now: i64) -> El {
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
        let mut card = col()
            .gap(10.)
            .padding(12.)
            .radius(c.soft(10.))
            .border(1., c.line.alpha(0.6))
            .child(
                row()
                    .center_y()
                    .child(text(pool.label.to_owned()).font(MEDIUM).color(c.text))
                    .child(el().grow(1.))
                    .children(self.pool_gain(pool)),
            )
            .child(figure);
        let mut bars = row().w_full().gap(4.);
        for member in pool.members.iter().take(32) {
            bars = bars.child(segment(c, member, now));
        }
        card = card.child(bars);
        let mut legend = col().gap(1.);
        for member in pool.members.iter().take(32) {
            legend = legend.child(self.legend_row(pool, member, now));
            if self.accounts.limits.focus.as_ref()
                == Some(&(pool.label.to_owned(), member.account.name.clone()))
            {
                legend = legend.child(
                    row()
                        .py(6.)
                        .child(self.account_card(pool, member, now).w_full()),
                );
            }
        }
        card.child(legend).children(self.reset_status(pool))
    }

    fn pool_gain(&self, pool: &Pool<'_>) -> Option<El> {
        let c = self.data.colors;
        let back = pool.best_restore().filter(|_| pool.members.len() > 1)?;
        Some(
            text(format!("↻ +{back:.0}% with a reset"))
                .font(SMALL)
                .color(c.muted),
        )
    }

    /// Number, name and percent left, then when it resets and its credits.
    fn legend_row(&self, pool: &Pool<'_>, member: &Member<'_>, now: i64) -> El {
        let c = self.data.colors;
        let account = member.account;
        let share = left(member.window);
        let mut line = button(
            format!("usage-{}-{}", pool.label, account.name),
            format!("{}: {share:.0}% left", account.name),
            c,
            act(Input::Focus(pool.label.to_owned(), account.name.clone())),
        )
        .h(28.)
        .px(4.)
        .gap(7.)
        .child(badge(c, member.index))
        .child(
            text(account.name.clone())
                .font(MEDIUM)
                .color(c.text)
                .truncate()
                .min_w(0.)
                .shrink(),
        )
        .child(
            text(format!("{share:.0}%"))
                .font(MEDIUM)
                .color(if share < NEARLY_OUT { c.muted } else { c.text }),
        )
        .child(el().grow(1.));
        if let Some(time) = resets_in(member.window, now) {
            line = line.child(text(format!("↻ {time}")).font(CAPTION).color(c.muted));
        }
        let credits = account.credits.unwrap_or_default();
        if credits > 0 {
            line = line.child(ticket(c, credits));
        }
        line
    }

    /// An account without windows, and why.
    fn quiet_account(&self, account: &UsageAccount) -> El {
        let c = self.data.colors;
        let reason = if account.enabled {
            quiet_status(account)
        } else {
            "Turned off"
        };
        let line = row()
            .h(28.)
            .px(4.)
            .gap(8.)
            .center_y()
            .child(
                text(account.name.clone())
                    .font(LABEL)
                    .color(c.text)
                    .truncate()
                    .min_w(0.)
                    .shrink(),
            )
            .child(el().grow(1.))
            .child(text(reason.to_owned()).font(CAPTION).color(c.muted));
        if !account.enabled {
            return line.child(self.account_switch("usage-switch", account));
        }
        if account.signed_in {
            return line;
        }
        line.child(outline(
            format!("usage-sign-in-{}", account.name),
            "Sign in",
            c,
            Action::Limits(Input::SignIn(account.name.clone())),
        ))
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        Panel, Studio,
        check::{click, open},
        samples::sample_usage_state,
        settings::Page,
    };
    use anyhow::Result;
    use omarchycode::Store;
    use rune::Runtime;

    fn window(dir: &tempfile::TempDir) -> Result<Runtime<Studio>> {
        let store = Store::at(dir.path())?;
        store.save_layout(&[store.thread(1, "Codex", None)?])?;
        let mut rt = open(dir, (1420., 900.))?;
        rt.update(|s, tx| {
            sample_usage_state(s);
            tx.settle();
        });
        rt.frame(0.);
        Ok(rt)
    }

    #[test]
    fn the_button_and_the_rows_open_the_popup_and_escape_closes_it() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut rt = window(&dir)?;
        for key in ["providers", "quota-Codex"] {
            click(&mut rt, key)?;
            assert!(rt.find("usage-popup").is_some(), "{key}");
            assert_eq!(rt.state.panel, None);
            rt.update(|s, tx| {
                s.dismiss(tx);
                tx.settle();
            });
            rt.frame(0.);
            assert!(rt.find("usage-popup").is_none(), "{key}");
        }
        click(&mut rt, "providers")?;
        rt.update(|s, tx| {
            s.notice_input(&crate::notices::Input::Toggle, tx);
            tx.settle();
        });
        rt.frame(0.);
        assert!(rt.find("usage-popup").is_none() && rt.find("notice-popup").is_some());
        Ok(())
    }

    #[test]
    fn the_popup_leads_to_the_page_accounts_and_providers() -> Result<()> {
        let dir = tempfile::tempdir()?;
        for (key, panel, page) in [
            ("usage-page", Panel::Settings, Some(Page::Usage)),
            ("usage-accounts", Panel::Settings, Some(Page::Accounts)),
            ("usage-providers", Panel::Providers, None),
        ] {
            let mut rt = window(&dir)?;
            click(&mut rt, "providers")?;
            click(&mut rt, key)?;
            assert_eq!(rt.state.panel, Some(panel), "{key}");
            assert!(page.is_none_or(|p| rt.state.section == p), "{key}");
            assert!(rt.find("usage-popup").is_none(), "{key}");
        }
        Ok(())
    }

    #[test]
    fn an_account_with_a_reset_offers_it() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut rt = window(&dir)?;
        click(&mut rt, "providers")?;
        click(&mut rt, "usage-5h-Studio")?;
        assert!(rt.find("limits-use-reset").is_none());
        click(&mut rt, "usage-5h-Travel")?;
        assert!(rt.find("limits-use-reset").is_some());
        Ok(())
    }
}
