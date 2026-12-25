//! Render captures of the usage bars and popup, the notifications list and
//! the automatic fallback.
use super::{click, conversation, fixture, sample_models};
use crate::{Panel, Studio};
use anyhow::{Context, Result};
use omarchycode::{
    UsageAccount, UsageWindow,
    fallback::Note,
    notices::{Kind, Notice, Place},
};
use rune::Runtime;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

fn later(minutes: i64) -> Option<String> {
    OffsetDateTime::now_utc()
        .checked_add(time::Duration::minutes(minutes))
        .and_then(|t| t.format(&Rfc3339).ok())
}

fn account(name: &str, (short, weekly): (f64, f64), days: i64, credits: u64) -> UsageAccount {
    UsageAccount {
        name: name.into(),
        command: "codex".into(),
        added: true,
        enabled: true,
        signed_in: true,
        plan: Some("Pro".into()),
        status: "Current".into(),
        windows: vec![
            UsageWindow {
                label: "5h".into(),
                used: short,
                resets_at: later(130),
                minutes: Some(300),
            },
            UsageWindow {
                label: "Weekly".into(),
                used: weekly,
                resets_at: later(days.saturating_mul(1_440).saturating_sub(200)),
                minutes: Some(10_080),
            },
        ],
        credits: Some(credits),
        credit_expires: (credits > 0).then(|| later(7_200)).flatten(),
    }
}

fn more_accounts(s: &mut Studio) {
    let base = s.data.profiles.iter().find(|p| p.name == "Codex").cloned();
    if let Some(base) = base {
        for name in ["Studio", "Travel"] {
            let mut more = base.clone();
            more.name = name.into();
            s.data.profiles.insert(1, more);
            if let Some(p) = s.data.overview.providers.first().cloned() {
                let mut row = p;
                row.name = name.into();
                row.limits.clear();
                row.peak = None;
                s.data.overview.providers.push(row);
            }
        }
    }
}

/// Three `ChatGPT` accounts in different states, next to Claude.
pub(crate) fn sample_usage_state(s: &mut Studio) {
    more_accounts(s);
    s.data.usage = vec![
        account("Codex", (40., 100.), 3, 0),
        account("Studio", (22., 38.), 5, 0),
        account("Travel", (71., 94.), 6, 2),
    ];
    if let Some(claude) = s
        .data
        .overview
        .providers
        .iter_mut()
        .find(|p| p.name == "Claude")
    {
        for limit in &mut claude.limits {
            limit.resets_at = later(5_100);
        }
    }
    sample_models(s);
    s.selector.available.insert(
        "Claude".into(),
        vec![crate::picker::Choice {
            provider: "Claude".into(),
            id: "claude-fable-5-2".into(),
            name: "Claude Fable 5.2".into(),
            levels: vec!["high".into()],
            default: "high".into(),
            ..crate::picker::Choice::default()
        }],
    );
    let models = s
        .selector
        .available
        .get("Codex")
        .cloned()
        .unwrap_or_default();
    for name in ["Studio", "Travel"] {
        s.selector.available.insert(name.into(), models.clone());
        s.selector
            .defaults
            .insert(name.into(), ("gpt-6.3-astra".into(), "high".into()));
    }
    s.accept_scores(crate::models::scores::Update::Board(Ok(
        super::analysis::board(),
    )));
}

/// Codex has nothing left anywhere, and Claude has a reset in the bank.
pub(super) fn sample_spent(s: &mut Studio) {
    let claude = UsageAccount {
        command: "claude".into(),
        ..account("Claude", (88., 100.), 4, 1)
    };
    s.data.usage = vec![account("Codex", (100., 100.), 3, 0)];
    s.data.accounts = vec![claude];
}

type Row = (Kind, &'static str, &'static str, i64, bool);

