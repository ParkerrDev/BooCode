use super::*;
use crate::Task;

fn row(name: &str, index: Option<f64>, cost: Option<f64>) -> Variant {
    Variant {
        id: name.to_lowercase().replace([' ', '(', ')', '.'], "-"),
        name: name.into(),
        all: Task {
            intelligence: index,
            cost,
            time: index.map(|n| n * 10.),
            ..Task::default()
        },
        ..Variant::default()
    }
}

fn board(retrieved: &str) -> Comparison {
    Comparison {
        source: "https://example.invalid".into(),
        retrieved: retrieved.into(),
        published: "2026-12-12T08:00:00Z".into(),
        variants: vec![
            row("Claude Test 5.2 (low)", Some(40.), Some(20.)),
            row("Claude Test 5.2 (high)", Some(51.5), Some(25.)),
            row("GPT-9.1 Test (high)", None, Some(3.)),
            row("Open Test", Some(12.), None),
            row("Claude Test 4.8 (high)", Some(30.), Some(9.)),
        ],
        warning: None,
    }
}

fn now() -> String {
    super::super::sources::now()
}

#[test]
fn a_model_is_found_by_id_or_name_and_never_guessed() {
    let list = board("2026-12-13T21:48:36Z");
    for id in [
        "claude-test-5-2",
        "anthropic/claude-test-5.2",
        "Claude Test 5.2",
        "claude-test-5-2-20261101",
        "claude-test-5-2[1m]",
        "zen/claude-test-5.2-free",
    ] {
        assert_eq!(list.intelligence(id, None), Some(51.5), "{id}");
    }
    assert_eq!(list.intelligence("claude-test-5-2", Some("Low")), Some(40.));
    assert_eq!(list.intelligence("claude-test-5-2", Some("max")), None);
    assert_eq!(list.intelligence("gpt-9.1-test", None), None);
    assert_eq!(list.intelligence("claude-test-5", None), None);
}

#[test]
fn a_new_release_stands_where_the_last_one_of_its_line_did() -> anyhow::Result<()> {
    use anyhow::Context;
    let list = Board::new(board("x"));
    let exact = list
        .standing("claude-test-5-2", Some("high"))
        .context("exact")?;
    assert_eq!((exact.intelligence, exact.from), (51.5, None));
    let effort = list
        .standing("claude-test-5-2", Some("max"))
        .context("effort")?;
    assert_eq!(effort.from.as_deref(), Some("Claude Test 5.2 (high)"));
    let newer = list
        .standing("claude-test-5.3", Some("low"))
        .context("newer")?;
    assert_eq!(newer.intelligence.to_bits(), 40_f64.to_bits());
    assert_eq!(newer.from.as_deref(), Some("Claude Test 5.2 (low)"));
    // An older release never borrows from a newer one, nor one line from another.
    assert_eq!(list.standing("claude-test-4-6", None), None);
    assert_eq!(list.standing("claude-other-6", None), None);
    assert_eq!(list.standing("gpt-9.1-test", Some("high")), None);
    assert_eq!(line("gpt-6-3-astra"), ("gpt-astra".into(), vec![6, 3]));
    assert_eq!(
        line("deepseek-v4-1-flash"),
        ("deepseek-flash".into(), vec![4, 1])
    );
    Ok(())
}

#[test]
fn ranking_keeps_unmeasured_rows_last_in_both_directions() {
    let names = |rank| {
        let rows = board("x").ranked("", rank).variants;
        rows.into_iter().map(|v| v.name).collect::<Vec<_>>()
    };
    let best = names(Ranking::Intelligence);
    assert!(best.first().is_some_and(|n| n.contains("5.2 (high)")));
    assert!(best.last().is_some_and(|n| n.starts_with("GPT")));
    let cheap = names(Ranking::Cost);
    assert!(cheap.first().is_some_and(|n| n.starts_with("GPT")));
    assert_eq!(cheap.last().map(String::as_str), Some("Open Test"));
    let found = board("x").ranked("test claude", Ranking::Intelligence);
    assert_eq!(found.variants.len(), 3);
}

#[test]
fn an_old_copy_says_its_date_and_age_and_a_new_one_says_nothing() -> anyhow::Result<()> {
    let read = "2026-12-13T21:48:36.368647+00:00";
    let at = OffsetDateTime::parse(read, &Rfc3339)?.unix_timestamp();
    assert_eq!(age_at(read, at.saturating_add(60)), None);
    for (days, words) in [(1, "1 day old"), (10, "10 days old")] {
        let later = at.saturating_add(DAY.saturating_mul(days));
        let want = format!("Saved copy from 2026-12-13, {words}");
        assert_eq!(age_at(read, later), Some(want));
    }
    assert_eq!(age_at("some time ago", at), None);
    Ok(())
}

#[test]
fn an_old_copy_is_read_again_and_stays_when_that_fails() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    let offline = || Err(Error::Invalid("Offline".into()));
    assert!(store.saved_scores()?.is_none());
    assert!(store.scores_with(false, offline).is_err());
    store.scores_with(false, || Ok(board("2020-01-02T00:00:00Z")))?;
    // A copy this old is never served without trying for a new one.
    let old = store.scores_with(false, offline)?;
    let note = old.warning.unwrap_or_default();
    assert!(note.starts_with("Saved copy from 2020-01-02, "), "{note}");
    assert!(note.ends_with("Offline"), "{note}");
    let fresh = store.scores_with(false, || Ok(board(&now())))?;
    assert_eq!(fresh.warning, None);
    let kept = store.scores_with(false, offline)?;
    assert_eq!((kept.variants.len(), kept.warning), (5, None));
    let asked = store.scores_with(true, offline)?;
    assert_eq!(asked.warning.as_deref(), Some("Saved copy · Offline"));
    assert_eq!(
        store.model_intelligence("Claude Test 5.2", None)?,
        Some(51.5)
    );
    let found = store.compare_models("open")?;
    assert_eq!(found.variants.len(), 1);
    assert!(found.report().contains("Intelligence 12 points"));
    Ok(())
}
