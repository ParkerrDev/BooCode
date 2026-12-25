use super::*;
use crate::{
    Computer, Phones, SyncProfile, computers, join_computer,
    link::Scope,
    phone::{
        invitation,
        tests::{here, store},
    },
};
use omarchycode::away::Guest;
use std::sync::atomic::{AtomicBool, Ordering};

mod lost;
mod ties;

struct Desk {
    _dir: tempfile::TempDir,
    store: Store,
    phones: Phones,
}

fn desk(command: &str) -> Result<Desk> {
    let (dir, store) = store()?;
    std::fs::write(dir.path().join("providers.json"), command)?;
    let store = Store::at(store.directory())?;
    let phones = Phones::start(&store)?;
    Ok(Desk {
        _dir: dir,
        store,
        phones,
    })
}

const ECHO: &str = r#"[{"name":"Echo","command":"cat","args":[]}]"#;
const BUSY: &str = r#"[{"name":"Echo","command":"sleep","args":["30"]}]"#;

fn pair(host: &Desk, guest: &Desk) -> Result<(Computer, SyncProfile)> {
    let (home, _) = invitation(
        &host.store,
        Scope::Sync,
        here(),
        Some(&host.phones.handle()),
    )?;
    let met = join_computer(&guest.store, &home.encode())?;
    let profile = SyncProfile::inspect(&met.path)?;
    Ok((met, profile))
}

fn copy(guest: &Desk, device: &str, thread: i64) -> Result<i64> {
    let at = Origin {
        device: device.into(),
        thread,
    };
    let about = Guest {
        title: "New thread".into(),
        project: "Lighthouse".into(),
        provider: "Echo".into(),
        loose: false,
    };
    Ok(guest.store.open_copy(&at, &about)?)
}

fn said(store: &Store, thread: i64) -> Result<Vec<(String, String)>> {
    let all = store.messages(thread)?;
    Ok(all.into_iter().map(|m| (m.role, m.body)).collect())
}

fn errand(prompt: &str) -> Errand {
    Errand {
        prompt: prompt.into(),
        ..Errand::default()
    }
}

#[test]
fn a_thread_there_is_used_from_here_and_followed_when_it_goes_on_there() -> Result<()> {
    let (host, guest) = (desk(ECHO)?, desk(ECHO)?);
    let (met, profile) = pair(&host, &guest)?;
    let far = profile.visit()?;
    let offer = far.offer()?;
    assert_eq!(offer.providers, ["Echo"]);
    let place = offer.places.first().context("no project there")?;
    let there = far.begin(place.id, "Echo")?;
    let here = copy(&guest, &met.id, there)?;
    let go = AtomicBool::new(false);
    let mut began = 0;
    let last = far.converse(
        (&guest.store, here),
        Some(&errand("Fix the lamp")),
        Wish::default,
        |h| {
            if matches!(h, Heard::Began(_)) {
                began += 1;
            }
        },
    )?;
    assert!(!last.running && !last.failed && (1..=2).contains(&began));
    let now = said(&host.store, there)?;
    assert_eq!(now.len(), 2, "{now:?}");
    assert_eq!(said(&guest.store, here)?, now);
    assert_ne!(guest.store.thread_by_id(here)?.title, "New thread");
    let chosen = Choose {
        thread: Some(there),
        project: place.id,
        provider: "Echo".into(),
        ..Choose::default()
    };
    assert_eq!(far.choose(&chosen)?, there);
    assert!(!far.dress(&guest.store, here, there)?, "nothing changed");

    // The other computer goes on by itself, for longer than one page.
    for n in 0..25 {
        let prompt = format!("Again {n}");
        host.store.run(there, &prompt, &go, |_| ())?;
    }
    assert_eq!(far.follow(&guest.store, here)?.changed, 50);
    assert_eq!(said(&guest.store, here)?, said(&host.store, there)?);
    assert_eq!(far.follow(&guest.store, here)?, Said::default());

    // A copy made later has the whole conversation too, and files travel.
    let file = Errand {
        prompt: "Read this".into(),
        files: vec![("notes.txt".into(), b"Lamp notes".to_vec())],
        ..Errand::default()
    };
    far.converse((&guest.store, here), Some(&file), Wish::default, |_| ())?;
    let sent = said(&guest.store, here)?;
    assert!(
        sent.iter()
            .any(|(_, body)| body.ends_with("_Attached: notes.txt_"))
    );
    assert_eq!(sent.len(), 54);
    Ok(())
}

