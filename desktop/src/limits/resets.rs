//! Usage resets that are ready: a line over the sidebar's usage that uses one,
//! and the way to Claude Code's own reset menu.
use super::{Input, credits_line, groups::ticket, now};
use crate::{
    Action, Event, Studio,
    controls::{CAPTION, button},
};
use omarchycode::UsageAccount;
use rune::{El, text};

impl Studio {
    /// Accounts with a reset to use, the one that expires first in front.
    pub fn ready_resets(&self) -> Vec<UsageAccount> {
        let mut ready: Vec<UsageAccount> = self
            .usage_groups()
            .into_iter()
            .flat_map(|g| g.accounts)
            .filter(|a| a.enabled && a.credits.unwrap_or_default() > 0)
            .collect();
        ready.sort_by_key(|a| (a.credit_expires.is_none(), a.credit_expires.clone()));
        ready
    }

    /// "Use reset" over the usage bars, while there is one.
    pub fn reset_line(&self) -> Option<El> {
        let c = self.data.colors;
        let ready = self.ready_resets();
        let first = ready.first()?;
        let credits = ready
            .iter()
            .filter_map(|a| a.credits)
            .fold(0, u64::saturating_add);
        let linked = self.data.usage.iter().any(|u| u.name == first.name);
        // A linked account redeems its credit here, Claude's own program does
        // it for Claude, and the command line's account shows what it has.
        let action = if first.command == "claude" {
            Input::Claude(first.name.clone())
        } else if linked {
            Input::Use(first.name.clone())
        } else {
            Input::Toggle
        };
        Some(
            button(
                "reset-ready",
                "Use a usage reset",
                c,
                Action::Limits(action),
            )
            .h(30.)
            .fill(c.signal.alpha(0.12))
            .border(1., c.signal.alpha(0.35))
            .help(format!("{}: {}", first.name, credits_line(first, now())))
            .child(ticket(c, credits))
            .child(
                text(format!("Reset ready on {}", first.name))
                    .font(CAPTION)
                    .color(c.text)
                    .grow(1.)
                    .min_w(0.)
                    .shrink()
                    .truncate(),
            )
            .child(text("Use").font(CAPTION).color(c.signal)),
        )
    }

    /// Opens Claude Code's reset menu, which lists what there is and asks
    /// before it uses anything. Nobody else may use a Claude reset.
    pub(super) fn claude_resets(&mut self, name: &str) {
        let Some(worker) = &self.worker else { return };
        let Some(profile) = self.data.profiles.iter().find(|p| p.name == name).cloned() else {
            return;
        };
        let task = worker.task(move |_| match profile.reset_terminal() {
            Ok(()) => Event::Refresh,
            Err(e) => Event::Failed(e.to_string()),
        });
        if let Err(e) = task {
            self.note = Some(e.to_string());
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::check::{click, open};
    use anyhow::Result;

    #[test]
    fn a_ready_reset_stands_over_the_usage_until_it_is_used() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut rt = open(&dir, (1420., 900.))?;
        assert!(rt.find("reset-ready").is_none());
        rt.update(|s, _| s.data.usage = crate::limits::sample_accounts());
        rt.frame(0.);
        assert!(rt.find("reset-ready").is_some());
        // A press asks first. Nothing is redeemed by it.
        click(&mut rt, "reset-ready")?;
        assert!(
            rt.state
                .ready_resets()
                .first()
                .is_some_and(|a| a.credits > Some(0))
        );
        rt.update(|s, _| s.data.usage.iter_mut().for_each(|a| a.credits = Some(0)));
        rt.frame(0.);
        rt.settle_all();
        assert!(rt.find("reset-ready").is_none());
        Ok(())
    }
}
