use super::*;
use crate::{check::open, tests::workspace};
use anyhow::{Context, Result};
use rune::{Key, KeyEvent, Mods, Runtime};
use tempfile::TempDir;

pub(crate) fn fixture(dir: &TempDir, panes: usize, n: i64) -> Result<Runtime<Studio>> {
    drop(workspace(dir, panes)?);
    let db = rusqlite::Connection::open(dir.path().join("state.db"))?;
    db.create_scalar_function(
        "reusable",
        1,
        rusqlite::functions::FunctionFlags::SQLITE_DETERMINISTIC,
        |_| Ok(true),
    )?;
    let tx = db.unchecked_transaction()?;
    for thread in 1..=panes {
        for i in 1..=n {
            tx.execute(
                "INSERT INTO messages(thread,role,body) VALUES(?1,'user',?2),(?1,'assistant',?3)",
                rusqlite::params![
                    i64::try_from(thread)?,
                    format!("Prompt {i}"),
                    format!("Reply {i}")
                ],
            )?;
        }
    }
    tx.commit()?;
    let mut rt = open(dir, (1420., 900.))?;
    frames(&mut rt);
    Ok(rt)
}

fn frames(rt: &mut Runtime<Studio>) {
    for _ in 0..7 {
        rt.frame(0.05);
    }
}

fn offset(rt: &Runtime<Studio>, thread: i64) -> Result<f64> {
    let key = format!("thread-{thread}/conversation");
    Ok(rt.scroll_offset_f64(&key).context("timeline")?.1)
}

#[test]
fn minimap_hover_scrub_click_wheel_and_keyboard() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = fixture(&dir, 1, 18)?;
    let (x, y) = rt.find("turns").context("turn track")?;
    let bottom = offset(&rt, 1)?;
    assert!(bottom > 500.);
    rt.pointer_move(x, y - 68.);
    frames(&mut rt);
    assert!(rt.find("turn-preview").is_some());
    assert_eq!(
        rt.state.reading.get(&1).context("reader")?.map.active(),
        Some(1)
    );
    assert!((offset(&rt, 1)? - bottom).abs() < 1.);
    rt.pointer_down(x, y - 68.);
    rt.pointer_move(x, y - 52.);
    frames(&mut rt);
    assert_eq!(
        rt.state.reading.get(&1).context("reader")?.map.active(),
        Some(5)
    );
    rt.pointer_up(x, y - 52.);
    frames(&mut rt);
    let jump = offset(&rt, 1)?;
    assert!(
        jump > 0. && jump < bottom - 100.,
        "jump {jump} from {bottom}"
    );
    rt.wheel(x, y, -320.);
    frames(&mut rt);
    assert!(offset(&rt, 1)? > jump + 10.);
    rt.pointer_move(100., 50.);
    frames(&mut rt);
    assert!(rt.find("turn-preview").is_none());
    rt.update(|_, tx| tx.focus("turns", true));
    frames(&mut rt);
    for key in [Key::Home, Key::Enter] {
        rt.key(KeyEvent {
            key,
            mods: Mods::NONE,
        });
        frames(&mut rt);
    }
    assert!(offset(&rt, 1)? < 1.);
    for key in [Key::End, Key::Text(" ".into())] {
        rt.key(KeyEvent {
            key,
            mods: Mods::NONE,
        });
        frames(&mut rt);
    }
    assert!((offset(&rt, 1)? - bottom).abs() < 1.);
    Ok(())
}

#[test]
fn narrow_minimap_tracks_only_its_split() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = fixture(&dir, 2, 10)?;
    let (x, y) = rt.find("turn-map-2/turns").context("second pane")?;
    let first = offset(&rt, 1)?;
    rt.pointer_move(x, y - 36.);
    frames(&mut rt);
    assert!(rt.find("turn-map-2/turn-preview").is_some());
    assert!(rt.find("turn-map-1/turn-preview").is_none());
    rt.pointer_down(x, y - 36.);
    rt.pointer_up(x, y - 36.);
    frames(&mut rt);
    assert!((offset(&rt, 1)? - first).abs() < 1.);
    assert!(offset(&rt, 2)? < 1.);
    Ok(())
}

#[test]
fn compressed_minimap_jumps_to_turn_outside_loaded_page() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = fixture(&dir, 1, 190)?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    rt.paste("My draft");
    frames(&mut rt);
    let (x, y) = rt.find("turns").context("track")?;
    assert!(rt.find("tick-189").is_none());
    assert!(rt.state.message_by_id(1).is_none());
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    for _ in 0..100 {
        rt.update(|s, tx| {
            s.poll(0., tx);
        });
        rt.frame(0.05);
        if rt.state.message_by_id(191).is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    frames(&mut rt);
    let reader = rt.state.reading.get(&1).context("reader")?;
    assert!(reader.before.is_some());
    assert!(
        reader.map.visible.contains(&191),
        "{:?}",
        reader.map.visible
    );
    assert_eq!(rt.state.active.draft.text, "My draft");
    crate::check::click(&mut rt, "scroll-end")?;
    for _ in 0..100 {
        rt.update(|s, tx| {
            s.poll(0., tx);
        });
        rt.frame(0.05);
        if rt.state.message_by_id(380).is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    frames(&mut rt);
    assert!(rt.state.message_by_id(380).is_some());
    assert!(rt.find("scroll-end").is_none());
    Ok(())
}

#[test]
fn scaled_markers_and_accessible_turns_jump_to_the_same_message() -> Result<()> {
    use rune::accesskit::{Action, ActionData};
    let dir = tempfile::tempdir()?;
    let mut rt = fixture(&dir, 1, 16)?;
    for scale in [1., 1.25, 1.5, 2.] {
        rt.set_viewport((1280., 800.), scale);
        frames(&mut rt);
        let (x, y) = rt.find("tick-3").context("fourth mark")?;
        let (_, next) = rt.find("tick-4").context("fifth mark")?;
        assert!((next - y - 8.).abs() < 1.);
        rt.pointer_move(x, y);
        frames(&mut rt);
        let mark = rt
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("tick-3"))
            .context("expanded mark")?;
        let [_, _, w, h] = mark.rect;
        assert!(
            (w - 24.).abs() < 1. && (h - 2.).abs() < 1.,
            "{:?}",
            mark.rect
        );
        assert!(rt.a11y_json().contains("Turn 4 of 16, Prompt 4"));
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        frames(&mut rt);
        let reader = rt.state.reading.get(&1).context("reader")?;
        assert!(reader.map.visible.contains(&7));
        rt.pointer_move(100., 50.);
        frames(&mut rt);
        assert!(rt.accessibility_action(
            "turns",
            Action::SetValue,
            Some(ActionData::NumericValue(9.))
        ));
        frames(&mut rt);
        assert!(rt.a11y_json().contains("Turn 9 of 16, Prompt 9"));
        assert!(rt.accessibility_action("turns", Action::Increment, None));
        frames(&mut rt);
        assert!(rt.a11y_json().contains("Turn 10 of 16, Prompt 10"));
        assert!(
            rt.state
                .reading
                .get(&1)
                .context("reader")?
                .map
                .visible
                .contains(&19)
        );
    }
    Ok(())
}
