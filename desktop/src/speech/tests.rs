use super::*;
use crate::{
    check::{click, open},
    minimap::tests::fixture,
    tests::pump_until,
};
use anyhow::Result;
use rune::Runtime;
use std::{fs, os::unix::fs::PermissionsExt, path::Path, process::Command};
use tempfile::TempDir;

const REPLY: &str = "Read the **second sentence** first.\n\n```rust\nnever_speak_me();\n```\n\nThen [read the link](https://example.org/private).";

#[test]
fn script_maps_formatted_text_skips_fences_and_ignores_instructions() -> Result<()> {
    let offset = REPLY.find("second").context("offset")?;
    let parts = script::script(REPLY, offset, true)?;
    assert_eq!(parts.len(), 2);
    let first = parts.first().context("first passage")?;
    assert_eq!(first.text, "second sentence first.");
    assert_eq!(first.span.start, offset);
    assert_eq!(
        parts.last().context("last passage")?.text,
        "Then read the link."
    );
    let all = script::script(REPLY, 0, false)?;
    assert!(all.iter().any(|p| p.text.contains("never_speak_me")));
    let text = "mañana [[rate 255]] 🗣";
    let sample = script::script(text, 0, true)?;
    assert!(!sample.first().context("directives")?.text.contains("[["));
    assert!(script::script(text, 3, true).is_err());
    assert!(script::script("```\na\n```", 0, true).is_err());
    Ok(())
}

fn voice(dir: &Path) -> Result<Voice> {
    let file = dir.join("listener");
    fs::write(
        &file,
        r"#!/usr/bin/python3
import os, pathlib, sys, time, wave
root=pathlib.Path(__file__).parent
mode,audio=sys.argv[1:]
if mode=='prepare':
    source=sys.stdin.read()
    if 'unavailable' in source:
        sys.exit(1)
    (root/(pathlib.Path(audio).stem+'.input')).write_text(source)
    with wave.open(audio,'wb') as wav:
        wav.setparams((1,2,22050,0,'NONE',''))
        wav.writeframes(bytes(5000))
else:
    (root/'playing').write_text(audio)
    (root/'pid').write_text(str(os.getpid()))
    time.sleep(30)
",
    )?;
    fs::set_permissions(&file, fs::Permissions::from_mode(0o700))?;
    Ok(Voice {
        id: "test".into(),
        label: "Silent".into(),
        detail: "Fixture".into(),
        source: voice::Source::Test(file),
    })
}

fn session(dir: &TempDir) -> Result<Runtime<Studio>> {
    drop(fixture(dir, 1, 2)?);
    let store = omarchycode::Store::at(dir.path())?;
    store.edit(4, REPLY)?;
    let mut rt = open(dir, (1420., 900.))?;
    let mock = voice(dir.path())?;
    rt.update(move |s, _| {
        s.setup(Arc::new(|| {}));
        s.speech.voices(Ok(vec![mock]));
        s.speech.prefs.voice = Some("test".into());
    });
    pump_until(&mut rt, |s| s.pending.read == crate::RequestState::Idle)?;
    rt.rest();
    rt.frame(0.);
    Ok(rt)
}

fn player_paused(path: &Path) -> Option<bool> {
    let pid = fs::read_to_string(path.join("pid"))
        .ok()?
        .parse::<u32>()
        .ok()?;
    let output = Command::new("ps")
        .args(["-o", "state=", "-p", &pid.to_string()])
        .output()
        .ok()?;
    let state = String::from_utf8(output.stdout).ok()?;
    state.trim().chars().next().map(|c| c == 'T')
}

fn start_player(rt: &mut Runtime<Studio>, path: &Path) -> Result<String> {
    for _ in 0..6 {
        rt.frame(0.04);
    }
    let (read, _) = rt.find("listen-4").context("voice button")?;
    let (reply, _) = rt.find("reply-4").context("quote button")?;
    assert!(
        read - reply >= 28.,
        "voice and quote buttons overlap: {read} and {reply}"
    );
    click(rt, "listen-4")?;
    pump_until(rt, |s| {
        s.speech.current.as_ref().is_some_and(|p| !p.loading) && player_paused(path) == Some(false)
    })?;
    let audio = fs::read_to_string(path.join("playing"))?;
    let parent = Path::new(&audio).parent().context("temporary folder")?;
    assert_eq!(fs::metadata(parent)?.permissions().mode() & 0o077, 0);
    Ok(audio)
}

