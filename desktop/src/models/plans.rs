use super::{
    chart::graph,
    scores::{Update, value},
};
use crate::{
    Action, Event, Panel, Studio,
    controls::{CAPTION, CODE, Icon, LABEL, button, scroll},
    picker::{Choice, Input, effort_label},
    presets::Preset,
};
use omarchycode::{AccountStatus, PlanReport, PlanUsage, Provider};
use rune::{El, TextEdit, Tx, col, row, text};
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

mod cost;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Metric {
    #[default]
    Intelligence,
    Usage,
    Net,
}

#[derive(Clone)]
pub(crate) enum Command {
    Sort(Metric),
    Edit(String),
    Save,
    Cancel,
}

#[derive(Default)]
pub(crate) struct Plans {
    pub(super) visible: bool,
    loading: bool,
    checked: Option<Instant>,
    report: PlanReport,
    metric: Metric,
    editing: Option<String>,
    amount: TextEdit,
    error: Option<String>,
}

impl Plans {
    /// True while the worker reads the usage report or saves a fee.
    pub(crate) fn busy(&self) -> bool {
        self.loading
    }
}

impl Studio {
    pub(crate) fn toggle_plans(&mut self) {
        let plans = &mut self.selector.plans;
        plans.visible = !plans.visible;
        plans.editing = None;
        plans.error = None;
        if plans.visible {
            self.load_scores();
            self.request_plans(None);
        }
    }

    pub(crate) fn refresh_plans(&mut self, tx: &mut Tx) {
        if self.panel != Some(Panel::Models)
            || !self.selector.plans.visible
            || self.pending.quit
            || !self.library_ui.interactive
        {
            return;
        }
        let plans = &self.selector.plans;
        if plans.loading || plans.editing.is_some() {
            return;
        }
        let interval = Duration::from_secs(300);
        let elapsed = plans.checked.map_or(interval, |t| t.elapsed());
        if elapsed >= interval {
            self.load_scores();
            self.request_plans(None);
        }
        tx.wake_after(
            interval
                .saturating_sub(elapsed.min(interval))
                .max(Duration::from_secs(1)),
        );
    }

    fn request_plans(&mut self, save: Option<(String, PlanUsage, String)>) {
        let plans = &mut self.selector.plans;
        if plans.loading {
            return;
        }
        let Some(worker) = &self.worker else {
            return;
        };
        let interactive = self.library_ui.interactive;
        plans.checked = Some(Instant::now());
        let task = worker.task(move |store| {
            let home = interactive
                .then(|| std::env::var_os("HOME"))
                .flatten()
                .map(std::path::PathBuf::from);
            let result = (|| {
                if let Some((name, before, amount)) = save {
                    store.set_plan_fee(&name, &before, &amount)?;
                }
                store.plan_report(home.as_deref().unwrap_or_else(|| store.directory()))
            })();
            Event::Scores(Update::Plans(result.map_err(|e| e.to_string())))
        });
        match task {
            Ok(()) => plans.loading = true,
            Err(e) => plans.error = Some(e.to_string()),
        }
    }

    pub(super) fn accept_plans(&mut self, result: Result<PlanReport, String>) {
        let plans = &mut self.selector.plans;
        plans.loading = false;
        match result {
            Ok(report) => {
                plans.report = report;
                plans.editing = None;
                plans.error = None;
            }
            Err(e) => plans.error = Some(e),
        }
    }

    pub(crate) fn plan_input(&mut self, cmd: Command, tx: &mut Tx) {
        if self.panel != Some(Panel::Models) || !self.selector.plans.visible {
            return;
        }
        let plans = &mut self.selector.plans;
        match cmd {
            Command::Sort(metric) if plans.editing.is_none() => {
                plans.metric = metric;
                tx.scroll_to_instant("plans", 0., 0.);
            }
            Command::Edit(name) if !plans.loading && plans.editing.is_none() => {
                let Some(account) = plans.report.accounts.get(&name) else {
                    return;
                };
                plans.amount =
                    TextEdit::new(account.monthly_cents.map_or_else(String::new, |cents| {
                        format!("{:.2}", f64::from(cents) / 100.)
                    }));
                plans.editing = Some(name);
                plans.error = None;
                tx.focus("plan-amount", false);
            }
            Command::Cancel if !plans.loading => {
                plans.editing = None;
                plans.error = None;
            }
            Command::Save if !plans.loading => {
                let Some(name) = plans.editing.clone() else {
                    return;
                };
                let Some(account) = plans.report.accounts.get(&name).cloned() else {
                    return;
                };
                let amount = plans.amount.text.clone();
                self.request_plans(Some((name, account, amount)));
            }
            _ => {}
        }
    }

