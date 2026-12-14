use super::*;
use crate::{
    check::{click, open},
    minimap::tests::fixture,
    tests::pump_until,
};
use anyhow::{Context, Result};
use rune::{Mods, Runtime};
use std::sync::Arc;

fn frames(rt: &mut Runtime<Studio>) {
    for _ in 0..6 {
        rt.frame(0.04);
    }
}

fn select(rt: &mut Runtime<Studio>, id: i64, x0: f32, x1: f32) -> Result<String> {
    drag(rt, &format!("response-{id}"), x0, x1)
}

fn drag(rt: &mut Runtime<Studio>, key: &str, x0: f32, x1: f32) -> Result<String> {
    let [x, y, _, _] = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key))
        .context("response body")?
        .rect;
    rt.pointer_down(x + x0, y + 10.);
    rt.pointer_move(x + x1, y + 10.);
    frames(rt);
    assert!(rt.find("selection-actions").is_none());
    rt.pointer_up(x + x1, y + 10.);
    frames(rt);
    let text = rt.selected_text().context("No selected text")?;
    assert!(
        rt.find("cite-selection").is_some(),
        "Selected {text:?}, state {:?}, bar {:?}, metadata {:?}",
        rt.state.citing.selected.as_ref().map(|s| &s.quote),
        rt.find("selection-actions"),
        rt.selection()
    );
    Ok(text)
}

#[test]
fn quote_restart_comment_send_and_jump() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = fixture(&dir, 1, 5)?;
    rt.paste("Explain.");
    rt.frame(0.);
    let selected = select(&mut rt, 10, 2., 32.)?;
    click(&mut rt, "cite-selection")?;
    assert_eq!(rt.state.active.draft.text, "Explain.");
    assert_eq!(rt.state.active.quotes.len(), 1);
    click(&mut rt, "quote-1-0-edit")?;
    rt.paste("Especially this.");
    frames(&mut rt);
    rt.key(KeyEvent {
        key: Key::Enter,
        mods: Mods::NONE,
    });
    frames(&mut rt);
    assert_eq!(rt.presented_focus_key(), Some("pane-1/prompt"));
    let expected = format!("> {selected}\nEspecially this.\n\nExplain.");
    assert_eq!(rt.state.active.composed()?, expected);
    rt.state.save_workspace()?;
    drop(rt);
    let mut rt = open(&dir, (1420., 900.))?;
    assert_eq!(rt.state.active.composed()?, expected);
    rt.update(|s, _| s.setup(Arc::new(|| {})));
    rt.update(|s, _| s.submit());
    pump_until(&mut rt, |s| {
        !s.pending.write
            && s.jobs.is_empty()
            && s.data
                .histories
                .get(&1)
                .is_some_and(|h| h.messages.len() == 12)
    })?;
    frames(&mut rt);
    assert!(!rt.state.active.has_draft());
    let store = omarchycode::Store::at(dir.path())?;
    let (history, _) = store.desktop_page(1, None)?;
    let prompt = history.get(10).context("missing prompt")?;
    assert_eq!(prompt.body, expected);
    assert_eq!(prompt.citations.first().context("citation")?.text, selected);
    assert!(
        history
            .last()
            .context("response")?
            .body
            .ends_with(&expected)
    );
    assert!(store.prompts("Especially this.")?.contains(&expected));
    click(&mut rt, "sent-quote-11-0-source")?;
    frames(&mut rt);
    assert_eq!(
        rt.state.citing.mark.as_ref().context("highlight")?.row,
        Row::Saved(10)
    );
    Ok(())
}

#[test]
fn side_chat_only_inherits_selected_text() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = fixture(&dir, 1, 5)?;
    let mut parked = Pane::new(2, Target::blank(1), "Codex".into());
    parked.draft = TextEdit::new("Different conversation");
    rt.state.drafts.push(parked);
    rt.paste("Keep me here");
    rt.frame(0.);
    let selected = select(&mut rt, 10, 31., 1.)?;
    click(&mut rt, "cite-side")?;
    assert_eq!(rt.state.active.number, 2);
    assert_eq!(rt.state.active.target.thread, None);
    assert_eq!(rt.state.active.target.parent, None);
    assert_eq!(rt.state.active.composed()?, format!("> {selected}\n\n"));
    assert_eq!(
        rt.state.pane(1).context("source pane")?.draft.text,
        "Keep me here"
    );
    click(&mut rt, "quote-2-0-source")?;
    assert_eq!(rt.state.active.number, 1);
    assert!(
        rt.state
            .reading
            .get(&1)
            .context("source position")?
            .match_row
            .take()
            .is_none()
    );
    click(&mut rt, "quote-2-0-remove")?;
    assert!(!rt.state.active.has_draft());
    click(&mut rt, "pane-2/close")?;
    click(&mut rt, "split")?;
    assert_eq!(rt.state.active.draft.text, "Different conversation");
    Ok(())
}