#[test]
fn play_pause_retarget_speed_and_stop_release_private_audio() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path();
    let mut rt = session(&dir)?;
    rt.paste("Keep my draft");
    let audio = start_player(&mut rt, path)?;
    assert_eq!(
        fs::read_to_string(path.join("0.input"))?.trim(),
        "Read the second sentence first."
    );
    click(&mut rt, "read-pause")?;
    pump_until(&mut rt, |_| player_paused(path) == Some(true))?;
    click(&mut rt, "read-speed")?;
    pump_until(&mut rt, |_| !Path::new(&audio).exists())?;
    assert_eq!(rt.state.speech.prefs.rate, Rate::Faster);
    assert!(rt.state.speech.current.as_ref().is_some_and(|p| p.paused));
    click(&mut rt, "read-forward")?;
    click(&mut rt, "read-pause")?;
    pump_until(&mut rt, |s| {
        s.speech
            .current
            .as_ref()
            .is_some_and(|p| p.at == 1 && !p.loading)
            && player_paused(path) == Some(false)
    })?;
    assert_eq!(
        fs::read_to_string(path.join("1.input"))?.trim(),
        "Then read the link."
    );
    click(&mut rt, "listen-2")?;
    pump_until(&mut rt, |s| {
        s.speech.current.as_ref().is_some_and(|p| !p.loading)
            && fs::read_to_string(path.join("playing"))
                .is_ok_and(|p| p.ends_with("0.wav") && p != audio)
    })?;
    let final_file = fs::read_to_string(path.join("playing"))?;
    click(&mut rt, "read-stop")?;
    pump_until(&mut rt, |s| {
        s.speech.current.is_none() && !Path::new(&final_file).exists()
    })?;
    assert_eq!(rt.state.active.draft.text, "Keep my draft");
    assert!(rt.state.jobs.is_empty());
    Ok(())
}

#[test]
fn read_from_selection_returns_to_source_across_panes() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = session(&dir)?;
    let [x, y, _, _] = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("response-4"))
        .context("body")?
        .rect;
    rt.pointer_down(x + 65., y + 10.);
    rt.pointer_move(x + 135., y + 10.);
    rt.frame(0.04);
    rt.pointer_up(x + 135., y + 10.);
    for _ in 0..6 {
        rt.frame(0.04);
    }
    let selected = rt.selected_text().context("selection")?;
    click(&mut rt, "read-here")?;
    pump_until(&mut rt, |s| {
        s.speech.current.as_ref().is_some_and(|p| !p.loading)
    })?;
    let first = fs::read_to_string(dir.path().join("0.input"))?;
    assert!(
        first.starts_with(&selected) && !first.starts_with("Read"),
        "{first:?} from {selected:?}"
    );
    assert!(rt.state.active.quotes.is_empty());
    click(&mut rt, "split")?;
    assert_eq!(rt.state.active.number, 2);
    click(&mut rt, "read-jump")?;
    assert_eq!(rt.state.active.number, 1);
    click(&mut rt, "listen-4")?;
    assert!(rt.state.speech.current.is_none());
    Ok(())
}

#[test]
fn local_voice_settings_remain_off_until_chosen_and_survive_restart() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = fixture(&dir, 1, 1)?;
    assert!(rt.find("listen-2").is_none());
    let mock = voice(dir.path())?;
    rt.update(move |s, _| s.speech.voices(Ok(vec![mock])));
    click(&mut rt, "settings")?;
    click(&mut rt, "category-voice")?;
    click(&mut rt, "voice-0")?;
    click(&mut rt, "voice-rate-150")?;
    click(&mut rt, "voice-code")?;
    click(&mut rt, "voice-background")?;
    drop(rt);
    let mut rt = open(&dir, (1420., 900.))?;
    assert_eq!(rt.state.speech.prefs.voice.as_deref(), Some("test"));
    assert_eq!(rt.state.speech.prefs.rate, Rate::Fastest);
    assert!(rt.state.speech.prefs.include_code && rt.state.speech.prefs.pause_away);
    assert!(rt.find("listen-2").is_some());
    click(&mut rt, "listen-2")?;
    assert!(
        rt.state
            .note
            .as_deref()
            .is_some_and(|e| e.contains("Select an installed voice"))
    );
    assert!(rt.state.speech.current.is_none());
    Ok(())
}

#[test]
fn pause_on_switch_allows_resume_and_replacing_source_stops_playback() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = session(&dir)?;
    rt.state.speech.prefs.pause_away = true;
    let audio = start_player(&mut rt, dir.path())?;
    click(&mut rt, "split")?;
    pump_until(&mut rt, |_| player_paused(dir.path()) == Some(true))?;
    click(&mut rt, "read-pause")?;
    pump_until(&mut rt, |_| player_paused(dir.path()) == Some(false))?;
    assert_eq!(rt.state.active.number, 2);
    let store = omarchycode::Store::at(dir.path())?;
    store.edit(4, "unavailable")?;
    rt.update(|s, _| s.refresh());
    pump_until(&mut rt, |s| {
        s.speech.current.is_none() && !Path::new(&audio).exists()
    })?;
    assert!(
        rt.state
            .note
            .as_deref()
            .is_some_and(|n| n.contains("reply changed"))
    );
    click(&mut rt, "listen-4")?;
    pump_until(&mut rt, |s| s.speech.error.is_some())?;
    assert!(rt.state.speech.current.is_none());
    assert!(rt.state.jobs.is_empty());
    Ok(())
}
