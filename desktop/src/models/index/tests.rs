use super::{State, View, Weights, bars::lines};
use crate::{
    check::{click, open},
    models::scores::Update,
    samples::analysis::board,
};
use anyhow::{Context, Result};
use rune::Runtime;

fn popup() -> Result<(tempfile::TempDir, Runtime<crate::Studio>)> {
    let dir = tempfile::tempdir()?;
    let mut rt = open(&dir, (1420., 900.))?;
    click(&mut rt, "pane-1/prompt")?;
    rt.paste("Keep this draft");
    click(&mut rt, "pane-1/model")?;
    rt.update(|s, tx| {
        s.accept_scores(Update::Board(Ok(board())));
        tx.settle();
    });
    rt.frame(0.);
    Ok((dir, rt))
}

#[test]
fn names_break_between_words_into_at_most_three_lines() {
    assert_eq!(lines("Claude Opus 5.6 (max)"), ["Claude Opus", "5.6 (max)"]);
    assert_eq!(lines("MiniMax-M4 (max)"), ["MiniMax-M4", "(max)"]);
    assert_eq!(lines("Amazon Ergo"), ["Amazon Ergo"]);
    let long = lines("DeepSeek V4.1 Flash 1214 (max)");
    assert_eq!(long, ["DeepSeek V4.1", "Flash 1214", "(max)"]);
}

#[test]
fn the_chart_shows_one_bar_per_model_smartest_first() {
    let list = board();
    let state = State::default();
    let rows = state.shown(&list);
    let names: Vec<&str> = rows.iter().take(3).map(|v| v.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "Claude Opus 5.6 (max)",
            "Claude Fable 5.2 (max)",
            "GPT-6.3 Astra (max)"
        ]
    );
    let scores: Vec<f64> = rows.iter().filter_map(|v| v.all.intelligence).collect();
    assert!(scores.is_sorted_by(|a, b| a >= b));
    assert!(
        rows.iter()
            .all(|v| v.id != "claude-opus-5-6-medium" && v.id != "gpt-6-luna-low"),
        "one bar per model"
    );
}

#[test]
fn every_view_paints_the_same_bars_by_what_it_names() -> Result<()> {
    let list = board();
    let find = |id: &str| list.variants.iter().find(|v| v.id == id).context("row");
    let kimi = find("kimi-k3-1-pro")?;
    let opus = find("claude-opus-5-6")?;
    assert_eq!(View::Creator.paint(opus, false).0, "Anthropic");
    assert_eq!(View::Weights.paint(kimi, false).0, "Open Weights");
    assert_eq!(View::Weights.paint(opus, false).0, "Proprietary");
    assert_eq!(View::Country.paint(kimi, false).0, "China");
    assert_eq!(View::Country.paint(opus, false).0, "United States");
    assert!(find("muse-wonder-full")?.closed() && !opus.closed());
    Ok(())
}

#[test]
fn the_picker_finds_toggles_clears_and_goes_back_to_the_default() -> Result<()> {
    let (_dir, mut rt) = popup()?;
    assert!(rt.find("bar-claude-opus-5-6").is_some());
    assert!(rt.find("bar-claude-opus-5-6-medium").is_none());
    click(&mut rt, "index-models")?;
    rt.paste("opus medium");
    rt.frame(0.);
    assert!(rt.find("index-pick-claude-opus-5-6").is_none());
    click(&mut rt, "index-pick-claude-opus-5-6-medium")?;
    assert!(rt.find("bar-claude-opus-5-6-medium").is_some());
    click(&mut rt, "index-clear")?;
    assert!(rt.find("bar-claude-opus-5-6").is_none());
    click(&mut rt, "index-reset")?;
    assert!(rt.find("bar-claude-opus-5-6").is_some());
    assert!(rt.find("bar-claude-opus-5-6-medium").is_none());
    click(&mut rt, "index-filter")?;
    rt.update(|s, _| s.selector.index.find.clear());
    click(&mut rt, "index-weights-Open")?;
    assert_eq!(rt.state.selector.index.weights, Weights::Open);
    assert!(rt.find("index-pick-kimi-k3-1-pro").is_some());
    assert!(rt.find("index-pick-claude-opus-5-6").is_none());
    assert_eq!(rt.state.active.draft.text, "Keep this draft");
    Ok(())
}

#[test]
fn the_popup_scrolls_sideways_and_stays_small() -> Result<()> {
    let (_dir, mut rt) = popup()?;
    let panel = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("quick-panel"))
        .context("popup")?;
    let [_, _, w, h] = panel.rect;
    assert!(w <= 730. && h <= 370., "{w} by {h}");
    let before = rt.find("bar-claude-opus-5-6").context("bar")?.0;
    rt.update(|_, tx| tx.scroll_to_instant("index-bars", 60., 0.));
    rt.frame(0.);
    let after = rt.find("bar-claude-opus-5-6").map(|p| p.0);
    assert!(after.is_none_or(|x| (before - x - 60.).abs() < 1.));
    Ok(())
}
