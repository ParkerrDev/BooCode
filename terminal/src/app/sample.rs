//! Invented threads on the real screen, without a store. For looking at it.
use super::{ground::Ground, keys::TWICE, term, view::View};
use crate::{
    act::{Act, Over},
    draw::Look,
    model::{Entry, Focus, Page, Screen, State},
    over::{self, Row, Sheet},
    rail, samples,
};
use anyhow::{Result, bail};
use crossterm::{
    event::{Event, KeyCode, KeyEventKind, KeyModifiers, MouseEventKind},
    terminal,
};
use omarchycode::Reach;
use std::{
    io::{self, Write},
    sync::mpsc::{RecvTimeoutError, sync_channel},
    time::{Duration, Instant},
};

/// The view of one of the samples.
pub fn view(name: &str, look: Look) -> Result<View> {
    let mut view = View::new(look);
    view.screen = samples::screen();
    match name {
        "" | "all" => {}
        "empty" => view.screen = empty(),
        "asking" => view.screen.panes = vec![samples::asking()],
        "many" => view.screen = samples::many(300),
        "panes" => view.screen.panes.push(samples::asking()),
        "usage" => view.screen.page = Page::Usage,
        "changes" => view.screen.page = Page::Changes,
        other => bail!("There is no sample named {other}"),
    }
    view.usage = samples::usage();
    view.changes = samples::changes();
    Ok(view)
}

/// A new thread, which always has a pane.
fn empty() -> Screen {
    let mut screen = samples::empty();
    let mut pane = samples::pane();
    pane.entries.clear();
    pane.queue.clear();
    pane.started = None;
    pane.older = false;
    pane.context = None;
    pane.card.state = State::Idle;
    "New thread".clone_into(&mut pane.card.title);
    screen.panes.push(pane);
    screen.focus = Focus::Write;
    screen
}

fn sheet(view: &View, over: &Over) -> Option<Sheet> {
    let screen = &view.screen;
    let pane = screen.panes.get(screen.active)?;
    let row = |name: &str, on: bool| Row::new(name, Act::Say(format!("{name} chosen"))).on(on);
    Some(match over {
        Over::Palette => {
            let mut commands = over::commands(Some(pane.thread), pane.key);
            for row in &mut commands {
                "Commands".clone_into(&mut row.group);
            }
            let threads = screen.rail.cards.iter().map(|c| {
                let act = Act::Open {
                    thread: c.id,
                    beside: false,
                };
                Row::new(&c.title, act)
                    .detail(&c.project)
                    .hint(&c.time)
                    .group("Threads")
            });
            Sheet::new(over.clone(), threads.chain(commands).collect())
        }
        Over::Models => {
            let names = ["Claude Opus 5.6", "Claude Sonnet 5.6", "Claude Haiku 5.5"];
            let rows = names.map(|n| row(n, n == pane.model).group("Claude"));
            Sheet::new(over.clone(), rows.into())
        }
        Over::Efforts => {
            let rows = ["Low", "Medium", "High"].map(|n| row(n, n == "High"));
            Sheet::new(over.clone(), rows.into())
        }
        Over::Access => over::access(Reach::Computer),
        Over::Queue => over::queue(&pane.queue, &pane.doubts),
        Over::Rename { thread } => over::rename(*thread, &pane.card.title),
        Over::Snooze { thread } => over::snooze(*thread, super::clock::unix(), 0),
        Over::Menu { thread, .. } => {
            let card = screen.rail.cards.iter().find(|c| c.id == *thread)?;
            over::menu(card, None).from(view.mouse.at)
        }
        Over::Files | Over::Skills | Over::Commands => {
            let rows =
                ["README.md", "src", "tests"].map(|n| Row::new(n, Act::Put(format!("@{n} "))));
            Sheet::new(over.clone(), rows.into())
        }
        _ => return None,
    })
}

/// What needs a store is only said.
fn act(view: &mut View, act: Act) {
    match act {
        Act::Over(over) => match sheet(view, &over) {
            Some(sheet) => view.sheet = Some(sheet),
            None => view.say("Not in a sample"),
        },
        Act::Page(page) => view.screen.page = page,
        Act::Open { thread, .. } => {
            view.sheet = None;
            let found = view
                .screen
                .rail
                .cards
                .iter()
                .find(|c| c.id == thread)
                .cloned();
            let active = view.screen.active;
            if let Some((card, pane)) = found.zip(view.screen.panes.get_mut(active)) {
                pane.thread = card.id;
                pane.card = card;
            }
        }
        Act::Send { .. } => {
            let active = view.screen.active;
            if let Some(pane) = view.screen.panes.get_mut(active) {
                let (body, files) = crate::write::take(pane);
                let id = i64::try_from(pane.entries.len()).unwrap_or_default();
                let id = id.saturating_add(10_000);
                pane.entries.push(Entry::Said { id, body, files });
            }
        }
        Act::Permission { .. } | Act::Trust | Act::Stop => {
            for pane in &mut view.screen.panes {
                pane.ask = None;
                pane.started = None;
            }
        }
        Act::Redraw => {}
        _ => {
            view.sheet = None;
            view.say("Not in a sample");
        }
    }
}

fn paste(view: &mut View, text: &str) -> Option<Act> {
    if let Some(sheet) = &mut view.sheet {
        return over::paste(sheet, text);
    }
    if rail::typing(&view.screen.rail) {
        return rail::paste(&mut view.screen.rail, text);
    }
    let pane = view.screen.panes.get_mut(view.screen.active)?;
    crate::write::paste(pane, text)
}

pub fn run(name: &str) -> Result<()> {
    let theme = omarchycode::palette("system");
    let mut view = view(name, Look::new(theme))?;
    let (tx, rx) = sync_channel(256);
    let term = term::Term::enter()?;
    view.look = Ground::ask(&tx).look(theme);
    term::heed(tx.clone())?;
    term::listen(tx);
    let mut before = None;
    let mut quit: Option<Instant> = None;
    loop {
        view.resize(terminal::size()?);
        let canvas = view.draw().clone();
        let mut out = io::stdout().lock();
        canvas.flush(before.as_ref(), &mut out)?;
        out.flush()?;
        before = Some(canvas);
        let event = match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(super::Event::Input(event)) => event?,
            Ok(_) | Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {
                view.screen.beat = view.screen.beat.wrapping_add(1);
                continue;
            }
        };
        let done = match event {
            Event::Key(key) if key.kind != KeyEventKind::Release => {
                view.notice.clear();
                let ctrl_c =
                    key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL);
                if ctrl_c && quit.is_some_and(|at| at.elapsed() < TWICE) {
                    break;
                }
                quit = ctrl_c.then(Instant::now);
                view.route(key)
            }
            Event::Mouse(mouse) if mouse.kind == MouseEventKind::Moved => {
                view.moved((mouse.column, mouse.row));
                None
            }
            Event::Mouse(mouse) => view.pointer(mouse),
            Event::Paste(text) => paste(&mut view, &text),
            _ => None,
        };
        if done == Some(Act::Quit) {
            break;
        }
        if let Some(rest) = done.and_then(|done| view.act(done)) {
            act(&mut view, rest);
        }
    }
    drop(term);
    Ok(())
}
