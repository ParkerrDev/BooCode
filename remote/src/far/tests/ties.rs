//! Who may bring in which computer, and what is left of one that is revoked.
use super::*;
use crate::home::Home;

fn code(desk: &Desk) -> Result<Home> {
    let nudge = desk.phones.handle();
    Ok(invitation(&desk.store, Scope::Sync, here(), Some(&nudge))?.0)
}

fn grant(desk: &Desk) -> Result<i64> {
    let all = crate::clients(&desk.store)?;
    Ok(all.first().context("no grant")?.id)
}

fn known(desk: &Desk) -> Result<Vec<String>> {
    let all = computers(desk.store.directory())?;
    Ok(all.into_iter().map(|c| c.id).collect())
}

fn titles(desk: &Desk) -> Result<Vec<String>> {
    let lists = crate::elsewhere(&desk.store)?;
    let threads = lists.into_iter().flat_map(|l| l.threads);
    Ok(threads.map(|t| t.title).collect())
}

fn named(desk: &Desk, title: &str) -> Result<i64> {
    let id = desk.store.thread(1, "Echo", None)?;
    desk.store.rename_thread(id, title)?;
    Ok(id)
}

fn back(far: &Far, code: &str) -> Result<()> {
    far.post(crate::sync::back::PATH, &code)
}

#[test]
fn only_the_computer_that_paired_gets_a_way_back() -> Result<()> {
    let (host, guest, third) = (desk(ECHO)?, desk(ECHO)?, desk(ECHO)?);
    let (_, profile) = pair(&host, &guest)?;
    let far = profile.visit()?;
    let own = code(&guest)?.encode();
    assert!(back(&far, &code(&third)?.encode()).is_err(), "a third one");
    crate::set_uses(&host.store, grant(&host)?, false)?;
    assert!(back(&far, &own).is_err(), "it may only sync");
    crate::set_uses(&host.store, grant(&host)?, true)?;
    // A grant from before computers said who they are.
    let db = rusqlite::Connection::open(host.store.directory().join("pairing.db"))?;
    db.execute_batch("ALTER TABLE device_computers RENAME TO kept")?;
    assert!(back(&far, &own).is_err(), "nobody knows whose key this is");
    let told = profile.invite_back(&guest.store).map_err(|e| e.to_string());
    assert!(told.is_err_and(|e| e.contains("Pair the two computers again")));
    assert_eq!(known(&host)?, [""; 0]);
    db.execute_batch("DROP TABLE device_computers; ALTER TABLE kept RENAME TO device_computers")?;
    // The attempt above replaced the first code.
    back(&far, &code(&guest)?.encode())?;
    assert_eq!(known(&host)?, [crate::grants::workspace(&guest.store)?]);
    Ok(())
}

#[test]
fn a_code_for_a_gateway_is_not_followed_for_another_computer() -> Result<()> {
    let (host, guest) = (desk(ECHO)?, desk(ECHO)?);
    let (_, profile) = pair(&host, &guest)?;
    let inner = std::net::TcpListener::bind("127.0.0.1:0")?;
    inner.set_nonblocking(true)?;
    let port = inner.local_addr()?.port();
    let (own, key) = (crate::grants::workspace(&guest.store)?, "b".repeat(64));
    let code = format!("tasto://pair#1~sync~{own}~{key}~http://127.0.0.1:{port}~");
    assert!(back(&profile.visit()?, &code).is_err());
    std::thread::sleep(Duration::from_millis(200));
    assert!(inner.accept().is_err(), "it asked a service of its own");
    Ok(())
}

#[test]
fn a_revoked_computer_is_forgotten_here() -> Result<()> {
    let (host, guest) = (desk(ECHO)?, desk(ECHO)?);
    let (_, profile) = pair(&host, &guest)?;
    profile.invite_back(&guest.store)?;
    let way = computers(host.store.directory())?;
    let way = way.first().context("no way back")?.path.clone();
    let kept = SyncProfile::inspect(&way)?;
    named(&guest, "Made there")?;
    kept.trade_lists(&host.store)?;
    assert_eq!(titles(&host)?, ["Made there"]);
    // An older key of the same computer goes with it.
    pair(&host, &guest)?;
    crate::revoke(&host.store, grant(&host)?)?;
    named(&host, "Made after")?;
    assert!(crate::clients(&host.store)?.is_empty() && known(&host)?.is_empty());
    assert!(!way.exists() && kept.trade_lists(&host.store).is_err());
    assert!(titles(&host)?.is_empty() && titles(&guest)?.is_empty());
    assert!(profile.reach().is_err());
    Ok(())
}

