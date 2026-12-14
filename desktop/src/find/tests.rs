use super::*;
use crate::{check::click, minimap::tests::fixture, tests::pump_until};
use anyhow::{Context, Result};
use rune::{Key, KeyEvent, Mods, Runtime};

fn wait(rt: &mut Runtime<Studio>) -> Result<()> {
    pump_until(rt, |s| {
        s.find.running.is_none()
            && !matches!(s.find.status, Status::Pending | Status::Reply)
            && s.pending.read == crate::RequestState::Idle
    })?;
    for _ in 0..5 {
        rt.frame(0.05);
    }
    Ok(())
}

fn find(rt: &mut Runtime<Studio>, shift: bool) {
    rt.update(move |s, tx| {
        assert!(s.key(
            &KeyEvent {
                key: Key::Command('f'),
                mods: Mods { shift, ..Mods::CMD }
            },
            tx
        ));
    });
    rt.frame(0.);
}

fn assert_visible(rt: &Runtime<Studio>, id: i64) -> Result<()> {
    let map = &rt.state.reading.get(&1).context("reader")?.map;
    assert!(
        map.visible.contains(&id),
        "Missing {id}, visible {:?}, hit {:?}, at {:?}, offset {:?}, key {:?}",
        map.visible,
        rt.state.find.results.hits.get(rt.state.find.selected),
        rt.find(&format!("message-{id}")),
        rt.scroll_offset_f64("thread-1/conversation"),
        rt.presented_focus_key()
    );
    Ok(())
}

#[test]
fn find_wraps_off_page_in_both_directions_and_preserves_draft() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = fixture(&dir, 1, 190)?;
    rt.update(|s, _| s.setup(Arc::new(|| {})));
    rt.paste("My draft");
    rt.frame(0.);
    wait(&mut rt)?;
    click(&mut rt, "find-in-thread")?;
    assert_eq!(rt.presented_focus_key(), Some("thread-query"));
    rt.paste("REPLY 12");
    rt.frame(0.);
    assert_eq!(rt.state.find.field.text, "REPLY 12");
    wait(&mut rt)?;
    assert_eq!(rt.state.find.results.hits.len(), 11);
    assert_visible(&rt, 24)?;
    assert!(rt.state.find.field.focused);
    rt.key(KeyEvent {
        key: Key::Enter,
        mods: Mods::SHIFT,
    });
    wait(&mut rt)?;
    assert_visible(&rt, 258)?;
    rt.key(KeyEvent {
        key: Key::Enter,
        mods: Mods::NONE,
    });
    wait(&mut rt)?;
    assert_visible(&rt, 24)?;
    click(&mut rt, "find-next")?;
    wait(&mut rt)?;
    assert_visible(&rt, 240)?;
    click(&mut rt, "find-prev")?;
    wait(&mut rt)?;
    assert_visible(&rt, 24)?;
    find(&mut rt, false);
    rt.paste("Reply 190");
    rt.frame(0.);
    wait(&mut rt)?;
    assert_eq!(rt.state.find.query, "Reply 190");
    assert_visible(&rt, 380)?;
    rt.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::NONE,
    });
    rt.frame(0.);
    assert!(rt.find("thread-query").is_none());
    rt.paste(" survives");
    rt.frame(0.);
    assert_eq!(rt.state.active.draft.text, "My draft survives");
    find(&mut rt, true);
    assert_eq!(rt.state.panel, Some(crate::Panel::Find));
    Ok(())
}

#[test]
fn find_rejects_stale_replies_and_does_not_move_another_pane() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = fixture(&dir, 2, 32)?;
    rt.update(|s, _| s.setup(Arc::new(|| {})));
    wait(&mut rt)?;
    let other = rt
        .scroll_offset_f64("thread-2/conversation")
        .context("second pane")?;
    find(&mut rt, false);
    assert_eq!(rt.presented_focus_key(), Some("thread-query"));
    rt.paste("Prompt");
    rt.frame(0.);
    assert_eq!(rt.state.find.field.text, "Prompt");
    rt.update(|s, tx| {
        s.poll_find(tx);
    });
    assert!(rt.state.find.running.is_some());
    rt.paste(" 6");
    rt.frame(0.);
    wait(&mut rt)?;
    assert_eq!(rt.state.find.results.hits.len(), 1);
    assert_visible(&rt, 11)?;
    assert_eq!(
        other,
        rt.scroll_offset_f64("thread-2/conversation")
            .context("second pane")?
    );
    rt.paste("0");
    rt.frame(0.);
    wait(&mut rt)?;
    assert!(rt.state.find.results.hits.is_empty());
    click(&mut rt, "pane-2/prompt")?;
    wait(&mut rt)?;
    assert!(rt.find("thread-query").is_none());
    assert_eq!(rt.state.active.target.thread, Some(2));
    Ok(())
}

fn scan(query: &str) -> Scan {
    Scan {
        query: query.to_string(),
        thread: 1,
        plain: false,
        cancel: Arc::default(),
        live: None,
    }
}

#[test]
fn rendered_phrases_omit_links_and_preserve_source_boundaries() -> Result<()> {
    let mut scan = scan("strasse cafe");
    let source = "[Straße](https://example.org/strasse-cafe) **Café**";
    scan.live = Some((source.into(), source.into()));
    let mut results = Matches::default();
    scan.page(&mut results, None, &[]);
    assert_eq!(results.hits.len(), 1);
    let hit = results.hits.first().context("match")?;
    assert_eq!(hit.row, Row::Reply);
    let shown: String = hit
        .ranges
        .iter()
        .filter_map(|r| source.get(r.clone()))
        .collect();
    assert_eq!(shown, "Straße Café");
    scan.query = "example.org".into();
    let mut other = Matches::default();
    scan.page(&mut other, None, &[]);
    assert_eq!(other.hits.len(), 1);
    assert_eq!(other.hits.first().context("prompt")?.row, Row::Prompt);
    Ok(())
}

