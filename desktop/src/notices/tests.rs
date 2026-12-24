use super::since;
use crate::{
    Panel, Studio,
    check::{click, open, wait_until},
    picker::{Catalog, Choice},
};
use anyhow::{Context, Result};
use omarchycode::{
    Store,
    notices::{Kind, Place},
};
use rune::Runtime;

fn window(dir: &tempfile::TempDir, threads: usize) -> Result<(Store, Vec<i64>, Runtime<Studio>)> {
    std::fs::write(
        dir.path().join("providers.json"),
        r#"[{"name":"Echo","command":"cat"},{"name":"Claude","command":"claude"}]"#,
    )?;
    let store = Store::at(dir.path())?;
    let ids = (0..threads)
        .map(|_| store.thread(1, "Echo", None))
        .collect::<omarchycode::Result<Vec<_>>>()?;
    store.save_layout(ids.get(..1).context("thread")?)?;
    let mut rt = open(dir, (1420., 900.))?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    Ok((store, ids, rt))
}

#[test]
fn the_bell_lists_reads_and_clears() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (store, ids, mut rt) = window(&dir, 2)?;
    let other = *ids.get(1).context("second")?;
    store.notify(
        Kind::Finished,
        "Other thread",
        "Turn finished.",
        &Place::Thread(other),
    )?;
    store.notify(Kind::Info, "Hello", "", &Place::Nowhere)?;
    rt.update(|s, _| s.refresh());
    wait_until(&mut rt, |s| s.data.notices.len() == 2)?;
    assert!(rt.find("inbox-unread").is_some());
    click(&mut rt, "inbox")?;
    assert!(rt.find("notice-popup").is_some());
    let first = rt.state.data.notices.last().context("notice")?.id;
    click(&mut rt, &format!("notice-{first}"))?;
    wait_until(&mut rt, |s| {
        s.active.target.thread == Some(other)
            && s.data.notices.iter().filter(|n| n.unread).count() == 1
    })?;
    assert!(rt.find("notice-popup").is_none());
    click(&mut rt, "inbox")?;
    click(&mut rt, "notice-read")?;
    wait_until(&mut rt, |s| s.data.notices.iter().all(|n| !n.unread))?;
    assert!(rt.find("inbox-unread").is_none());
    click(&mut rt, "notice-clear")?;
    wait_until(&mut rt, |s| s.data.notices.is_empty())?;
    click(&mut rt, "notice-reports")?;
    assert_eq!(rt.state.panel, Some(Panel::Inbox));
    Ok(())
}

#[test]
fn a_turn_on_screen_is_read_and_one_elsewhere_is_not() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (_store, ids, mut rt) = window(&dir, 2)?;
    let (Some(&shown), Some(&other)) = (ids.first(), ids.get(1)) else {
        anyhow::bail!("threads");
    };
    rt.update(move |s, _| {
        s.post_turn(shown, None);
        s.post_turn(other, Some("It broke"));
    });
    wait_until(&mut rt, |s| {
        let state = |id| {
            s.data
                .notices
                .iter()
                .find(|n| n.target == Place::Thread(id))
                .map(|n| (n.kind, n.unread))
        };
        state(shown) == Some((Kind::Finished, false)) && state(other) == Some((Kind::Failed, true))
    })?;
    rt.update(move |s, tx| {
        s.window_focused(false, tx);
        s.post_turn(shown, None);
    });
    wait_until(&mut rt, |s| {
        s.data
            .notices
            .iter()
            .any(|n| n.target == Place::Thread(shown) && n.unread)
    })?;
    // Coming back to the window reads what is on screen.
    rt.update(|s, tx| s.window_focused(true, tx));
    wait_until(&mut rt, |s| {
        !s.data
            .notices
            .iter()
            .any(|n| n.target == Place::Thread(shown) && n.unread)
    })
}

fn list(ids: &[&str]) -> Catalog {
    let models = ids
        .iter()
        .map(|id| Choice {
            provider: "Claude".into(),
            id: (*id).into(),
            name: (*id).into(),
            ..Choice::default()
        })
        .collect();
    Catalog::from([("Claude".to_owned(), models)])
}

#[test]
fn a_new_top_model_is_told_once_and_the_first_list_is_silent() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (store, _ids, mut rt) = window(&dir, 1)?;
    // Each read is its own task. The first one has to be done before the next.
    let first = list(&["fable-1", "opus-1"]);
    let first = super::post::sightings(
        "Claude",
        first.get("Claude").context("list")?,
        &std::collections::BTreeMap::new(),
    );
    assert_eq!(store.sight_models("list:Claude", &first, None)?.len(), 0);
    rt.update(|s, _| {
        s.saw_lists("list", &list(&["fable-2", "fable-1", "opus-1"]));
        s.saw_lists("list", &list(&["fable-2", "fable-1", "opus-1"]));
    });
    wait_until(&mut rt, |s| {
        s.data.notices.iter().any(|n| n.kind == Kind::Model)
    })?;
    std::thread::sleep(std::time::Duration::from_millis(100));
    let models: Vec<_> = store
        .notices()?
        .into_iter()
        .filter(|n| n.kind == Kind::Model)
        .collect();
    assert_eq!(models.len(), 1, "{models:?}");
    assert!(models.first().is_some_and(|n| n.title.contains("fable-2")));
    Ok(())
}

#[test]
fn a_reset_credit_and_a_spent_window_are_told_once() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (store, _ids, mut rt) = window(&dir, 1)?;
    for _ in 0..2 {
        rt.update(|s, _| {
            s.data.usage = crate::limits::sample_accounts();
            s.post_changes();
        });
    }
    wait_until(&mut rt, |s| s.data.notices.len() >= 3)?;
    let kinds: Vec<_> = store.notices()?.iter().map(|n| n.kind).collect();
    assert_eq!(kinds.iter().filter(|k| **k == Kind::Reset).count(), 1);
    assert_eq!(kinds.iter().filter(|k| **k == Kind::Limit).count(), 2);
    Ok(())
}

#[test]
fn times_read_short() {
    assert_eq!(since(1_000, 1_030), "now");
    assert_eq!(since(1_000, 1_000 + 8 * 60), "8m");
    assert_eq!(since(1_000, 1_000 + 5 * 3_600), "5h");
    assert_eq!(since(1_000, 1_000 + 3 * 86_400), "3d");
}
