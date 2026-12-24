use super::{Ask, Browser, Button, Event, Look, Mods, Shared, State, Tab, is_site, key_code};
use anyhow::{Context, Result};
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    net::TcpListener,
    sync::mpsc::{Receiver, channel, sync_channel},
    time::{Duration, Instant},
};

fn shared() -> (Shared, Receiver<Vec<u8>>) {
    let (out, lines) = sync_channel(64);
    let tab = Tab {
        session: "S1".into(),
        ..Tab::default()
    };
    let state = State {
        tabs: [(1, tab)].into(),
        ..State::default()
    };
    let state = state.into();
    (Shared { out, state }, lines)
}

fn said(lines: &Receiver<Vec<u8>>) -> Result<Value> {
    let line = lines.try_recv()?;
    let text = line.strip_suffix(&[0]).context("ends with a zero")?;
    Ok(serde_json::from_slice(text)?)
}

fn at(message: &Value, path: &str) -> Value {
    message.pointer(path).cloned().unwrap_or_default()
}

#[test]
fn a_picture_is_answered_and_the_same_one_is_not_shown_twice() -> Result<()> {
    let (web, lines) = shared();
    let picture = json!({"method": "Page.screencastFrame", "sessionId": "S1",
        "params": {"sessionId": 7, "data": "aGVsbG8="}});
    let first = web.receive(&picture);
    assert_eq!(first, Some(Event::Frame(1, b"hello".to_vec())));
    assert_eq!(web.receive(&picture), None);
    for _ in 0..2 {
        let answer = said(&lines)?;
        assert_eq!(at(&answer, "/method"), "Page.screencastFrameAck");
        assert_eq!(at(&answer, "/params/sessionId"), 7);
        assert_eq!(at(&answer, "/sessionId"), "S1");
    }
    Ok(())
}

#[test]
fn a_new_window_is_closed_and_its_address_handed_over() -> Result<()> {
    let (web, lines) = shared();
    let info = |url: &str| json!({"targetId": "T9", "openerId": "T1", "url": url});
    let made = json!({"method": "Target.targetCreated", "params": {"targetInfo": info("")}});
    assert_eq!(web.receive(&made), None);
    let url = "https://example.com/a";
    let named = json!({"method": "Target.targetInfoChanged", "params": {"targetInfo": info(url)}});
    assert_eq!(web.receive(&named), Some(Event::Outside(url.into())));
    let close = said(&lines)?;
    assert_eq!(at(&close, "/method"), "Target.closeTarget");
    assert_eq!(at(&close, "/params/targetId"), "T9");
    // The page itself changes its address too, and stays open.
    assert_eq!(web.receive(&named), None);
    Ok(())
}

#[test]
fn what_is_said_early_waits_for_the_page() -> Result<()> {
    let (web, lines) = shared();
    web.state().tabs.insert(2, Tab::default());
    web.tell(2, "Page.enable", json!({}));
    assert!(lines.try_recv().is_err());
    web.state().asks.insert(5, Ask::Session(2));
    web.receive(&json!({"id": 5, "result": {"sessionId": "S2"}}));
    assert_eq!(at(&said(&lines)?, "/sessionId"), "S2");
    Ok(())
}

#[test]
fn only_web_addresses_open_and_keys_type_what_they_say() {
    assert!(is_site("https://slopalytics.com/"));
    assert!(!is_site("file:///etc/passwd"));
    assert!(!is_site("javascript:alert(1)"));
    assert_eq!(key_code("a"), (65, Some("a")));
    assert_eq!(key_code("Enter"), (13, Some("\r")));
    assert_eq!(key_code("ArrowUp"), (38, None));
    assert_eq!(key_code("é"), (0, Some("é")));
}

const PAGE: &str = "<!doctype html><title>t</title><body style='margin:0;background:#fff'>\
<a style='display:block;height:80px;cursor:pointer' onclick=\"location.hash='hit'\">go</a>\
<input id=i style='position:absolute;top:100px;left:0;width:200px;height:30px'>\
<script>i.oninput=()=>{if(i.value==='hey')location.hash='typed'}</script>";

/// Serves the page above until the test is over.
fn serve() -> Result<String> {
    let server = TcpListener::bind("127.0.0.1:0")?;
    let url = format!("http://{}/", server.local_addr()?);
    std::thread::spawn(move || {
        for stream in server.incoming().take(16) {
            let Ok(mut stream) = stream else { break };
            let mut asked = [0; 2048];
            if !matches!(stream.read(&mut asked), Ok(n) if n > 0) {
                continue;
            }
            let head = "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nConnection: close\r\n";
            write!(stream, "{head}Content-Length: {}\r\n\r\n{PAGE}", PAGE.len()).ok();
        }
    });
    Ok(url)
}

fn wait(events: &Receiver<Event>, what: impl Fn(&Event) -> bool) -> Result<()> {
    let start = Instant::now();
    let left = || Duration::from_secs(20).saturating_sub(start.elapsed());
    while let Ok(event) = events.recv_timeout(left()) {
        if what(&event) {
            return Ok(());
        }
    }
    anyhow::bail!("the page did not answer")
}

#[test]
fn a_page_is_drawn_clicked_and_typed_into() -> Result<()> {
    if super::program().is_none() {
        return Ok(());
    }
    let dir = tempfile::tempdir()?;
    let url = serve()?;
    let (tell, events) = channel();
    let web = Browser::start(dir.path(), 1.5, move |e| {
        tell.send(e).ok();
    })?;
    let look = Look {
        width: 400,
        height: 300,
        dark: false,
    };
    web.open(0, &url, look)?;
    wait(
        &events,
        |e| matches!(e, Event::Frame(0, b) if b.starts_with(&[0xff, 0xd8])),
    )?;
    wait(&events, |e| *e == Event::Loading(0, false))?;
    let click = |at| {
        web.press(0, at, (Button::Down, 1), Mods::default());
        web.press(0, at, (Button::Up, 1), Mods::default());
    };
    click((40., 40.));
    wait(
        &events,
        |e| matches!(e, Event::Address(0, u) if u.ends_with("#hit")),
    )?;
    web.shape(0, (40., 40.));
    wait(&events, |e| *e == Event::Pointer("pointer".into()))?;
    click((40., 115.));
    for letter in ["h", "e", "y"] {
        web.key(0, letter, Mods::default());
    }
    wait(
        &events,
        |e| matches!(e, Event::Address(0, u) if u.ends_with("#typed")),
    )?;
    let ctrl = Mods {
        ctrl: true,
        ..Mods::default()
    };
    web.key(0, "a", ctrl);
    web.copy(0);
    wait(&events, |e| *e == Event::Copied("hey".into()))?;
    drop(web);
    assert!(dir.path().join("web-0").is_dir());
    Ok(())
}
