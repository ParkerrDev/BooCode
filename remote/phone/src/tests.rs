use super::*;
use anyhow::{Context, Result};
use rune::{Env, Runtime};

fn tap(rt: &mut Runtime<State>, key: &str) -> Result<()> {
    rt.frame(0.0);
    let (x, y) = rt.find(key).with_context(|| format!("Missing {key}"))?;
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.02);
    Ok(())
}

#[test]
fn a_draft_survives_navigation_until_explicitly_discarded() -> Result<()> {
    let mut state = State::initial();
    state.ws = serde_json::from_str(
        r#"{
        "projects":[{"id":5,"name":"Notes"}],
        "threads":[{"id":4,"project":5,"title":"Review","provider":"Echo","status":"idle"}],
        "providers":[],"control":true,"prompts":["Check the build"]
    }"#,
    )?;
    state.page = Page::Projects;
    let mut rt = Runtime::new(state, view::screen, (393.0, 852.0), Env::new(true, 3.0));
    rt.set_safe_area([59.0, 0.0, 34.0, 0.0]);
    tap(&mut rt, "thread-4")?;
    rt.update(|state, _| state.page = Page::Catalog);
    tap(&mut rt, "prompt-0")?;
    assert_eq!(rt.state.draft.text, "Check the build");
    rt.set_keyboard_inset(310.0);
    tap(&mut rt, "back")?;
    rt.set_keyboard_inset(0.0);
    tap(&mut rt, "thread-4")?;
    assert_eq!(rt.state.draft.text, "Check the build");
    tap(&mut rt, "back")?;
    tap(&mut rt, "back")?;
    assert!(rt.state.page == Page::Disconnect);
    tap(&mut rt, "disconnect")?;
    assert!(rt.state.draft.text.is_empty() && rt.state.saved.is_empty());
    Ok(())
}

#[test]
fn read_only_threads_hide_all_mutations() -> Result<()> {
    let mut state = State::initial();
    state.page = Page::Chat;
    state.transcript = serde_json::from_str(
        r#"{"running":false,"messages":[{"id":1,"role":"assistant","body":"Result","edited":true,"version":4}]}"#,
    )?;
    let mut rt = Runtime::new(state, view::screen, (320.0, 650.0), Env::new(false, 2.0));
    rt.frame(0.0);
    assert!(rt.find("edit-1").is_none() && rt.find("send").is_none());
    rt.update(|state, _| state.ws.control = true);
    tap(&mut rt, "edit-1")?;
    assert!(rt.state.page == Page::Editor(1, 4));
    assert_eq!(rt.state.edits.text, "Result");
    Ok(())
}

#[test]
fn credentials_must_go_to_one_private_origin() {
    let key = "a".repeat(64);
    assert!(Gateway::new("https://example.test", &key).is_ok());
    for server in [
        "http://example.test",
        "https://user@example.test",
        "https://example.test/api",
        "https://example.test/?k=test",
    ] {
        assert!(Gateway::new(server, &key).is_err());
    }
    assert!(Gateway::new("https://example.test", "short").is_err());
}

#[test]
fn scanned_links_require_a_tap_and_cannot_replace_an_active_session() -> Result<()> {
    let mut rt = Runtime::new(
        State::initial(),
        view::screen,
        (393., 852.),
        Env::new(true, 3.),
    );
    let make = |scope: &str, origin: &str| {
        format!(
            "pbraincode://pair#1~{scope}~{}~{}~{origin}~https://remote.test",
            "0".repeat(32),
            "a".repeat(64)
        )
    };
    for (scope, origin) in [
        ("sync", "https://desk.local"),
        ("control", "http://desk.local"),
        ("view", "https://user@desk.local"),
        ("control", "https://example.org"),
    ] {
        rt.update(|s, tx| s.scan(&make(scope, origin), tx));
        assert!(rt.state.invitation.is_none());
    }
    let url = make("view", "https://desk.local");
    rt.update(|s, tx| s.scan(&url, tx));
    rt.frame(0.);
    assert!(rt.find("pair").is_some() && rt.find("key").is_none());
    assert!(!rt.state.busy && rt.state.gateway.is_none());
    tap(&mut rt, "cancel-pair")?;
    assert!(rt.state.invitation.is_none());
    rt.update(|s, tx| {
        s.page = Page::Projects;
        s.scan(&url, tx);
    });
    assert!(rt.state.invitation.is_none());
    Ok(())
}

#[test]
fn qr_failed_first_read_keeps_both_routes_and_the_redeemed_grant() -> Result<()> {
    let url = format!(
        "pbraincode://pair#1~view~{}~{}~https://desk.local~https://remote.test",
        "0".repeat(32),
        "a".repeat(64)
    );
    let mut paired = link::Link::parse(&url, false)?;
    let session = "b".repeat(64);
    paired.accept(link::Grant {
        claim: paired.claim(),
        key: session.clone(),
    })?;
    let mut state = State::initial();
    state.gateway = Some(Gateway::Paired(paired));
    state.failed(&anyhow::anyhow!("Network changed"));
    let mut rt = Runtime::new(state, view::screen, (393., 852.), Env::new(true, 3.));
    rt.update(|s, tx| s.scan(&url, tx));
    rt.frame(0.);
    assert!(rt.find("retry-workspace").is_some() && rt.find("disconnect").is_some());
    assert!(rt.find("key").is_none() && rt.state.invitation.is_none());
    let Some(Gateway::Paired(link)) = &rt.state.gateway else {
        anyhow::bail!("Lost the paired session")
    };
    assert_eq!(link.secret, session);
    assert_eq!(link.local, "https://desk.local");
    assert_eq!(link.fallback.as_deref(), Some("https://remote.test"));
    Ok(())
}