    pub(crate) fn suggested_account(&self, name: &str) -> Option<&Provider> {
        let account = self
            .data
            .overview
            .providers
            .iter()
            .find(|a| a.name == name)?;
        if !self.can_pick(name)
            || account.peak.is_some_and(|n| n >= 100.)
            || matches!(account.usage_status.as_str(), "Offline" | "Not connected")
            || matches!(
                self.accounts.known.get(name),
                Some(Ok(AccountStatus::SignedOut))
            )
        {
            return None;
        }
        Some(account)
    }

    fn measured_levels(&self, m: &Choice) -> Vec<(f32, Preset)> {
        let levels = m
            .levels
            .iter()
            .take(12)
            .map(|v| Some(v.as_str()))
            .chain(m.levels.is_empty().then_some(None));
        levels
            .filter_map(|level| {
                let v = self.selector.scores.get(&m.id, level.unwrap_or(""))?;
                Some((
                    value(v)?,
                    Preset {
                        provider: m.provider.clone(),
                        model: m.id.clone(),
                        effort: level.map(str::to_owned),
                    },
                ))
            })
            .collect()
    }

    /// Highest measured index for each effort. A tie favors the account with more
    /// reported quota left. No selection is sent until the user commits a stop.
    pub(crate) fn measured_presets(&self) -> Vec<Preset> {
        if !self.selector.scores.ready() || self.selector.scores.warning().is_some() {
            return vec![];
        }
        let mut best = BTreeMap::<String, (f32, f64, Preset)>::new();
        for p in self.data.profiles.iter().take(64) {
            let Some(account) = self.suggested_account(&p.name) else {
                continue;
            };
            let left = account.peak.map_or(-1., |n| 100. - n);
            for choice in self.catalog_for(p).iter().take(256) {
                if self.prefs.hidden.contains(&choice.key()) {
                    continue;
                }
                for (score, preset) in self.measured_levels(choice) {
                    let key = preset.effort.clone().unwrap_or_default();
                    let better = best.get(&key).is_none_or(|(old, remaining, _)| {
                        score.total_cmp(old).then(left.total_cmp(remaining)).is_gt()
                    });
                    if better {
                        best.insert(key, (score, left, preset));
                    }
                }
            }
        }
        let mut sorted = best.into_values().collect::<Vec<_>>();
        sorted.sort_by(|a, b| a.0.total_cmp(&b.0));
        sorted
            .into_iter()
            .rev()
            .take(crate::presets::MAX_PRESETS)
            .rev()
            .map(|(_, _, p)| p)
            .collect()
    }

    fn highest(&self, name: &str) -> Option<(f32, Preset)> {
        let profile = self.data.profiles.iter().find(|p| p.name == name)?;
        self.catalog_for(profile)
            .iter()
            .take(256)
            .filter(|m| !self.prefs.hidden.contains(&m.key()))
            .flat_map(|m| self.measured_levels(m))
            .max_by(|a, b| a.0.total_cmp(&b.0))
    }

    pub(super) fn plans(&self) -> El {
        let plans = &self.selector.plans;
        let mut list = scroll("plans").gap(10.);
        let mut rows: Vec<_> = self
            .data
            .overview
            .providers
            .iter()
            .take(64)
            .map(|p| {
                let best = (plans.metric == Metric::Intelligence)
                    .then(|| self.highest(&p.name))
                    .flatten();
                let account = plans.report.accounts.get(&p.name);
                let rank = match plans.metric {
                    Metric::Intelligence => best.as_ref().map(|v| f64::from(v.0)),
                    Metric::Usage => account.and_then(|a| a.api_usd),
                    Metric::Net => account.and_then(PlanUsage::net_usd),
                };
                (p, best, account, rank)
            })
            .collect();
        rows.sort_by(|a, b| b.3.partial_cmp(&a.3).unwrap_or(std::cmp::Ordering::Equal));
        let max = rows
            .iter()
            .filter_map(|(_, _, _, n)| *n)
            .map(f64::abs)
            .fold(0., f64::max);
        if let Some(reason) = &plans.error {
            list = list.child(
                text(reason.clone())
                    .font(CAPTION)
                    .color(self.data.colors.error)
                    .wrap_anywhere(),
            );
        }
        for (p, score, account, _) in rows {
            list = list.child(
                self.plan_row(p, score, account, max)
                    .key(format!("plan-row-{}", p.name)),
            );
        }
        self.plan_table(list)
    }