#[test]
fn quote_rendered_inline_formatting() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = fixture(&dir, 1, 1)?;
    let body = "First **bold** and `code` in a reply.\n\nAnother paragraph.";
    rt.update(|s, _| {
        if let Some(m) = s
            .data
            .histories
            .get_mut(&1)
            .and_then(|h| h.messages.last_mut())
        {
            m.body = body.into();
        }
    });
    frames(&mut rt);
    let selected = select(&mut rt, 2, 1., 160.)?;
    assert!(selected.contains("bold and code"), "{selected:?}");
    click(&mut rt, "cite-selection")?;
    let q = &rt.state.active.quotes.first().context("draft quote")?.quote;
    let raw = body.get(q.span.clone()).context("source offsets")?;
    assert!(raw.contains("**bold** and `code"), "{raw:?}");
    assert_eq!(q.text, selected);
    Ok(())
}

#[test]
fn older_quote_rebases_only_to_a_unique_passage_after_an_edit() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = fixture(&dir, 1, 90)?;
    let store = omarchycode::Store::at(dir.path())?;
    store.edit(2, "Moved Reply 1")?;
    rt.update(|s, _| {
        s.active.quotes.push(
            Citation {
                thread: 1,
                source: QuoteSource::Message {
                    message: 2,
                    version: 0,
                },
                prefix_hash: None,
                text: "Reply 1".into(),
                span: 0..7,
                comment: String::new(),
            }
            .into(),
        );
    });
    frames(&mut rt);
    assert!(rt.find("response-2").is_none());
    rt.update(|s, _| s.setup(Arc::new(|| {})));
    click(&mut rt, "quote-1-0-source")?;
    pump_until(&mut rt, |s| s.citing.mark.is_some())?;
    let mark = rt.state.citing.mark.as_ref().context("new source")?;
    assert_eq!(mark.row, Row::Saved(2));
    assert_eq!(mark.ranges.first(), Some(&(6..13)));
    store.edit(2, "Reply 1 and Reply 1")?;
    rt.update(|s, _| s.refresh());
    pump_until(&mut rt, |s| {
        s.data.histories.get(&1).is_some_and(|h| {
            h.messages
                .iter()
                .any(|m| m.id == 2 && m.body == "Reply 1 and Reply 1")
        })
    })?;
    frames(&mut rt);
    click(&mut rt, "quote-1-0-source")?;
    assert!(rt.state.citing.mark.is_none());
    assert!(
        rt.state
            .note
            .as_ref()
            .is_some_and(|v| v.contains("source changed"))
    );
    assert_eq!(rt.state.active.composed()?, "> Reply 1\n\n");
    Ok(())
}

#[test]
fn citation_shortcut_is_optional_and_only_targets_a_visible_selection() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = fixture(&dir, 1, 1)?;
    let key = KeyEvent {
        key: Key::Command('E'),
        mods: Mods {
            shift: true,
            ..Mods::CMD
        },
    };
    select(&mut rt, 2, 1., 32.)?;
    rt.update(|s, tx| assert!(!s.citation_key(&key, tx)));
    let tab = KeyEvent {
        key: Key::Tab,
        mods: Mods::NONE,
    };
    rt.update(|s, tx| assert!(s.key(&tab, tx)));
    frames(&mut rt);
    assert_eq!(rt.presented_focus_key(), Some("cite-selection"));
    rt.update(|s, tx| assert!(s.key(&tab, tx)));
    frames(&mut rt);
    assert_eq!(rt.presented_focus_key(), Some("cite-side"));
    rt.update(|s, tx| assert!(!s.key(&tab, tx)));
    assert!(rt.selected_text().is_some());
    click(&mut rt, "settings")?;
    click(&mut rt, "category-shortcuts")?;
    click(&mut rt, "cite-key")?;
    drop(rt);
    let mut rt = open(&dir, (1420., 900.))?;
    assert!(rt.state.citing.shortcut);
    rt.update(|s, tx| assert!(!s.citation_key(&key, tx)));
    let selected = select(&mut rt, 2, 1., 32.)?;
    rt.update(|s, tx| assert!(s.key(&key, tx)));
    frames(&mut rt);
    assert_eq!(rt.state.active.composed()?, format!("> {selected}\n\n"));
    assert!(rt.state.jobs.is_empty());
    Ok(())
}