#[test]
fn stop_and_answers_reach_the_agent_there() -> Result<()> {
    let (host, guest) = (desk(BUSY)?, desk(ECHO)?);
    let (met, profile) = pair(&host, &guest)?;
    let far = profile.visit()?;
    let there = host.store.thread(1, "Echo", None)?;
    let here = copy(&guest, &met.id, there)?;
    let go = AtomicBool::new(false);
    let mut turn = String::new();
    let mut asked = false;
    far.converse(
        (&guest.store, here),
        Some(&errand("Wait")),
        || {
            if go.load(Ordering::Acquire) {
                Wish::Stop
            } else {
                Wish::Follow
            }
        },
        |heard| match heard {
            Heard::Began(name) if !name.is_empty() => {
                turn = name.into();
                let db = rusqlite::Connection::open(host.store.directory().join("state.db"));
                let ask = "INSERT INTO bs_permissions(thread,what) VALUES(?,'edit')";
                asked = db.is_ok_and(|db| db.execute(ask, [there]).is_ok());
            }
            Heard::Ask(Some(review)) => {
                assert_eq!(review.what, "edit");
                let yes = profile
                    .visit()
                    .and_then(|far| far.decide(there, &turn, &review.ticket, true));
                assert!(yes.is_ok(), "{yes:?}");
                assert!(
                    profile
                        .visit()
                        .and_then(|far| far.decide(there, &turn, "x", true))
                        .is_err()
                );
                go.store(true, Ordering::Release);
            }
            _ => (),
        },
    )?;
    assert!(asked && go.load(Ordering::Acquire), "nobody was asked");
    assert_eq!(host.store.inspect(there)?.status, "stopped");
    Ok(())
}

#[test]
fn leaving_lets_the_agent_there_work_on() -> Result<()> {
    let (host, guest) = (desk(BUSY)?, desk(ECHO)?);
    let (met, profile) = pair(&host, &guest)?;
    let far = profile.visit()?;
    let there = host.store.thread(1, "Echo", None)?;
    let here = copy(&guest, &met.id, there)?;
    let told = AtomicBool::new(false);
    let wish = || {
        if told.load(Ordering::Acquire) {
            Wish::Leave
        } else {
            Wish::Follow
        }
    };
    let last = far.converse((&guest.store, here), Some(&errand("Wait")), wish, |h| {
        if matches!(h, Heard::Copied) {
            told.store(true, Ordering::Release);
        }
    })?;
    assert!(last.running);
    assert_eq!(host.store.inspect(there)?.status, "running");
    host.store.stop_thread(there)?;
    Ok(())
}

#[test]
fn lists_go_both_ways_without_a_whole_sync() -> Result<()> {
    let (host, guest) = (desk(ECHO)?, desk(ECHO)?);
    let (_, profile) = pair(&host, &guest)?;
    for (desk, title) in [(&host, "Over there"), (&guest, "Over here")] {
        let id = desk.store.thread(1, "Echo", None)?;
        desk.store.rename_thread(id, title)?;
    }
    profile.trade_lists(&guest.store)?;
    for (desk, title) in [(&host, "Over here"), (&guest, "Over there")] {
        let lists = crate::elsewhere(&desk.store)?;
        let names = lists.iter().flat_map(|l| &l.threads).map(|t| &t.title);
        assert_eq!(names.collect::<Vec<_>>(), [title]);
    }
    Ok(())
}

#[test]
fn a_computer_that_may_only_sync_sees_no_messages() -> Result<()> {
    let (host, guest) = (desk(ECHO)?, desk(ECHO)?);
    let (met, profile) = pair(&host, &guest)?;
    let there = host.store.thread(1, "Echo", None)?;
    let here = copy(&guest, &met.id, there)?;
    let id = crate::clients(&host.store)?.first().context("no grant")?.id;
    crate::set_uses(&host.store, id, false)?;
    let far = profile.visit()?;
    assert!(far.offer().is_err() && far.follow(&guest.store, here).is_err());
    let refused = far.begin(1, "Echo").map_err(|e| e.to_string());
    assert!(refused.is_err_and(|e| e.contains("Settings, Access")));
    assert!(profile.reach()?, "it still syncs");
    crate::set_uses(&host.store, id, true)?;
    assert!(far.offer().is_ok());
    // Pairing more computers is not among what it may do.
    let more: Result<Option<String>> = far.post("v1/introduce", &"a".repeat(32));
    assert!(more.is_err());
    Ok(())
}

#[test]
fn pairing_leads_both_ways() -> Result<()> {
    let (host, guest) = (desk(ECHO)?, desk(ECHO)?);
    let (_, profile) = pair(&host, &guest)?;
    profile.invite_back(&guest.store)?;
    let list = computers(host.store.directory())?;
    let [back] = list.as_slice() else {
        anyhow::bail!("expected one computer, found {}", list.len())
    };
    assert!(!back.auto, "both would sync the same things");
    assert!(SyncProfile::inspect(&back.path)?.visit()?.offer().is_ok());
    profile.invite_back(&guest.store)?;
    assert_eq!(computers(host.store.directory())?.len(), 1);
    Ok(())
}
