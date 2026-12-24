use super::{T3Link, both_ways, last_round, link, link_t3, t3_link, unlink_t3};
use anyhow::Result;
use omarchycode::Store;
use std::{fs, os::unix::fs::PermissionsExt};

fn kept() -> link::Link {
    link::Link {
        environment: "here".into(),
        client: "app".into(),
        token: "secret".into(),
        used: 5,
        ended: false,
    }
}

#[test]
fn a_code_is_found_in_whatever_was_copied() -> Result<()> {
    for typed in [
        " HU7ZPRCYVDD4 ",
        "http://127.0.0.1:3773/pair#token=HU7ZPRCYVDD4",
        "http://192.168.1.4:3773/pair?token=HU7ZPRCYVDD4",
        "https://app.example/pair?host=https%3A%2F%2Fbox.example#token=HU7ZPRCYVDD4",
        "t3code://pair?pairingUrl=http%3A%2F%2F127.0.0.1%3A3773%2Fpair%23token%3DHU7ZPRCYVDD4",
    ] {
        assert_eq!(link::code(typed)?, "HU7ZPRCYVDD4", "{typed}");
    }
    for typed in ["", "two words", "http://127.0.0.1:3773/pair"] {
        assert!(link::code(typed).is_err(), "{typed}");
    }
    Ok(())
}

#[test]
fn the_link_is_the_owners_alone_and_says_when_it_ended() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    assert_eq!(t3_link(&store), T3Link::None);
    kept().save(&store)?;
    let path = dir.path().join("devices/t3-code.json");
    assert_eq!(fs::metadata(&path)?.permissions().mode() & 0o777, 0o600);
    assert_eq!(t3_link(&store), T3Link::Linked);
    kept().used(&store)?;
    assert!(link::Link::load(&store)?.is_some_and(|l| l.used > 5));
    kept().ended(&store)?;
    assert_eq!(t3_link(&store), T3Link::Ended);

    // An old look does not touch a link that was made since.
    let mut next = kept();
    next.token = "newer".into();
    next.save(&store)?;
    kept().ended(&store)?;
    assert_eq!(t3_link(&store), T3Link::Linked);
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644))?;
    assert_eq!(t3_link(&store), T3Link::Ended, "others could read it");
    unlink_t3(&store, dir.path())?;
    assert_eq!(t3_link(&store), T3Link::None);
    Ok(())
}

#[test]
fn a_closed_t3_code_only_makes_it_wait() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path().join("app"))?;
    let error = link_t3(&store, dir.path(), "HU7ZPRCYVDD4").err();
    assert_eq!(
        error.map(|e| e.to_string()).as_deref(),
        Some("Open T3 Code first, then link.")
    );
    kept().save(&store)?;
    let round = both_ways(&store, dir.path(), false)?;
    assert_eq!((round.link, round.problem), (T3Link::Linked, None));
    let within = std::time::Duration::from_secs(1);
    assert_eq!(
        last_round(&store, dir.path().into(), within),
        None,
        "nothing waits"
    );
    Ok(())
}
