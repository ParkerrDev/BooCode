//! What is on the screen at any size.
use super::*;
use crate::{draw::Canvas, model::Entry};

#[test]
fn a_small_window_can_be_used_and_a_smaller_one_says_so() -> Result<()> {
    let dir = folder()?;
    let mut rig = Rig::open(dir.path(), "")?;
    rig.app.input(Input::Resize(40, 12))?;
    rig.write("hello")?;
    rig.sees("finished hello")?;
    rig.idle()?;
    for act in [
        Act::Over(Over::Palette),
        Act::Over(Over::Models),
        Act::Over(Over::Keys),
        Act::ToggleRail,
        Act::Focus(Focus::Write),
        Act::ToggleAside,
        Act::Focus(Focus::Write),
        Act::Page(Page::Usage),
        Act::Page(Page::Changes),
        Act::Page(Page::Threads),
    ] {
        rig.app.act(act)?;
        rig.turn();
        assert_eq!(rig.text().lines().count(), 12);
        rig.app.view.sheet = None;
    }
    rig.app.input(Input::Resize(30, 8))?;
    assert!(rig.text().contains("larger"), "{}", rig.text());
    rig.letters("lost")?;
    assert_eq!(rig.draft(), "", "nobody can read it");
    rig.app.input(Input::Resize(100, 30))?;
    rig.sees("finished hello")?;
    rig.quit()
}

#[test]
fn a_storm_of_sizes_keeps_every_frame_whole() -> Result<()> {
    let dir = folder()?;
    let mut rig = Rig::open(dir.path(), "")?;
    for _ in 0..3 {
        rig.app.create(None, true)?;
    }
    rig.letters("a draft that is long enough to wrap in a narrow box")?;
    let start = Instant::now();
    let mut before: Option<Canvas> = None;
    let mut bytes = Vec::new();
    for n in 0..1_500_u16 {
        let size = ((n.wrapping_mul(37)) % 260, (n.wrapping_mul(23)) % 90);
        rig.app.input(Input::Resize(size.0, size.1))?;
        rig.app.refresh_tails();
        let canvas = rig.app.view.draw();
        assert_eq!((canvas.area.w, canvas.area.h), size);
        let same = before.as_ref().filter(|b| b.area == canvas.area);
        bytes.clear();
        canvas.flush(same, &mut bytes)?;
        before = Some(canvas.clone());
    }
    assert!(
        start.elapsed() < Duration::from_secs(60),
        "{:?}",
        start.elapsed()
    );
    assert_eq!(rig.app.view.screen.panes.len(), 4);
    assert!(rig.draft().starts_with("a draft"));
    rig.quit()
}

