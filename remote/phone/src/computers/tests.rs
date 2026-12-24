use super::*;
use crate::{
    fleet::tests::{home, list, pair},
    link::Scope,
    view,
};
use anyhow::Result;
use rune::{Env, Runtime};

/// A phone with these two computers on its list.
fn phone(fleet: Fleet) -> Result<Runtime<State>> {
    let mut s = State::initial();
    let all = vec![(0, list("strixy", true)?), (1, list("mac", true)?)];
    s.ws = Workspace::merged(&fleet, all, &BTreeSet::new());
    s.gateway = Some(Gateway::Fleet(fleet));
    s.page = Page::Projects;
    let mut rt = Runtime::new(s, view::screen, (393., 852.), Env::new(true, 3.));
    rt.frame(0.);
    Ok(rt)
}

#[test]
fn a_code_from_outside_waits_for_a_tap_and_the_camera_does_not() -> Result<()> {
    let mut rt = phone(Fleet::of(home("strixy", 'a')))?;
    let code = home("mac", 'b').encode();
    rt.update(|s, tx| s.scan(&code, tx));
    assert!(rt.state.aside.sheet == Some(Sheet::Invite) && !rt.state.busy);
    assert!(rt.state.fleet().is_some_and(|f| f.members.len() == 1));

    let mut rt = phone(Fleet::of(home("strixy", 'a')))?;
    rt.update(|s, tx| {
        s.aside.scanning = true;
        s.scan(&code, tx);
    });
    assert!(rt.state.busy && rt.state.aside.joining.as_deref() == Some("mac"));
    assert!(!rt.state.aside.scanning && rt.state.aside.sheet == Some(Sheet::Joined));
    Ok(())
}

#[test]
fn closing_the_camera_leaves_everything_alone() -> Result<()> {
    let mut rt = phone(pair())?;
    rt.update(|s, tx| {
        s.aside.scanning = true;
        s.scan(CLOSED, tx);
    });
    assert!(!rt.state.aside.scanning && !rt.state.busy && rt.state.error.is_empty());
    let mut code = home("mac", 'b');
    code.scope = Scope::Sync;
    rt.update(|s, tx| s.scan(&code.encode(), tx));
    assert!(rt.state.invitation.is_none() && rt.state.error.contains("for a computer"));
    Ok(())
}

#[test]
fn removing_one_computer_keeps_what_belongs_to_the_other() -> Result<()> {
    let mut rt = phone(pair())?;
    let far = ids::joined(1, 4);
    rt.update(|s, _| {
        s.saved.insert(4, "for strixy".into());
        s.saved.insert(far, "for the mac".into());
        s.remove_computer(1);
    });
    let s = &rt.state;
    assert_eq!(s.saved.keys().collect::<Vec<_>>(), [&4]);
    assert!(s.ws.threads.iter().all(|t| ids::slot(t.id) == 0));
    assert!(s.page == Page::Projects && s.fleet().is_some_and(|f| f.members.len() == 1));
    Ok(())
}

#[test]
fn only_private_addresses_replace_the_ones_a_code_had() {
    let mut fleet = Fleet::of(home("strixy", 'a'));
    assert!(fleet.follow(0, &["10.0.0.9".into()]));
    assert!(!fleet.follow(0, &["1.1.1.1".into()]) && !fleet.follow(7, &["10.0.0.8".into()]));
    let kept = fleet.member(0).map(|m| m.home.addresses.clone());
    assert_eq!(kept, Some(vec!["10.0.0.9".into()]));
}