#[test]
fn a_computer_only_speaks_for_itself() -> Result<()> {
    let (host, guest) = (desk(ECHO)?, desk(ECHO)?);
    let (_, profile) = pair(&host, &guest)?;
    named(&guest, "Mine")?;
    profile.trade_lists(&guest.store)?;
    let own = crate::grants::workspace(&guest.store)?;
    let list = json!({
        "id": crate::sync::identity(&host.store)?, "from": "c".repeat(32), "name": "Desk",
        "threads": [{"id":1,"title":"Not mine","project":"","provider":"","status":"","active":null}],
    });
    let far = profile.visit()?;
    let _reply: serde_json::Value = far.post(crate::sync::threads::PATH, &list)?;
    let lists = crate::elsewhere(&host.store)?;
    assert_eq!(lists.iter().map(|l| &l.device).collect::<Vec<_>>(), [&own]);
    // One that never said who it is cannot take the place of another.
    let db = rusqlite::Connection::open(host.store.directory().join("pairing.db"))?;
    db.execute_batch(
        "DELETE FROM device_computers;
         UPDATE elsewhere SET device=printf('%032d',7),digest=NULL,threads='[]'",
    )?;
    let mut list = list;
    if let Some(from) = list.get_mut("from") {
        *from = json!(format!("{:032}", 7));
    }
    let _reply: serde_json::Value = far.post(crate::sync::threads::PATH, &list)?;
    assert_eq!(titles(&host)?, [""; 0]);
    Ok(())
}

#[test]
fn the_door_closes_again_when_there_is_no_way_back() -> Result<()> {
    let (host, guest) = (desk(ECHO)?, desk(ECHO)?);
    let (_, profile) = pair(&host, &guest)?;
    crate::set_door(&guest.store, false)?;
    drop(host);
    assert!(profile.invite_back(&guest.store).is_err());
    assert!(!crate::door(&guest.store)?.on);
    let db = rusqlite::Connection::open(guest.store.directory().join("pairing.db"))?;
    let codes: i64 = db.query_row("SELECT count(*) FROM invitations", [], |r| r.get(0))?;
    assert_eq!(codes, 0, "a code still lets somebody in");
    Ok(())
}

#[test]
fn pairing_again_repairs_the_way_back() -> Result<()> {
    let (host, guest) = (desk(ECHO)?, desk(ECHO)?);
    let (_, profile) = pair(&host, &guest)?;
    profile.invite_back(&guest.store)?;
    for revoked in [false, true] {
        let id = grant(&guest)?;
        if revoked {
            crate::revoke(&guest.store, id)?;
        } else {
            crate::set_uses(&guest.store, id, false)?;
        }
        let (_, again) = pair(&host, &guest)?;
        again.invite_back(&guest.store)?;
        let all = computers(host.store.directory())?;
        let [way] = all.as_slice() else {
            anyhow::bail!("expected one computer, found {}", all.len())
        };
        assert!(SyncProfile::inspect(&way.path)?.visit()?.offer().is_ok());
        assert_eq!(crate::clients(&guest.store)?.len(), 1, "an old key stayed");
    }
    // One that works stays as it is.
    let before = computers(host.store.directory())?;
    pair(&host, &guest)?.1.invite_back(&guest.store)?;
    assert_eq!(computers(host.store.directory())?, before);
    Ok(())
}

#[test]
fn a_third_device_gets_nothing_of_a_copy() -> Result<()> {
    let (host, middle, third) = (desk(ECHO)?, desk(ECHO)?, desk(ECHO)?);
    let (met, profile) = pair(&host, &middle)?;
    let there = host.store.thread(1, "Echo", None)?;
    let go = AtomicBool::new(false);
    host.store.run(there, "Only for you", &go, |_| ())?;
    let here = copy(&middle, &met.id, there)?;
    profile.visit()?.follow(&middle.store, here)?;
    let message = middle.store.messages(here)?.first().map_or(0, |m| m.id);
    let far = pair(&middle, &third)?.1.visit()?;
    let status = |path: &str, body: Option<serde_json::Value>| -> Result<u16> {
        let body = body.map(|b| serde_json::to_vec(&b)).transpose()?;
        let asked = far.peer.answer(path, body.map(|b| (JSON, b)), LIMIT);
        Ok(far.rt.block_on(asked)?.0.as_u16())
    };
    for path in ["history", "messages", "tasks"] {
        let end = if path == "history" { "/0" } else { "" };
        assert_eq!(
            status(&format!("v1/{path}/{here}{end}"), None)?,
            404,
            "{path}"
        );
    }
    let fork = json!({"id":message,"version":0,"body":"x","resend":false});
    let edit = json!({"id":message,"version":0,"body":"x"});
    let named = json!({"id":here,"act":{"rename":"x"}});
    for (path, body) in [("branch", fork), ("edit", edit), ("organize", named)] {
        assert_eq!(status(&format!("v1/{path}"), Some(body))?, 404, "{path}");
    }
    let all: serde_json::Value = far.get("v1/workspace")?;
    let facts = all.pointer("/desk/threads").and_then(|t| t.as_object());
    assert!(facts.is_some_and(|f| !f.contains_key(&here.to_string())));
    Ok(())
}

#[test]
fn windows_only_read_again_when_a_list_is_different() -> Result<()> {
    let (host, guest) = (desk(ECHO)?, desk(ECHO)?);
    let (_, profile) = pair(&host, &guest)?;
    let id = named(&host, "Over there")?;
    let told = || {
        [&host, &guest].map(|d| std::fs::remove_file(d.store.directory().join("changed")).is_ok())
    };
    profile.trade_lists(&guest.store)?;
    told();
    profile.trade_lists(&guest.store)?;
    assert_eq!(told(), [false, false], "nothing changed");
    host.store.rename_thread(id, "Over here")?;
    told();
    profile.trade_lists(&guest.store)?;
    assert_eq!(told(), [false, true]);
    Ok(())
}