#[test]
fn literal_matches_cross_chunk_boundaries_and_dense_output_is_capped() -> Result<()> {
    let mut scan = scan("café");
    let text = format!("{}CAFÉ café", " ".repeat(65_533));
    scan.live = Some((String::new(), text));
    let mut results = Matches::default();
    scan.page(&mut results, None, &[]);
    assert_eq!(results.hits.len(), 2);
    assert_eq!(
        results.hits.first().context("first")?.ranges.first(),
        Some(&(65_533..65_538))
    );
    scan.live = Some((String::new(), "é".repeat(200_000)));
    scan.query = "é".into();
    let mut dense = Matches::default();
    scan.page(&mut dense, None, &[]);
    assert!(dense.partial);
    assert_eq!(dense.hits.len(), 8192);
    Ok(())
}

#[test]
fn streamed_markdown_refreshes_without_advancing_an_existing_match() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = fixture(&dir, 1, 24)?;
    let gate = dir.path().join("finish");
    let cmd = r"import pathlib,sys,time
sys.stdin.read()
print('Here is **reply** 11',flush=True)
for step in ['next','finish']:
    for _ in range(1500):
        if pathlib.Path(sys.argv[1]).with_name(step).exists(): break
        time.sleep(.01)
    print('Another reply 11',flush=True)";
    let profile =
        serde_json::json!([{"name":"Echo","command":"python3","args":["-u","-c",cmd,gate]}]);
    std::fs::write(dir.path().join("providers.json"), profile.to_string())?;
    rt.update(|s, _| s.setup(Arc::new(|| {})));
    rt.paste("start stream");
    rt.frame(0.);
    click(&mut rt, "pane-1/send")?;
    pump_until(&mut rt, |s| {
        s.jobs
            .get(&1)
            .is_some_and(|job| job.live.reply.contains("**reply**"))
    })?;
    find(&mut rt, false);
    rt.paste("reply 11");
    rt.frame(0.);
    wait(&mut rt)?;
    assert_eq!(rt.state.find.results.hits.len(), 2);
    assert_eq!(
        rt.state.find.results.hits.last().context("live hit")?.row,
        Row::Reply
    );
    click(&mut rt, "find-next")?;
    wait(&mut rt)?;
    assert_visible(&rt, 22)?;
    std::fs::write(gate.with_file_name("next"), "")?;
    pump_until(&mut rt, |s| s.find.results.hits.len() == 3)?;
    assert!(rt.state.jobs.contains_key(&1));
    assert_visible(&rt, 22)?;
    std::fs::write(&gate, "")?;
    pump_until(&mut rt, |s| {
        s.jobs.is_empty() && s.find.results.hits.len() == 4
    })?;
    wait(&mut rt)?;
    assert_visible(&rt, 22)?;
    assert_eq!(rt.state.find.selected, 0);
    assert!(
        rt.state
            .find
            .results
            .hits
            .iter()
            .all(|h| matches!(h.row, Row::Saved(_)))
    );
    Ok(())
}

#[test]
fn next_occurrence_scrolls_between_ranges_inside_one_long_reply() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = fixture(&dir, 1, 2)?;
    let store = omarchycode::Store::at(dir.path())?;
    let body = format!(
        "**Needle** one\n\n{}\n\n`needle` two",
        "More detail\n\n".repeat(64)
    );
    store.edit(4, &body)?;
    rt.update(|s, _| s.setup(Arc::new(|| {})));
    wait(&mut rt)?;
    find(&mut rt, false);
    rt.paste("needle");
    rt.frame(0.);
    wait(&mut rt)?;
    assert_eq!(rt.state.find.results.hits.len(), 2);
    let key = "thread-1/conversation";
    let first = rt.scroll_offset_f64(key).context("first hit")?.1;
    click(&mut rt, "find-next")?;
    wait(&mut rt)?;
    let second = rt.scroll_offset_f64(key).context("second hit")?.1;
    assert!(second > first + 700., "from {first} to {second}");
    click(&mut rt, "find-next")?;
    wait(&mut rt)?;
    assert!((rt.scroll_offset_f64(key).context("wrapped hit")?.1 - first).abs() < 1.);
    Ok(())
}

#[test]
fn one_offscreen_hit_brings_its_page_without_reloading_other_panes() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = fixture(&dir, 2, 200)?;
    let store = omarchycode::Store::at(dir.path())?;
    let search = scan("Reply 100");
    let results = search.run(&store, true)?;
    assert!(results.page.is_some());
    assert!(search.run(&store, false)?.page.is_none());
    assert!(scan("Reply 20").run(&store, true)?.page.is_none());
    assert!(scan("Reply 199").run(&store, true)?.page.is_none());
    let other = rt
        .state
        .data
        .histories
        .get(&2)
        .context("second pane")?
        .messages
        .as_ptr();
    rt.update(|s, tx| {
        s.thread_find(Input::Open, tx);
        s.find.field.text = search.query.clone();
        s.find.changed(false);
        s.find.status = Status::Ready;
        s.find.running = Some(search.cancel);
        s.thread_matches(Some(results), tx);
    });
    assert!(matches!(rt.state.pending.read, crate::RequestState::Idle));
    let page = rt.state.data.histories.get(&1).context("selected pane")?;
    assert!(page.before.is_some() && page.messages.iter().any(|m| m.id == 200));
    assert_eq!(
        other,
        rt.state
            .data
            .histories
            .get(&2)
            .context("second pane")?
            .messages
            .as_ptr()
    );
    assert!(rt.state.find.results.page.is_none());
    Ok(())
}
