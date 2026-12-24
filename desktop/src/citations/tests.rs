use super::*;
use crate::{
    check::{click, open},
    tests::fixture,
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
    crate::check::act(&mut rt, crate::Action::Split);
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
