use super::ranked;
use crate::{
    check::{click, open},
    models::{browse::winner, fixture::listing},
};
use anyhow::{Context, Result};
use omarchycode::{ModelSource, SourceMetric};
use rune::Runtime;

fn page(source: ModelSource) -> Result<(tempfile::TempDir, Runtime<crate::Studio>)> {
    let dir = tempfile::tempdir()?;
    let mut rt = open(&dir, (1220., 820.))?;
    click(&mut rt, "pane-1/prompt")?;
    rt.paste("Keep this draft");
    click(&mut rt, "models")?;
    click(&mut rt, &format!("source-{source:?}"))?;
    rt.update(|s, tx| {
        s.accept_listing(source, Ok(listing(source)));
        tx.settle();
    });
    rt.frame(0.);
    Ok((dir, rt))
}

fn first(rt: &Runtime<crate::Studio>) -> Option<String> {
    let s = &rt.state;
    let shown = s.selector.sources.listing()?;
    let rows = ranked(shown, s.selector.sources.metric, &s.field.text);
    Some(rows.first()?.name.clone())
}

#[test]
fn each_source_ranks_by_its_own_columns_and_leaves_unreported_rows_unranked() -> Result<()> {
    let (_dir, mut rt) = page(ModelSource::Slopalytics)?;
    assert!(rt.find("source-row-0").is_some());
    assert_eq!(first(&rt).as_deref(), Some("Claude Opus 5.5 (max)"));
    click(&mut rt, "column-2")?;
    assert_eq!(
        first(&rt).as_deref(),
        Some("Claude Opus 5.5 (low)"),
        "fewest tokens first"
    );
    click(&mut rt, "column-3")?;
    let shown = rt.state.selector.sources.listing().context("listing")?;
    let rows = ranked(shown, 3, "");
    assert_eq!(rows.last().map(|e| e.name.as_str()), Some("A.X-K2"));
    assert!(rows.last().and_then(|e| e.reading(3)).is_none());
    click(&mut rt, "source-HuggingFace")?;
    assert_eq!(
        rt.state.selector.sources.metric, 0,
        "a new source starts at its first column"
    );
    assert!(
        rt.find("source-row-0").is_none(),
        "Hugging Face is not read yet"
    );
    rt.update(|s, tx| {
        s.accept_listing(
            ModelSource::HuggingFace,
            Ok(listing(ModelSource::HuggingFace)),
        );
        tx.settle();
    });
    rt.frame(0.);
    click(&mut rt, "column-8")?;
    assert_eq!(first(&rt).as_deref(), Some("moonshotai/Kimi-K3.1-Pro"));
    click(&mut rt, "source-Analysis")?;
    assert!(
        rt.find("set-model").is_some(),
        "Artificial Analysis keeps its own board"
    );
    assert_eq!(rt.state.active.draft.text, "Keep this draft");
    Ok(())
}

#[test]
fn filtering_is_local_and_never_starts_an_analysis_search() -> Result<()> {
    let (_dir, mut rt) = page(ModelSource::HuggingFace)?;
    click(&mut rt, "field")?;
    rt.paste("kimi");
    rt.frame(0.);
    rt.update(|s, _| s.submit());
    assert!(rt.state.pending.benchmark.is_none());
    assert_eq!(first(&rt).as_deref(), Some("moonshotai/Kimi-K3.1-Pro"));
    assert!(rt.find("source-row-1").is_none());
    assert_eq!(rt.state.active.draft.text, "Keep this draft");
    Ok(())
}

#[test]
fn details_open_in_a_popup_and_a_comparison_marks_only_wins() -> Result<()> {
    let (_dir, mut rt) = page(ModelSource::HuggingFace)?;
    click(&mut rt, "column-6")?;
    click(&mut rt, "source-row-1")?;
    assert!(rt.find("source-popup").is_some());
    assert!(rt.find("source-cell-9").is_some());
    click(&mut rt, "source-compare")?;
    assert!(
        rt.find("source-popup").is_none(),
        "pinning closes the popup"
    );
    assert!(rt.find("source-clear").is_some());
    click(&mut rt, "source-row-0")?;
    let sources = &rt.state.selector.sources;
    assert_eq!(sources.pin.as_deref(), Some("Qwen/Qwen4-35B-A3B"));
    assert_eq!(sources.open.as_deref(), Some("moonshotai/Kimi-K3.1-Pro"));
    assert!(rt.find("source-popup").is_some());
    click(&mut rt, "source-compare")?;
    assert!(rt.state.selector.sources.pin.is_none());
    click(&mut rt, "close-panel")?;
    click(&mut rt, "models")?;
    assert!(
        rt.state.selector.sources.open.is_none(),
        "a new visit closes old details"
    );
    assert_eq!(rt.state.selector.sources.current, ModelSource::HuggingFace);
    Ok(())
}

#[test]
fn failures_say_so_and_saved_copies_keep_their_warning() -> Result<()> {
    let (_dir, mut rt) = page(ModelSource::Slopalytics)?;
    click(&mut rt, "source-HuggingFace")?;
    rt.update(|s, tx| {
        s.accept_listing(
            ModelSource::HuggingFace,
            Err("Could not read the router".into()),
        );
        tx.settle();
    });
    rt.frame(0.);
    assert!(rt.find("source-retry").is_some());
    let mut saved = listing(ModelSource::HuggingFace);
    saved.warning = Some("Saved results from 2026-12-14 · Offline".into());
    rt.update(move |s, tx| {
        s.accept_listing(ModelSource::HuggingFace, Ok(saved));
        tx.settle();
    });
    rt.frame(0.);
    assert!(rt.find("source-retry").is_none());
    assert!(rt.find("source-row-0").is_some());
    let shelf = rt
        .state
        .selector
        .sources
        .shelf(ModelSource::HuggingFace)
        .context("shelf")?;
    assert_eq!(
        shelf.error.as_deref(),
        Some("Saved results from 2026-12-14 · Offline")
    );
    Ok(())
}

#[test]
fn a_win_needs_two_different_reported_numbers() {
    let metric = |higher| SourceMetric {
        label: "Price".into(),
        unit: "USD".into(),
        higher,
        origin: "Test".into(),
    };
    assert_eq!(winner(&metric(false), Some(1.), Some(2.)), Some(true));
    assert_eq!(winner(&metric(true), Some(1.), Some(2.)), Some(false));
    assert_eq!(winner(&metric(true), Some(2.), Some(2.)), None);
    assert_eq!(winner(&metric(true), Some(2.), None), None);
}
