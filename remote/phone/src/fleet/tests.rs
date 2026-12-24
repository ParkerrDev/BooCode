use super::*;
use crate::{
    link::Scope,
    pocket::{Pull, Pulls},
};

/// Made up, with a real certificate, because codes are checked when read.
pub fn home(name: &str, letter: char) -> Home {
    Home {
        scope: Scope::Control,
        workspace: letter.to_string().repeat(32),
        secret: letter.to_string().repeat(64),
        port: 47_128,
        certificate: include_str!("tests/certificate.txt").trim().into(),
        name: name.into(),
        addresses: vec!["192.168.1.4".into()],
    }
}

pub fn list(name: &str, control: bool) -> Result<Workspace> {
    let mut ws: Workspace = serde_json::from_str(
        r#"{"projects":[{"id":5,"name":"Notes"}],
        "threads":[{"id":4,"project":5,"parent":null,"title":"Review","provider":"Echo","status":"idle"},
                   {"id":6,"project":5,"parent":4,"title":"Child","provider":"Echo","status":"idle"}],
        "desk":{"computer":"x","now":9,"loose":5,"threads":{"4":{"tasks":2}},"commands":{"Echo":"echo"}},
        "providers":[{"name":"Echo"}],"prompts":["Go"],"control":true}"#,
    )?;
    ws.control = control;
    ws.desk.computer = name.into();
    Ok(ws)
}

pub fn pair() -> Fleet {
    let mut fleet = Fleet::of(home("strixy", 'a'));
    fleet.put(home("mac", 'b'));
    fleet
}

#[test]
fn the_same_numbers_on_two_computers_stay_apart() -> Result<()> {
    let fleet = pair();
    let all = vec![(0, list("strixy", true)?), (1, list("mac", false)?)];
    let mut ws = Workspace::merged(&fleet, all, &BTreeSet::new());
    let far = ids::joined(1, 4);
    let ids: Vec<i64> = ws.threads.iter().map(|t| t.id).collect();
    assert_eq!(ids, [4, 6, far, ids::joined(1, 6)]);
    assert_eq!(ws.threads.last().and_then(|t| t.parent), Some(far));
    assert_eq!(ws.desk.threads.get(&far).map(|f| f.tasks), Some(2));
    assert_eq!((ws.providers.len(), ws.prompts.len()), (1, 1));
    // Each page offers what its own computer allows.
    for (slot, control) in [(None, true), (Some(1), false), (Some(0), true)] {
        ws.face(slot);
        assert_eq!(ws.control, control);
    }
    ws.leave_out(1);
    assert!(ws.threads.iter().all(|t| ids::slot(t.id) == 0) && ws.machines.len() == 1);
    Ok(())
}

#[test]
fn a_silent_computer_keeps_its_last_rows_and_a_strange_one_loses_them() -> Result<()> {
    let fleet = pair();
    let both = vec![(0, list("strixy", true)?), (1, list("mac", true)?)];
    let whole = Workspace::merged(&fleet, both, &BTreeSet::new());
    let mut away = Workspace::merged(&fleet, vec![(0, list("strixy", true)?)], &BTreeSet::new());
    away.recall(&mut { whole });
    assert_eq!((away.threads.len(), away.projects.len()), (4, 2));
    let mac = away.machine(1).context("mac")?;
    assert_eq!((mac.place, mac.name.as_str()), (Place::Away, "mac"));
    let gone = BTreeSet::from([1]);
    let mut next = Workspace::merged(&fleet, vec![(0, list("strixy", true)?)], &gone);
    next.recall(&mut away);
    assert_eq!(next.threads.len(), 2);
    assert_eq!(next.machine(1).map(|m| m.place), Some(Place::Gone));
    Ok(())
}

#[test]
fn places_are_never_handed_out_twice_and_a_known_computer_keeps_its_own() {
    let mut fleet = pair();
    assert_eq!(fleet.strangers, [(0, 1)]);
    assert_eq!(fleet.put(home("mac again", 'b')), 1);
    assert_eq!(fleet.members.len(), 2);
    assert!(fleet.drop_member(1).is_some() && fleet.strangers.is_empty());
    assert_eq!(fleet.put(home("desk", 'c')), 2);
    assert_eq!(fleet.archive, "a".repeat(32));
}

#[test]
fn one_request_never_spans_two_computers() {
    let fleet = pair();
    let mixed = Query::Create(5, "Echo".into(), Some(ids::joined(1, 4)));
    let error = fleet.execute(mixed).err().map(|e| e.to_string());
    assert_eq!(error.as_deref(), Some("That belongs to another computer."));
    let lost = Query::Tasks(ids::joined(6, 4));
    let error = fleet.execute(lost).err().map(|e| e.to_string());
    assert_eq!(
        error.as_deref(),
        Some("This phone no longer knows that computer.")
    );
}

#[test]
fn a_pull_request_on_both_computers_is_listed_once() {
    let pull = |url: &str, updated| Pull {
        url: url.into(),
        updated,
        ..Pull::default()
    };
    let page = |rows| Pulls {
        rows,
        total: 2,
        ..Pulls::default()
    };
    let all = merge::pulls(vec![
        page(vec![pull("a", 1), pull("b", 3)]),
        page(vec![pull("b", 3), pull("c", 2)]),
    ]);
    let urls: Vec<_> = all.rows.iter().map(|p| p.url.as_str()).collect();
    assert_eq!(urls, ["b", "c", "a"]);
    assert_eq!(all.total, 3);
}