#[test]
fn nothing_is_written_or_drawn_while_nothing_happens() -> Result<()> {
    let dir = folder()?;
    let mut rig = Rig::open(dir.path(), "")?;
    rig.write("hello")?;
    rig.idle()?;
    for _ in 0..60 {
        rig.turn();
    }
    let wait = rig.app.wait();
    assert!(wait > Duration::from_secs(20), "it sleeps, not {wait:?}");
    let changed = |dir: &Path| -> Result<Vec<_>> {
        let files = std::fs::read_dir(dir)?.flatten();
        let mut all: Vec<_> = files
            // Readers of the database touch this one.
            .filter(|f| !f.path().to_string_lossy().ends_with("-shm"))
            .filter_map(|f| Some((f.path(), f.metadata().ok()?.modified().ok()?)))
            .collect();
        all.sort();
        Ok(all)
    };
    let before = changed(dir.path())?;
    for _ in 0..50 {
        assert!(!rig.app.tick(), "nothing to draw");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(before, changed(dir.path())?);
    rig.quit()
}

fn find(rig: &mut Rig, words: &str) -> Result<(u16, u16)> {
    let text = rig.text();
    let mut lines = text.lines().enumerate();
    let found = lines.find_map(|(y, line)| Some((line.find(words)?, y, line)));
    let (at, y, line) = found.with_context(|| format!("No {words} in\n{text}"))?;
    let x = crate::draw::columns(line.get(..at).unwrap_or_default());
    Ok((x, u16::try_from(y)?))
}

#[test]
fn the_pointer_lights_what_it_rests_on_and_nothing_twice() -> Result<()> {
    let dir = folder()?;
    let mut rig = Rig::open(dir.path(), "")?;
    rig.write("hello")?;
    rig.sees("finished hello")?;
    rig.idle()?;
    rig.sees("finished hello")?;
    assert!(!rig.text().contains("quote"));
    let at = find(&mut rig, "finished hello")?;
    assert!(rig.app.view.moved(at), "a message is under it now");
    assert!(rig.text().contains("quote"), "{}", rig.text());
    assert!(
        !rig.app.view.moved((at.0.saturating_add(1), at.1)),
        "the same one"
    );
    // The button lights up, and works.
    let copy = find(&mut rig, "copy")?;
    assert!(rig.app.view.moved(copy));
    rig.text();
    assert!(!rig.app.view.moved((copy.0.saturating_add(1), copy.1)));
    rig.mouse(
        MouseEventKind::Down(crossterm::event::MouseButton::Left),
        copy,
    )?;
    rig.text();
    rig.mouse(
        MouseEventKind::Up(crossterm::event::MouseButton::Left),
        copy,
    )?;
    let copied = rig.app.clipboard.take().context("Nothing copied")?;
    assert_eq!(copied.trim(), "finished hello");
    // Out of the conversation they go away again.
    assert!(rig.app.view.moved((0, 0)));
    assert!(!rig.text().contains("quote"));
    rig.quit()
}

/// Pictures of the whole screen, with `BOO_SHOTS`.
#[test]
fn the_box_and_the_words_share_their_edges() -> Result<()> {
    let sizes = [(160, 45), (100, 30), (72, 24), (40, 12)];
    for name in [
        "all", "empty", "asking", "many", "panes", "usage", "changes",
    ] {
        for (w, h) in sizes {
            let mut view = super::super::sample::view(name, crate::shots::look("dark"))?;
            view.resize((w, h));
            let canvas = view.draw().clone();
            let left = view.boxes.first().map(|(_, area)| area.column().x);
            crate::shots::save(&canvas, &format!("screen-{name}-{w}"));
            let text = canvas.text();
            let at = |words: &str| {
                let line = text.lines().rfind(|l| l.contains(words))?;
                let from = line.get(..line.find(words)?)?;
                Some(crate::draw::columns(from))
            };
            if name == "all" {
                let tools = left.map(|x| x.saturating_add(2));
                assert_eq!(tools, at(crate::draw::Icon::Attach.words()), "{text}");
                assert_eq!(left, at("⠴  Working"), "{text}");
            }
        }
    }
    Ok(())
}

#[test]
fn the_cursor_is_where_the_person_writes() -> Result<()> {
    let dir = folder()?;
    let mut rig = Rig::open(dir.path(), "")?;
    let frame = |rig: &mut Rig| {
        rig.app.refresh_tails();
        rig.app.view.draw().clone()
    };
    let flushed = |new: &Canvas, old: Option<&Canvas>| -> Result<String> {
        let mut out = Vec::new();
        new.flush(old, &mut out)?;
        Ok(String::from_utf8(out)?)
    };
    rig.letters("ab")?;
    let one = frame(&mut rig);
    let (x, y) = one.cursor.context("No cursor")?;
    let place = |x: u16| {
        format!(
            "\x1b[{};{}H\x1b[?25h",
            y.saturating_add(1),
            x.saturating_add(1)
        )
    };
    assert!(flushed(&one, None)?.contains(&place(x)));
    assert_eq!(flushed(&one, Some(&one))?, "");
    rig.press(KeyCode::Left, NONE)?;
    let two = frame(&mut rig);
    // It only moves, and is written all the same.
    assert_eq!(flushed(&two, Some(&one))?, place(x.saturating_sub(1)));
    rig.app.act(Act::Over(Over::Keys))?;
    rig.app.view.sheet = None;
    rig.app.act(Act::Page(Page::Usage))?;
    let page = frame(&mut rig);
    assert!(page.cursor.is_none());
    assert!(flushed(&page, Some(&two))?.contains("\x1b[?25l"));
    rig.quit()
}

#[test]
fn a_bar_of_the_usage_can_be_marked() -> Result<()> {
    let dir = folder()?;
    let mut rig = Rig::open(dir.path(), "")?;
    rig.app.act(Act::Page(Page::Usage))?;
    rig.until("the usage", |app| app.view.usage.days > 0 && app.board.read)?;
    rig.app.view.usage = crate::samples::usage();
    let last = rig.app.view.usage.periods.len().saturating_sub(1);
    rig.app.act(Act::Period(last))?;
    assert_eq!(rig.app.view.usage.at, Some(0));
    rig.app.act(Act::Period(last))?;
    assert_eq!(rig.app.view.usage.at, None);
    let canvas = rig.app.view.draw();
    let bars = (0..canvas.area.h)
        .any(|y| (0..canvas.area.w).any(|x| matches!(canvas.hit(x, y), Some(Act::Period(_)))));
    assert!(bars);
    rig.quit()
}

#[test]
fn a_paste_goes_to_the_title_that_is_being_changed() -> Result<()> {
    let dir = folder()?;
    let mut rig = Rig::open(dir.path(), "")?;
    rig.write("hello")?;
    rig.idle()?;
    rig.sees("hello")?;
    rig.press(KeyCode::Left, ALT)?;
    rig.press(KeyCode::F(2), NONE)?;
    if crate::rail::typing(&rig.app.view.screen.rail) {
        rig.app.input(Input::Paste("pasted".into()))?;
        assert_eq!(rig.draft(), "");
    } else {
        assert!(rig.app.view.sheet.is_some(), "a title is changed somewhere");
        rig.app.view.sheet = None;
    }
    rig.quit()
}

#[test]
fn the_wheel_stops_at_both_ends_of_the_list() -> Result<()> {
    let dir = folder()?;
    let mut rig = Rig::open(dir.path(), "")?;
    rig.app.view.screen = crate::samples::many(300);
    rig.app.view.settle();
    rig.app.view.draw();
    for _ in 0..2_000 {
        rig.app.view.pointer(MouseEvent {
            kind: MouseEventKind::ScrollDown,
            column: 3,
            row: 10,
            modifiers: NONE,
        });
    }
    let low = rig.app.view.screen.rail.top;
    assert!(low > 100 && low < 1_500, "{low}");
    Ok(())
}

#[test]
fn panes_zoom_sizes_and_focus_are_there_again() -> Result<()> {
    let dir = folder()?;
    let mut rig = Rig::open(dir.path(), "")?;
    rig.app.create(None, true)?;
    rig.app.create(None, true)?;
    rig.letters("in the third")?;
    rig.press(KeyCode::Right, CTRL | ALT)?;
    rig.press(KeyCode::Char('2'), ALT)?;
    rig.letters("in the second")?;
    rig.app.act(Act::Zoom)?;
    rig.quit()?;
    let mut rig = Rig::open(dir.path(), "")?;
    let screen = &rig.app.view.screen;
    assert_eq!(
        (screen.panes.len(), screen.active, screen.zoom),
        (3, 1, true)
    );
    assert_eq!(rig.app.view.wish.columns, 55);
    assert_eq!(rig.draft(), "in the second");
    rig.app.act(Act::NextPane)?;
    assert_eq!(rig.draft(), "in the third");
    rig.press(KeyCode::Char('w'), CTRL)?;
    assert_eq!(
        rig.draft(),
        "in the ",
        "ctrl+w is for words while there are some"
    );
    rig.press(KeyCode::Char('w'), ALT)?;
    assert_eq!(rig.app.slots.len(), 2);
    rig.quit()
}

#[test]
fn older_messages_come_when_scrolling_goes_on() -> Result<()> {
    let dir = folder()?;
    drop(Rig::open(dir.path(), "")?);
    let db = rusqlite::Connection::open(dir.path().join("state.db"))?;
    db.create_scalar_function(
        "reusable",
        1,
        rusqlite::functions::FunctionFlags::SQLITE_UTF8,
        |_| Ok(1),
    )?;
    for n in 0..600 {
        db.execute(
            "insert into messages(thread,role,body) values(1,'assistant',?)",
            [format!("entry {n:03}")],
        )?;
    }
    let mut rig = Rig::open(dir.path(), "")?;
    rig.sees("entry 599")?;
    let count = |app: &App| app.view.screen.panes.first().map_or(0, |p| p.entries.len());
    let first = count(&rig.app);
    for _ in 0..3 {
        rig.app.act(Act::Scroll(i32::MAX))?;
        rig.text();
    }
    rig.until("an older page", |app| count(app) > first)?;
    let pane = rig.app.view.screen.panes.first().context("pane")?;
    assert!(
        pane.entries
            .iter()
            .any(|e| matches!(e, Entry::Reply { .. }))
    );
    rig.app.act(Act::Latest)?;
    assert!(rig.text().contains("entry 599"));
    rig.quit()
}

#[test]
fn the_terminal_is_left_as_it_was_found() {
    let pairs = [
        "?1049", "?1000", "?1002", "?1003", "?1006", "?2004", "?1004",
    ];
    for mode in pairs {
        assert!(term::ENTER.contains(&format!("\x1b[{mode}h")), "{mode}");
        assert!(term::LEAVE.contains(&format!("\x1b[{mode}l")), "{mode}");
    }
    assert!(term::LEAVE.contains("\x1b[?25h"));
}
