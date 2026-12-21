//! The rest of T3 Code's Usage page: cost and tokens over a chosen range, from
//! what each reply's provider reported to P3 Code.
mod chart;
mod curve;
mod view;

use crate::{Event, Studio};
use omarchycode::statistics::{Range, Statistics};
use rune::Color;

/// T3's Usage page tabs. Limits is the page G13-limits built and T3's default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Metric {
    Cost,
    Tokens,
    #[default]
    Limits,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Breakdown {
    #[default]
    Model,
    Time,
}

#[derive(Default)]
pub struct State {
    pub metric: Metric,
    pub range: Range,
    pub breakdown: Breakdown,
    report: Option<Result<Statistics, String>>,
    loading: bool,
    /// Read again when the read in flight returns: the store changed meanwhile.
    again: bool,
    /// The model row whose details are open, as `harness:model`.
    open: Option<String>,
}

#[derive(Clone)]
pub enum Input {
    Metric(Metric),
    Range(Range),
    Breakdown(Breakdown),
    /// Open or close a model's details.
    Model(String),
    Refresh,
}

impl State {
    /// Whether the chosen range is on screen, for renders and tests.
    pub fn ready(&self) -> bool {
        !self.loading
            && self
                .report
                .as_ref()
                .is_some_and(|r| r.as_ref().is_ok_and(|s| s.range == self.range))
    }
}

impl Metric {
    pub const ALL: [Self; 3] = [Self::Cost, Self::Tokens, Self::Limits];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Cost => "Cost",
            Self::Tokens => "Tokens",
            Self::Limits => "Limits",
        }
    }
}

pub const fn range_label(range: Range) -> &'static str {
    match range {
        Range::Day => "Past 24h",
        Range::Week => "7 days",
        Range::Month => "30 days",
        Range::Quarter => "90 days",
    }
}

impl Studio {
    pub fn usage_shortcut(&mut self, event: &rune::KeyEvent, tx: &mut rune::Tx) -> bool {
        use crate::settings::Page;
        use rune::Key;
        if self.panel != Some(crate::Panel::Settings)
            || self.visible_section(&self.settings_filter.text.trim().to_lowercase())
                != Some(Page::Usage)
        {
            return false;
        }
        let mods = event.mods;
        let input = match &event.key {
            Key::Text(key) if mods == rune::Mods::NONE => match key.as_str() {
                "c" | "C" => Input::Metric(Metric::Cost),
                "t" | "T" => Input::Metric(Metric::Tokens),
                "l" | "L" => Input::Metric(Metric::Limits),
                _ => return false,
            },
            Key::Command(key) if mods.cmd && mods.shift && !mods.alt => {
                let range = match key {
                    '1' | '!' => Range::Day,
                    '2' | '@' => Range::Week,
                    '3' | '#' => Range::Month,
                    '4' | '$' => Range::Quarter,
                    _ => return false,
                };
                if self.accounts.statistics.metric == Metric::Limits {
                    return true;
                }
                Input::Range(range)
            }
            _ => return false,
        };
        if self.accounts.limits.reviewing() {
            return true;
        }
        if self.settings_filter.focused {
            return matches!(input, Input::Range(_));
        }
        self.act(crate::Action::Statistics(input), tx);
        true
    }

    pub fn statistics(&mut self, input: Input) {
        let state = &mut self.accounts.statistics;
        match input {
            Input::Metric(metric) => {
                let entering = state.metric == Metric::Limits && metric != Metric::Limits;
                state.metric = metric;
                if entering {
                    self.read_statistics();
                }
            }
            Input::Range(range) if range != state.range => {
                state.range = range;
                state.report = None;
                state.open = None;
                self.read_statistics();
            }
            Input::Range(_) => (),
            Input::Breakdown(breakdown) => state.breakdown = breakdown,
            Input::Model(key) => {
                state.open = (state.open.as_deref() != Some(key.as_str())).then_some(key);
            }
            Input::Refresh => self.read_statistics(),
        }
    }

    /// Read the chosen range again, keeping the figures on screen until it
    /// arrives. Limits has its own refresh.
    pub fn read_statistics(&mut self) {
        let state = &mut self.accounts.statistics;
        if state.metric == Metric::Limits {
            return;
        }
        if state.loading {
            state.again = true;
            return;
        }
        let Some(worker) = &self.worker else { return };
        let range = state.range;
        let job = worker.task(move |store| {
            let report = store.usage_statistics(range, crate::limits::now());
            Event::Statistics(range, Box::new(report.map_err(|e| e.to_string())))
        });
        state.loading = job.is_ok();
        state.again = false;
    }