const NOTICES: [Row; 8] = [
    (
        Kind::Approval,
        "Restore the last workspace needs approval",
        "cargo test --workspace",
        2,
        true,
    ),
    (
        Kind::Switch,
        "Trace a slow first frame",
        "Continued with Studio.",
        9,
        true,
    ),
    (
        Kind::Limit,
        "Codex is out of usage",
        "Back at Dec 28, 3:00 AM.",
        9,
        true,
    ),
    (
        Kind::Reset,
        "Usage reset available on Travel",
        "2 reset credits are ready to use.",
        41,
        false,
    ),
    (
        Kind::Model,
        "GPT-6.3 Astra is available",
        "New top model in Codex.",
        190,
        false,
    ),
    (
        Kind::Finished,
        "Review keyboard shortcuts",
        "Turn finished.",
        260,
        false,
    ),
    (
        Kind::Failed,
        "Audit sync conflicts",
        "The agent stopped before it answered.",
        1_500,
        false,
    ),
    (
        Kind::Update,
        "BooCode 0.9.1 is available",
        "Download it from About in Settings.",
        2_900,
        false,
    ),
];

fn notices(now: i64, thread: i64) -> Vec<Notice> {
    (0_i64..100)
        .rev()
        .zip(NOTICES)
        .map(|(id, (kind, title, body, ago, unread))| Notice {
            id,
            kind,
            title: title.into(),
            body: body.into(),
            target: Place::Thread(thread),
            created: now.saturating_sub(ago.saturating_mul(60)),
            unread,
        })
        .collect()
}

fn dress(s: &mut Studio, thread: i64) {
    sample_usage_state(s);
    s.data.notices = notices(crate::limits::now(), thread);
    if let Some(t) = s.data.overview.threads.iter_mut().find(|t| t.id == thread) {
        t.provider = "Studio".into();
        t.model = Some("gpt-6.3-astra".into());
        t.effort = Some("high".into());
    }
    s.active.provider = "Studio".into();
    if let Some(history) = s.data.histories.get_mut(&thread) {
        history.switches = vec![Note {
            id: 1,
            after: 2,
            body: "Switched to Studio, GPT-6.3 Astra. Codex is out of usage until Dec 28, 3:00 AM. Studio was next: same model, index 62.0, 62% of Weekly left.".into(),
        }];
    }
}

fn rest(rt: &mut Runtime<Studio>) {
    rt.update(|_, tx| tx.settle());
    rt.frame(0.);
    rt.frame(0.05);
}

pub fn usage_samples(
    capture: &mut impl FnMut(&mut Runtime<Studio>, &str, u32, u32) -> Result<()>,
) -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (_store, _ids) = fixture(&dir, "black")?;
    let mut rt = conversation(&dir, (1420., 900.))?;
    let thread = rt.state.active.target.thread.context("Sample thread")?;
    rt.update(move |s, _| dress(s, thread));
    rest(&mut rt);
    capture(&mut rt, "usage-sidebar", 1420, 900)?;
    click(&mut rt, "quota-Codex")?;
    rest(&mut rt);
    capture(&mut rt, "usage-popup", 1420, 900)?;
    click(&mut rt, "usage-5h-Travel")?;
    rest(&mut rt);
    capture(&mut rt, "usage-popup-account", 1420, 900)?;
    click(&mut rt, "usage-5h-Travel")?;
    rt.update(Studio::dismiss);
    rest(&mut rt);
    click(&mut rt, "pane-1/fallback")?;
    rest(&mut rt);
    capture(&mut rt, "fallback-chain", 1420, 900)?;
    rt.update(Studio::dismiss);
    rest(&mut rt);
    click(&mut rt, "inbox")?;
    rest(&mut rt);
    capture(&mut rt, "notifications", 1420, 900)?;
    rt.update(|s, tx| {
        s.close_menus();
        s.open_limits(tx);
    });
    rest(&mut rt);
    rt.update(|_, tx| tx.scroll_to_bottom("settings-Usage"));
    rest(&mut rt);
    capture(&mut rt, "fallback", 1420, 900)?;
    rt.update(|s, _| {
        s.data.fallback.settings = omarchycode::fallback::Settings {
            mode: omarchycode::fallback::Mode::Manual,
            accounts: ["Studio", "Claude", "Codex"].map(String::from).to_vec(),
            ..omarchycode::fallback::Settings::default()
        };
        s.data.colors = crate::theme::Colors::current("light");
        s.data.settings.theme = "light".into();
    });
    rest(&mut rt);
    capture(&mut rt, "fallback-manual-light", 1420, 900)?;
    rt.update(|s, tx| {
        s.show(Panel::Settings, tx);
        s.dismiss(tx);
    });
    rest(&mut rt);
    click(&mut rt, "providers")?;
    rest(&mut rt);
    capture(&mut rt, "usage-popup-light", 1420, 900)
}
