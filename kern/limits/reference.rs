// Compiled only into a disposable test binary with the Rust desktop sources.
use crate::{Panel, Studio, check::click, limits, settings};
use anyhow::{Context, Result};
use omarchycode::UsageAccount;
use rune::Runtime;
use std::fmt::Write;

const NOW: i64 = 1_893_456_000;

fn accounts() -> Result<Vec<UsageAccount>> {
    let mut accounts = limits::sample_accounts();
    for (index, a) in accounts.iter_mut().enumerate().take(3) {
        a.enabled = index != 1;
        if !a.signed_in {
            a.credits = None;
            continue;
        }
        let weekly = if index == 0 {
            "2030-01-06T00:00:00Z"
        } else {
            "2030-01-07T00:00:00Z"
        };
        a.windows.first_mut().context("short window")?.resets_at =
            Some("2030-01-01T02:10:00Z".into());
        a.windows.get_mut(1).context("long window")?.resets_at = Some(weekly.into());
        if a.credit_expires.is_some() {
            a.credit_expires = Some("2030-01-06T00:00:00Z".into());
        }
    }
    Ok(accounts)
}

fn pace(p: Option<limits::Pace>) -> &'static str {
    match p {
        Some(limits::Pace::Ahead) => "Ahead of pace",
        Some(limits::Pace::On) => "On pace",
        Some(limits::Pace::Under) => "Under pace",
        None => "Unknown",
    }
}

fn report(accounts: &[UsageAccount]) -> Result<String> {
    let mut text = String::new();
    for p in limits::pools(accounts).iter().take(8) {
        let best = p.best_restore().context("best credit")?;
        writeln!(
            text,
            "{}|{}% left|{}|+{best}%",
            p.label,
            p.remaining(),
            pace(p.pace(NOW))
        )?;
        for m in p.members.iter().take(32) {
            let w = m.window;
            let even = limits::even_left(w, NOW).context("even")?;
            let reset = limits::resets_in(w, NOW).context("reset")?;
            let credit = p
                .restores(m)
                .map_or_else(String::new, |v| format!("+{v}% of pool"));
            writeln!(
                text,
                "{}|{}%|{even}% left by now|{}|{reset}|{credit}|{}",
                m.account.name,
                limits::left(w),
                pace(limits::pace(w, NOW)),
                limits::credits_line(m.account, NOW)
            )?;
        }
    }
    Ok(text)
}

fn view(state: &Studio, cx: &mut rune::Cx<Studio>) -> rune::El {
    let (w, h) = cx.window_size();
    state
        .limits_page(rune::col().w_full().h_full())
        .children(state.reset_scrim(w, h))
        .children(state.reset_dialog(w, h))
}

fn navigate(accounts: Vec<UsageAccount>, width: f32) -> Result<()> {
    // No store or worker. Exercise the original Rune tree without a shell.
    let mut state = Studio::new_workspace(None, Studio::fallback(), None);
    state.data.usage = accounts;
    state.panel = Some(Panel::Settings);
    state.section = settings::Page::Usage;
    let fonts = rune::text::with_fonts(crate::typography::FONTS, crate::typography::FAMILIES);
    let mut rt = Runtime::new(state, view, (width, 900.), rune::Env::new(true, 1.));
    crate::typography::configure(&mut rt);
    rt.frame(0.);
    assert!(rt.find("limits-sign-in-Third").is_some());
    click(&mut rt, "limit-Weekly-Hydronautica")?;
    assert!(rt.find("limits-account").is_some());
    click(&mut rt, "limits-use-reset")?;
    assert!(rt.find("limits-dialog").is_none());
    rt.update(|s, tx| {
        s.accounts.limits.sample_review("Hydronautica");
        tx.settle();
    });
    rt.frame(0.);
    assert!(rt.find("limits-use-credit").is_some());
    click(&mut rt, "limits-cancel")?;
    assert!(rt.find("limits-dialog").is_none());
    drop(fonts);
    Ok(())
}

#[test]
fn synthetic_limits() -> Result<()> {
    let data = accounts()?;
    std::fs::write(
        std::env::var_os("LIMIT_REPORT").context("output")?,
        report(&data)?,
    )?;
    for width in [480., 1420.] {
        navigate(data.clone(), width)?;
    }
    Ok(())
}