    pub fn statistics_loaded(&mut self, range: Range, report: Result<Statistics, String>) {
        let state = &mut self.accounts.statistics;
        state.loading = false;
        let current = range == state.range;
        if current {
            state.report = Some(report);
        }
        if state.again || !current {
            self.read_statistics();
        }
    }
}

/// T3's provider names for the harnesses P3 Code runs.
pub fn provider_label(harness: &str) -> String {
    match harness {
        "codex" => "Codex".into(),
        "claude" => "Claude Code".into(),
        "opencode" => "OpenCode".into(),
        "grok" => "Grok".into(),
        "agy" => "Antigravity".into(),
        "pi" => "Pi".into(),
        "muse" => "Muse Code".into(),
        "bs" => "Brainshell".into(),
        "tasto" => "ChatGPT".into(),
        other => {
            let mut letters = other.chars();
            letters.next().map_or_else(String::new, |first| {
                first.to_uppercase().chain(letters).collect()
            })
        }
    }
}

/// T3's series colors. Red and green stay free for errors and wins.
pub fn provider_color(c: crate::theme::Colors, harness: &str) -> Color {
    match harness {
        "codex" | "tasto" => c.text,
        "claude" => Color::srgb(0x00d9_7757),
        "opencode" => Color::srgb(0x005b_9bbd),
        "grok" => c.text.mix(c.background, 0.28),
        "agy" => Color::srgb(0x008c_7bd1),
        "muse" => Color::srgb(0x0008_66ff),
        _ => c.text.mix(c.background, 0.5),
    }
}

/// T3's token figures: 950, 1.23K, 12.3K, 123K, 1.20M.
pub fn tokens(n: u64) -> String {
    if n < 1000 {
        return n.to_string();
    }
    let mut scaled = f64::from(u32::try_from(n / 1000).unwrap_or(u32::MAX))
        + f64::from(u32::try_from(n % 1000).unwrap_or(0)) / 1000.;
    let mut unit: usize = 0;
    for _ in 0..3 {
        if trim(scaled).parse::<f64>().unwrap_or(scaled) < 1000. {
            break;
        }
        scaled /= 1000.;
        unit = unit.saturating_add(1);
    }
    let suffix = ["K", "M", "B", "T"].get(unit).copied().unwrap_or("T");
    format!("{}{suffix}", trim(scaled))
}

fn trim(value: f64) -> String {
    let digits = if value >= 100. {
        0
    } else if value >= 10. {
        1
    } else {
        2
    };
    let fixed = format!("{value:.digits$}");
    match fixed.split_once('.') {
        Some((whole, part)) if part.bytes().all(|b| b == b'0') => whole.to_owned(),
        _ => fixed,
    }
}

