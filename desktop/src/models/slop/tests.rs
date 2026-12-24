use super::{
    Chart, State,
    palette::{Group, level, lines},
};
use crate::{
    check::{click, open},
    models::scores::Update,
    samples::analysis::board,
};
use anyhow::{Context, Result};
use omarchycode::ModelSource;

#[test]
fn the_sites_own_models_come_first_with_their_efforts_in_order() -> Result<()> {
    let list = board();
    let all = lines(&list);
    let state = State::default();
    let on: Vec<&str> = all
        .iter()
        .filter(|l| state.on(l))
        .map(|l| l.name.as_str())
        .collect();
    assert_eq!(
        on,
        [
            "GPT-6.3 Astra",
            "GPT-6.2 Sol",
            "GPT-6 Luna",
            "Sonnet 5.6",
            "Opus 5.6",
            "Fable 5.2",
            "Gemini Helium",
            "Gemini 4 Neon"
        ]
    );
    let astra = all.first().context("Astra")?;
    let levels: Vec<&str> = astra.efforts.iter().map(|v| level(v)).collect();
    assert_eq!(levels, ["low", "medium", "high", "xhigh", "max"]);
    let haiku = all
        .iter()
        .find(|l| l.name == "Haiku 5.5")
        .context("Haiku")?;
    assert_eq!(haiku.group, Group::Frontier);
    Ok(())
}

#[test]
fn a_newer_release_takes_the_place_and_color_of_its_line() -> Result<()> {
    let mut list = board();
    let mut next = list
        .variants
        .iter()
        .find(|v| v.id == "claude-opus-5-6")
        .context("Opus")?
        .clone();
    next.id = "claude-opus-5-8".into();
    next.name = "Claude Opus 5.8 (max)".into();
    list.variants.push(next);
    let all = lines(&list);
    let find = |name: &str| all.iter().find(|l| l.name == name).context("line");
    assert!(find("Opus 5.8")?.first);
    assert!(!find("Opus 5.6")?.first);
    assert_eq!(find("Opus 5.8")?.group, Group::Frontier);
    Ok(())
}

#[test]
fn values_read_as_on_the_site() {
    assert_eq!(Chart::Cost.say(3.481), "$3.48");
    assert_eq!(Chart::Cost.say(0.0049), "$0.005");
    assert_eq!(Chart::CostTotal.say(967.1), "$967");
    assert_eq!(Chart::Time.say(42.), "42s");
    assert_eq!(Chart::Time.say(90.), "1.5m");
    assert_eq!(Chart::Tokens.say(85_663.), "85.7k");
    assert_eq!(Chart::TokensTotal.say(50_037_412.), "50M");
}

#[test]
fn the_popup_switches_sites_charts_and_models() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = open(&dir, (1420., 900.))?;
    click(&mut rt, "pane-1/model")?;
    rt.update(|s, tx| {
        s.accept_scores(Update::Board(Ok(board())));
        tx.settle();
    });
    rt.frame(0.);
    click(&mut rt, "popup-Slopalytics")?;
    assert_eq!(rt.state.selector.sources.current, ModelSource::Slopalytics);
    assert!(rt.find("slop-claude-opus-5-6").is_some());
    click(&mut rt, "slop-models")?;
    click(&mut rt, "slop-line-claude-opus-5-6")?;
    assert!(rt.find("slop-claude-opus-5-6").is_none());
    click(&mut rt, "slop-level-max")?;
    assert!(rt.find("slop-gpt-6-3-astra").is_none());
    click(&mut rt, "slop-reset")?;
    assert!(rt.find("slop-claude-opus-5-6").is_some());
    rt.update(|s, tx| {
        s.selector.slop.menu = false;
        tx.settle();
    });
    rt.frame(0.);
    click(&mut rt, "slop-chart-CostTask")?;
    assert!(rt.find("slop-row-claude-opus-5-6").is_some());
    click(&mut rt, "slop-code")?;
    assert!(rt.state.selector.slop.code);
    Ok(())
}