#[test]
fn unicode_quote_comment_at_limit_survives_restart() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = fixture(&dir, 1, 1)?;
    select(&mut rt, 2, 1., 32.)?;
    click(&mut rt, "cite-selection")?;
    click(&mut rt, "quote-1-0-edit")?;
    let expected = "🫧".repeat(omarchycode::MAX_EXCERPT / 2);
    rt.paste(format!("{expected}x"));
    frames(&mut rt);
    rt.key(KeyEvent {
        key: Key::Enter,
        mods: Mods {
            shift: true,
            ..Mods::NONE
        },
    });
    frames(&mut rt);
    rt.state.save_workspace()?;
    drop(rt);
    let rt = open(&dir, (1420., 900.))?;
    let quote = rt.state.active.quotes.first().context("saved quote")?;
    assert_eq!(quote.comment.text, expected);
    Ok(())
}

fn streaming(dir: &tempfile::TempDir) -> Result<Runtime<Studio>> {
    let mut rt = fixture(dir, 1, 1)?;
    let program = r"import sys,time,pathlib
data=sys.stdin.read()
if 'explain' in data:
    print(data)
else:
    print('Inspect the **shared draft** carefully.',flush=True)
    for gate in ['extend','finish']:
        for _ in range(1500):
            if pathlib.Path(sys.argv[1],gate).exists(): break
            time.sleep(.01)
        print('The next paragraph is here.',flush=True)";
    let profiles = serde_json::json!([{"name":"Echo","command":"python3","args":["-u","-c",program,dir.path()]}]);
    std::fs::write(dir.path().join("providers.json"), profiles.to_string())?;
    rt.update(|s, _| s.setup(Arc::new(|| {})));
    rt.paste("begin");
    rt.frame(0.);
    click(&mut rt, "pane-1/send")?;
    pump_until(&mut rt, |s| {
        s.jobs
            .get(&1)
            .is_some_and(|j| j.live.reply.contains("shared draft"))
    })?;
    frames(&mut rt);
    Ok(rt)
}

#[test]
fn cite_a_growing_reply_and_track_its_final_location() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = streaming(&dir)?;
    rt.state.speech.sample_voices();
    rt.paste("Keep the follow-up");
    frames(&mut rt);
    let selected = drag(&mut rt, "live-reply-1", 1., 185.)?;
    assert!(selected.contains("shared"), "{selected:?}");
    assert!(rt.find("listen-2").is_some());
    assert!(rt.find("read-here").is_none());
    std::fs::write(dir.path().join("extend"), "")?;
    pump_until(&mut rt, |s| {
        s.jobs
            .get(&1)
            .is_some_and(|job| job.live.reply.contains("next paragraph"))
    })?;
    click(&mut rt, "cite-selection")?;
    assert_eq!(rt.state.active.draft.text, "Keep the follow-up");
    assert_eq!(
        rt.state
            .active
            .quotes
            .first()
            .context("live quote")?
            .quote
            .text,
        selected
    );
    click(&mut rt, "quote-1-0-source")?;
    assert!(rt.state.citing.live.is_some());
    std::fs::write(dir.path().join("finish"), "")?;
    pump_until(&mut rt, |s| s.jobs.is_empty() && s.citing.mark.is_some())?;
    assert_eq!(
        rt.state
            .citing
            .mark
            .as_ref()
            .context("saved highlight")?
            .row,
        Row::Saved(4)
    );
    assert!(rt.state.citing.live.is_none());
    assert_eq!(
        rt.state.reading.get(&1).context("source page")?.before,
        None
    );
    assert!(rt.state.active.composed()?.contains(&selected));
    rt.paste(" still editing");
    rt.frame(0.);
    assert!(rt.find("pane-1/send").is_some());
    Ok(())
}