/// "$1,234.56", as T3 formats dollars.
pub fn usd(value: f64) -> String {
    let cents = format!("{:.2}", value.max(0.));
    let (whole, part) = cents.split_once('.').unwrap_or((&cents, "00"));
    let mut grouped = String::new();
    for (i, digit) in whole.chars().enumerate() {
        let left = whole.len().saturating_sub(i);
        if i > 0 && left % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    format!("${grouped}.{part}")
}

fn price(point: omarchycode::statistics::Point) -> String {
    match point.cost() {
        None => "Unpriced".into(),
        Some(value) if point.unpriced > 0 => format!("{} partial", usd(value)),
        Some(value) => usd(value),
    }
}

/// T3's share: one decimal, never 0% for something or 100% for less than all.
pub fn percent(share: f64) -> String {
    let p = share * 100.;
    if p > 0. && p < 0.1 {
        "<0.1%".into()
    } else if p < 100. && p > 99.9 {
        ">99.9%".into()
    } else {
        format!("{p:.1}%")
    }
}

/// "Dec 13" for a day, "Dec 13, 14:00" for an hour.
pub fn period_title(period: &str) -> String {
    match period.split_once(' ') {
        Some((day, _)) => format!("{}, {}", period_label(day), period_label(period)),
        None => period_label(period),
    }
}

/// "Dec 13" for a day, "14:00" for an hour.
pub fn period_label(period: &str) -> String {
    if let Some((_, hour)) = period.split_once(' ') {
        return hour.to_owned();
    }
    let month = period
        .get(5..7)
        .and_then(|m| m.parse::<usize>().ok())
        .and_then(|m| m.checked_sub(1));
    let names = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let day = period.get(8..10).and_then(|d| d.parse::<u8>().ok());
    match (month.and_then(|m| names.get(m)), day) {
        (Some(name), Some(day)) => format!("{name} {day}"),
        _ => period.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::{
        Panel,
        check::{click, open},
        settings::Page,
        tests::workspace,
    };
    use anyhow::Context;
    use omarchycode::statistics::{ModelUsage, Tokens};
    use rune::{Key, KeyEvent, Mods, Runtime};

    fn usage_store(dir: &tempfile::TempDir) -> anyhow::Result<omarchycode::Store> {
        std::fs::write(
            dir.path().join("providers.json"),
            r#"[{"name":"Echo","command":"cat","args":[]}]"#,
        )?;
        Ok(omarchycode::Store::at(dir.path())?)
    }

    fn usage(model: &str, tokens: u64, cost_usd: Option<f64>) -> ModelUsage {
        ModelUsage {
            model: Some(model.into()),
            tokens: Some(Tokens {
                output: tokens,
                ..Tokens::default()
            }),
            cost_usd,
        }
    }

    #[test]
    fn model_and_provider_periods_include_every_report_once() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let store = usage_store(&dir)?;
        let thread = store.thread(1, "Echo", None)?;
        let now = 1_800_009_000_i64;
        let earlier = now.saturating_sub(172_800);
        let record = |name: &str, at, rows: &[ModelUsage]| {
            store.record_reply((thread, "reply"), (name, at), rows, None)
        };
        record("a", earlier, &[usage("shared", 11, None)])?;
        record(
            "a",
            now,
            &[usage("shared", 3, Some(0.)), usage("second", 4, None)],
        )?;
        record("a", now, &[usage("shared", 8, Some(1.25))])?;
        for provider in ["b", "c", "d", "e", "f", "g"] {
            record(provider, now, &[usage("shared", 2, Some(0.25))])?;
        }
        record("empty", now, &[])?;
        record(
            "future",
            now.saturating_add(1),
            &[usage("shared", 100, Some(10.))],
        )?;
        for range in Range::ALL {
            let report = store.usage_statistics(range, now)?;
            let last = report.periods.len().saturating_sub(1);
            let total = report.period_total(last);
            assert_eq!((total.tokens, total.priced, total.unpriced), (27, 8, 1));
            assert_eq!(price(total), "$2.75 partial");
            assert_eq!(report.unreported(), 1);
            let model = report
                .models
                .iter()
                .find(|m| m.harness == "a" && m.model.as_deref() == Some("shared"))
                .context("shared model")?;
            assert_eq!(model.series.len(), report.periods.len());
            let current = model.series.last().context("last period")?;
            assert_eq!(
                (current.tokens, current.cost(), current.priced),
                (11, Some(1.25), 2)
            );
            if range.hourly() {
                assert_eq!(model.tokens.processed(), 11);
            } else {
                let previous = report.period_total(last.saturating_sub(2));
                assert_eq!((previous.tokens, previous.cost()), (11, None));
                assert_eq!(model.series.get(last.saturating_sub(2)), Some(&previous));
            }
        }
        Ok(())
    }

    #[test]
    fn model_and_period_controls_show_the_selected_data() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let store = usage_store(&dir)?;
        let id = store.thread(1, "Echo", None)?;
        let now = 1_800_009_000_i64;
        store.record_reply(
            (id, "reply"),
            ("claude", now),
            &[usage("alpha", 3, Some(1.))],
            None,
        )?;
        store.record_reply(
            (id, "reply"),
            ("codex", now),
            &[usage("beta", 5, None)],
            None,
        )?;
        for (width, range, key) in [(1420., Range::Month, "day"), (680., Range::Day, "hour")] {
            let report = store.usage_statistics(range, now)?;
            let last = report.periods.len().saturating_sub(1);
            let mut rt = open(&dir, (width, 2000.))?;
            rt.update(move |s, tx| {
                s.show(Panel::Settings, tx);
                s.set_section(Page::Usage);
                let state = &mut s.accounts.statistics;
                state.metric = Metric::Tokens;
                state.range = range;
                state.report = Some(Ok(report));
                tx.settle();
            });
            rt.frame(0.);
            click(&mut rt, "usage-model-0")?;
            assert!(rt.find(&format!("usage-chart-{last}")).is_some());
            let zone = format!("usage-model-chart-{last}");
            assert!(rt.find(&zone).is_some());
            click(&mut rt, "usage-metric-cost")?;
            assert!(rt.find("usage-model-details-1").is_some());
            assert!(rt.find(&zone).is_some());
            click(&mut rt, "usage-model-0")?;
            assert!(rt.find("usage-model-details-0").is_some());
            click(&mut rt, "usage-metric-tokens")?;
            click(&mut rt, &format!("usage-breakdown-{key}"))?;
            assert!(rt.find(&zone).is_none());
            assert!(rt.find(&format!("usage-period-cost-{last}")).is_some());
        }
        Ok(())
    }

    fn press(rt: &mut Runtime<Studio>, key: Key, mods: Mods) {
        rt.update(move |app, tx| {
            assert!(app.key(&KeyEvent { key, mods }, tx));
            tx.settle();
        });
        rt.frame(0.);
    }

    #[test]
    fn usage_keys_keep_the_same_pane_and_restore_only_the_selection() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let mut rt = workspace(&dir, 2)?;
        let pane = rt.state.active.number;
        rt.paste("private draft");
        rt.frame(0.);
        rt.update(|s, tx| s.show(Panel::Settings, tx));
        click(&mut rt, "category-usage")?;
        let shift = Mods {
            shift: true,
            ..Mods::CMD
        };
        press(&mut rt, Key::Command('2'), shift);
        assert_eq!(rt.state.accounts.statistics.range, Range::Month);
        for (key, metric) in [
            ("t", Metric::Tokens),
            ("l", Metric::Limits),
            ("c", Metric::Cost),
        ] {
            press(&mut rt, Key::Text(key.into()), Mods::NONE);
            assert_eq!(rt.state.accounts.statistics.metric, metric);
        }
        for (digit, range) in ['1', '2', '3', '4'].into_iter().zip(Range::ALL) {
            press(&mut rt, Key::Command(digit), shift);
            assert_eq!(rt.state.accounts.statistics.range, range);
            assert_eq!(rt.state.active.number, pane);
        }
        press(&mut rt, Key::Command('@'), shift);
        rt.update(Studio::quit);
        drop(rt);
        let rt = open(&dir, (800., 700.))?;
        let state = &rt.state.accounts.statistics;
        assert_eq!((state.metric, state.range), (Metric::Cost, Range::Week));
        assert!(state.report.is_none() && state.open.is_none());
        assert_eq!(rt.state.active.draft.text, "private draft");
        Ok(())
    }

    #[test]
    fn shortcuts_leave_search_and_confirmation_alone() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let mut rt = workspace(&dir, 1)?;
        rt.update(|s, tx| {
            let key = KeyEvent {
                key: Key::Text("c".into()),
                mods: Mods::NONE,
            };
            assert!(!s.usage_shortcut(&key, tx));
            s.show(Panel::Settings, tx);
            s.set_section(Page::General);
            assert!(!s.usage_shortcut(&key, tx));
            s.set_section(Page::Usage);
            s.settings_filter.focused = true;
            assert!(!s.usage_shortcut(&key, tx));
            s.settings_filter.focused = false;
            s.accounts.limits.sample_review("test");
            assert!(s.usage_shortcut(&key, tx));
            assert!(s.accounts.limits.reviewing());
            assert_eq!(s.accounts.statistics.metric, Metric::Limits);
        });
        Ok(())
    }

    #[test]
    fn figures_read_like_t3() {
        let shown: Vec<String> = [950, 1234, 12_345, 123_456, 999_999, 1_200_000]
            .into_iter()
            .map(tokens)
            .collect();
        assert_eq!(shown, ["950", "1.23K", "12.3K", "123K", "1M", "1.20M"]);
        assert_eq!(usd(1234.5), "$1,234.50");
        assert_eq!(usd(0.004), "$0.00");
        assert_eq!(percent(0.0004), "<0.1%");
        assert_eq!(percent(0.9999), ">99.9%");
        assert_eq!(period_label("2026-12-13"), "Dec 13");
        assert_eq!(period_label("2026-12-13 14:00"), "14:00");
        assert_eq!(period_title("2026-12-13 14:00"), "Dec 13, 14:00");
    }
}