    fn plan_table(&self, list: El) -> El {
        let c = self.data.colors;
        let plans = &self.selector.plans;
        let mut tabs = row().center_y().gap(5.).flex_wrap().child(
            button("show-models", "Models", c, Action::Pick(Input::Plans))
                .child(Icon::Back.draw(14., c.text))
                .child(text("Models").font(LABEL).color(c.text)),
        );
        for (key, label, metric) in [
            ("index", "Intelligence", Metric::Intelligence),
            ("usage", "T3 usage", Metric::Usage),
            ("net", "Net value", Metric::Net),
        ] {
            let active = metric == plans.metric;
            let event = Action::Pick(Input::Plan(Command::Sort(metric)));
            tabs = tabs.child(
                button(format!("plans-{key}"), label, c, event)
                    .disabled(plans.editing.is_some())
                    .fill(if active { c.tint } else { c.rail })
                    .child(
                        text(label)
                            .font(LABEL)
                            .color(if active { c.text } else { c.muted }),
                    ),
            );
        }
        col()
            .grow(1.)
            .min_h(0.)
            .gap(8.)
            .child(tabs)
            .child(self.plan_caption())
            .child(list)
    }

    fn plan_row(
        &self,
        p: &Provider,
        best: Option<(f32, Preset)>,
        account: Option<&PlanUsage>,
        max: f64,
    ) -> El {
        use num_traits::ToPrimitive;
        let c = self.data.colors;
        let tier = account
            .and_then(|a| a.tier.as_ref())
            .map_or_else(|| p.name.clone(), |t| format!("{} · {t}", p.name));
        let remaining = p.peak.map_or_else(
            || format!("Quota · {}", p.usage_status),
            |used| format!("{:.0}% left", 100. - used),
        );
        let card = col().gap(5.).padding(9.).radius(8.).fill(c.surface).child(
            row()
                .center_y()
                .gap(8.)
                .child(self.provider_mark(&p.name, 16.))
                .child(
                    text(tier)
                        .font(LABEL)
                        .color(c.text)
                        .min_w(0.)
                        .grow(1.)
                        .shrink()
                        .truncate(),
                )
                .child(
                    text(remaining)
                        .font(CAPTION)
                        .color(c.muted)
                        .shrink()
                        .truncate(),
                ),
        );
        if self.selector.plans.metric == Metric::Intelligence {
            card.child(self.plan_measure(best, max.to_f32().unwrap_or_default()))
        } else if let Some(usage) = account {
            card.child(self.usage_detail(&p.name, usage, max))
        } else {
            card
        }
    }

    fn plan_measure(&self, best: Option<(f32, Preset)>, max: f32) -> El {
        let c = self.data.colors;
        let score = best.as_ref().map(|v| v.0);
        let model = best.map_or_else(
            || "No measured match".to_owned(),
            |(_, preset)| {
                let effort = preset
                    .effort
                    .as_deref()
                    .map(effort_label)
                    .unwrap_or_default();
                format!(
                    "{} {effort}",
                    self.model_name(&preset.provider, &preset.model)
                )
            },
        );
        row()
            .center_y()
            .gap(8.)
            .child(
                text(model)
                    .font(CAPTION)
                    .color(c.muted)
                    .w(220.)
                    .min_w(0.)
                    .shrink()
                    .truncate(),
            )
            .child(graph(score, max, c.accent, 6.).min_w(20.).grow(1.))
            .child(
                text(score.map_or_else(|| "n/a".into(), |v| format!("{v:.1}")))
                    .font(CODE)
                    .color(c.text),
            )
    }
}

#[cfg(test)]
mod tests;