#[test]
fn send_a_live_quote_from_another_pane_then_reopen_its_source() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = streaming(&dir)?;
    let selected = drag(&mut rt, "live-reply-1", 1., 222.)?;
    click(&mut rt, "cite-side")?;
    rt.paste("explain");
    rt.frame(0.);
    click(&mut rt, "pane-2/send")?;
    pump_until(&mut rt, |s| {
        s.data
            .histories
            .get(&2)
            .is_some_and(|h| h.messages.len() == 2)
    })?;
    assert!(rt.state.jobs.contains_key(&1));
    let store = omarchycode::Store::at(dir.path())?;
    let (items, _) = store.desktop_page(2, None)?;
    let sent = items.first().context("side request")?;
    let QuoteSource::Stream { turn } = &sent.citations.first().context("source link")?.source
    else {
        anyhow::bail!("lost stream")
    };
    assert_eq!(
        items.last().context("reply")?.body.trim(),
        format!("> {selected}\n\nexplain")
    );
    assert_eq!(store.reply_for_turn(1, turn)?, None);
    std::fs::write(dir.path().join("extend"), "")?;
    std::fs::write(dir.path().join("finish"), "")?;
    pump_until(&mut rt, |s| s.jobs.is_empty())?;
    let source = store.reply_for_turn(1, turn)?.context("completed reply")?;
    assert!(source > sent.id);
    rt.state.save_workspace()?;
    drop(rt);
    let mut rt = open(&dir, (1420., 900.))?;
    rt.update(|s, _| s.setup(Arc::new(|| {})));
    click(&mut rt, &format!("sent-quote-{}-0-source", sent.id))?;
    pump_until(&mut rt, |s| s.citing.mark.is_some())?;
    assert_eq!(rt.state.active.target.thread, Some(1));
    assert_eq!(
        rt.state.citing.mark.as_ref().context("mark")?.row,
        Row::Saved(source)
    );
    Ok(())
}

#[test]
fn stopped_source_can_never_link_to_a_retry_with_identical_words() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = streaming(&dir)?;
    let selected = drag(&mut rt, "live-reply-1", 1., 145.)?;
    click(&mut rt, "cite-selection")?;
    click(&mut rt, "pane-1/stop")?;
    pump_until(&mut rt, |s| s.jobs.is_empty())?;
    let store = omarchycode::Store::at(dir.path())?;
    std::fs::write(dir.path().join("extend"), "")?;
    std::fs::write(dir.path().join("finish"), "")?;
    store.run(
        1,
        "retry",
        &std::sync::atomic::AtomicBool::new(false),
        |_| {},
    )?;
    rt.update(|s, _| s.refresh());
    pump_until(&mut rt, |s| {
        s.data
            .histories
            .get(&1)
            .is_some_and(|h| h.messages.len() == 6)
    })?;
    click(&mut rt, "quote-1-0-source")?;
    pump_until(&mut rt, |s| s.citing.resolving.is_none())?;
    assert!(rt.state.citing.mark.is_none());
    assert!(
        rt.state
            .note
            .as_deref()
            .is_some_and(|n| n.contains("no saved reply")),
        "{:?}",
        rt.state.note
    );
    assert!(rt.state.active.composed()?.contains(&selected));
    Ok(())
}

#[test]
fn live_source_matches_a_multiline_span_before_falling_back_to_unique_text() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = fixture(&dir, 1, 1)?;
    let m = rt
        .state
        .data
        .histories
        .get_mut(&1)
        .and_then(|h| h.messages.last_mut())
        .context("source")?;
    let turn = "aa".repeat(16);
    m.work = Some(omarchycode::Work {
        issues: 0,
        turn: turn.clone(),
        elapsed_ms: 2100,
        tools: 0,
    });
    m.body = "**Repeat** this.\n\n**Repeat** this.\n\nNext.".into();
    let start = m.body.rfind("Repeat").context("second")?;
    let end = m.body.len();
    let mut quote = Citation {
        thread: 1,
        source: QuoteSource::Stream { turn },
        span: start..end,
        prefix_hash: Citation::stream_prefix(&m.body, end),
        text: "Repeat this.\n\nNext.".into(),
        comment: String::new(),
    };
    m.body.push_str("\n\nContinuation.");
    assert_eq!(
        selection::locate(&quote, m, false).and_then(|v| v.first().cloned()),
        Some(start..end)
    );
    quote.text = "Repeat".into();
    quote.span = start..start.saturating_add(6);
    quote.prefix_hash = Citation::stream_prefix(&m.body, quote.span.end);
    assert_eq!(
        selection::locate(&quote, m, false).and_then(|v| v.first().cloned()),
        Some(quote.span.clone())
    );
    m.body = "Now Repeat and Repeat again".into();
    assert!(selection::locate(&quote, m, false).is_none());
    m.body = "Now Repeat once".into();
    assert_eq!(
        selection::locate(&quote, m, false).and_then(|v| v.first().cloned()),
        Some(4..10)
    );
    Ok(())
}
