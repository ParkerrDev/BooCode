//! The threads at the left. It follows the card the keys are on, or the open
//! thread, until the wheel moves it.
mod card;
pub mod foot;
mod rename;
mod rows;
#[cfg(test)]
mod tests;
mod top;

use crate::{
    act::{Act, Over},
    draw::{Area, Canvas, Icon, Ink, Look},
    model::{Card, Focus, Group, Rail, Screen, State},
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use rows::{Row, Stop, Tree};

/// What every line needs to be drawn.
struct Paint<'a> {
    rail: &'a Rail,
    look: &'a Look,
    beat: usize,
    tree: Tree,
    /// The open thread, and what the keys are on.
    open: Option<i64>,
    on: Option<Stop>,
    /// Cards have a border.
    boxed: bool,
}

impl Paint<'_> {
    fn agents_work(&self, card: &Card) -> bool {
        let at = self.rail.cards.iter().position(|c| c.id == card.id);
        let own = at.and_then(|at| self.tree.agents.get(&at));
        let mut own = own.into_iter().flatten();
        own.any(|a| {
            self.rail
                .cards
                .get(*a)
                .is_some_and(|c| c.state == State::Working)
        })
    }

    fn card(&self, at: usize) -> Option<&Card> {
        self.rail.cards.get(at)
    }
}

/// What a group is called. Chats and the list by time need no name.
fn name(rail: &Rail, group: Group) -> &str {
    let cards = rail.cards.iter().map(|c| c.project.as_str());
    let mut projects = rail.projects.iter().map(|(_, n)| n.as_str()).chain(cards);
    match group {
        Group::All | Group::Loose => "",
        Group::Project(_) => projects
            .find(|name| Group::project(name) == group)
            .unwrap_or_default(),
        Group::Bare => "Without threads",
        Group::Snoozed => "Snoozed",
        Group::Settled => "Settled",
    }
}

/// The number of the project with this name here, for a new thread in it.
fn project(rail: &Rail, group: Group) -> Option<i64> {
    let mut all = rail.projects.iter();
    all.find(|(_, name)| Group::project(name) == group)
        .map(|(id, _)| *id)
}

/// The keys are on the thread of this card itself.
fn holds(stop: Stop, card: Option<usize>) -> bool {
    matches!(stop, Stop::Card(at) if card == Some(at))
}

fn stop(rail: &Rail) -> Stop {
    rail.on.map_or(Stop::Card(rail.at), Stop::Name)
}

/// The title is being changed here, so every key belongs to `key`.
pub fn typing(rail: &Rail) -> bool {
    rail.rename.is_some()
}

/// Folds a group, or unfolds it.
pub fn turn(rail: &mut Rail, group: Group) {
    let before = rail.turned.len();
    rail.turned.retain(|g| *g != group);
    if rail.turned.len() == before {
        rail.turned.push(group);
    }
}

/// By time, or by project.
pub fn sort(rail: &mut Rail, recent: bool) {
    rail.recent = recent;
    (rail.top, rail.loose) = (0, false);
}

/// The wheel. Down is positive.
pub fn scroll(rail: &mut Rail, lines: i32) {
    let by = usize::try_from(lines.unsigned_abs()).unwrap_or_default();
    let room = usize::from(rail.high.get());
    let most = rows::rows(rail, room).len().saturating_sub(room);
    let top = if lines < 0 {
        rail.top.min(most).saturating_sub(by)
    } else {
        rail.top.saturating_add(by)
    };
    rail.top = top.min(most);
    rail.loose = true;
}

/// Text pasted into a title.
pub fn paste(rail: &mut Rail, words: &str) -> Option<Act> {
    let field = rail.rename.as_mut()?;
    rename::insert(&mut field.write, words);
    Some(Act::Redraw)
}

pub fn draw(canvas: &mut Canvas, area: Area, screen: &Screen, look: &Look) {
    let (body, edge) = area.left(area.w.saturating_sub(1));
    canvas.fill(area, look.ground);
    canvas.rule(edge, look.line);
    let rail = &screen.rail;
    let keys = screen.focus == Focus::Rail;
    let (_, rest) = body.top(top::draw(canvas, body, rail, look));
    let low = foot::height(&rail.meters, area.h).max(u16::from(keys));
    let (list, foot) = rest.top(rest.h.saturating_sub(low));
    foot::draw(canvas, foot, &rail.meters, look);
    if keys {
        let line = foot.line(low.saturating_sub(1));
        canvas.fill(line, look.ground);
        foot::hints(canvas, line, hints(rail), look);
    }
    let gap = u16::from(area.h >= 16 && low > 0);
    let list = list.top(list.h.saturating_sub(gap)).0;
    rail.high.set(list.h);
    if rail.cards.is_empty() && rail.projects.is_empty() {
        empty(canvas, list, look);
        return;
    }
    let open = screen.panes.get(screen.active).map(|p| p.thread);
    let paint = Paint {
        rail,
        look,
        beat: screen.beat,
        tree: rows::tree(rail),
        open,
        on: keys.then(|| stop(rail)),
        boxed: usize::from(list.h) >= rows::BOXES,
    };
    let top = lines(canvas, list, &paint);
    let beside = Area {
        y: list.y,
        h: list.h,
        ..edge
    };
    thumb(canvas, beside, top, look);
}

fn hints(rail: &Rail) -> &'static [(&'static str, &'static str)] {
    if typing(rail) {
        &[("enter", "keep"), ("esc", "leave")]
    } else if rail.on.is_some() {
        &[("enter", "fold"), ("n", "new"), ("esc", "back")]
    } else {
        &[("enter", "open"), ("r", "rename"), ("s", "settle")]
    }
}

fn empty(canvas: &mut Canvas, area: Area, look: &Look) {
    let room = area.left(2).1;
    canvas.put(room.line(0), "No threads yet", Ink::new(look.muted));
    let line = room.line(1);
    canvas.put(line, "New thread", Ink::new(look.accent));
    canvas.zone(line, Act::New { project: None });
}

/// Draws what fits and says which part of all that is.
fn lines(canvas: &mut Canvas, area: Area, paint: &Paint) -> (usize, usize) {
    let (rail, room) = (paint.rail, usize::from(area.h));
    let rows = rows::rows(rail, room);
    let card = |id| rail.cards.iter().position(|c| c.id == id);
    let open = || paint.open.and_then(card).map(Stop::Card);
    let wanted = paint.on.or_else(open).filter(|_| !rail.loose);
    let top = rows::follow(&rows, (wanted, rail), rail.top, room);
    let top = if rail.loose {
        top
    } else {
        rows::whole(&rows, (wanted, rail), top)
    };
    let shown = rows.iter().skip(top);
    for (line, row) in (0..area.h).map(|at| area.line(at)).zip(shown) {
        draw_row(canvas, line, *row, paint);
    }
    (top, rows.len())
}

/// The rule at the edge is brighter beside the part of the list that shows.
fn thumb(canvas: &mut Canvas, edge: Area, (top, all): (usize, usize), look: &Look) {
    let room = usize::from(edge.h);
    if all <= room {
        return;
    }
    let part = |n: usize| {
        let at = n.saturating_mul(room).checked_div(all).unwrap_or_default();
        u16::try_from(at).unwrap_or_default()
    };
    let (_, below) = edge.top(part(top).min(edge.h.saturating_sub(1)));
    canvas.rule(below.top(part(room).max(1)).0, look.muted);
}

fn draw_row(canvas: &mut Canvas, line: Area, row: Row, paint: &Paint) {
    let look = paint.look;
    let on = paint.on.is_some_and(|stop| row.of(stop, paint.rail));
    match row {
        Row::Gap => {}
        Row::Name(group, count) => {
            draw_name(canvas, line, (group, count), paint);
        }
        Row::Bare(at) => {
            if let Some((id, name)) = paint.rail.projects.get(at) {
                canvas.put(card::flat(line), name, Ink::new(look.muted));
                canvas.zone(line, Act::New { project: Some(*id) });
            }
        }
        _ => {
            card::draw(canvas, line, row, paint);
            return;
        }
    }
    if on {
        canvas.put(line.left(1).0, "▌", Ink::new(look.accent));
    }
}

fn draw_name(canvas: &mut Canvas, line: Area, (group, count): (Group, usize), paint: &Paint) {
    let (rail, look) = (paint.rail, paint.look);
    let words = name(rail, group);
    let arrow = if rows::unfolded(rail, group) {
        Icon::Open
    } else {
        Icon::Closed
    };
    let room = line.left(1).1;
    canvas.put(room, arrow.words(), Ink::new(look.muted));
    let (_, room) = room.left(2);
    let room = room.left(room.w.saturating_sub(4)).0;
    let ink = match group {
        Group::Project(_) => Ink::new(look.hue(words)).bold(),
        _ => Ink::new(look.muted),
    };
    let end = canvas.put(room, words, ink);
    let after = room.left(end.saturating_sub(room.x).saturating_add(1)).1;
    canvas.put(after, &count.to_string(), Ink::new(look.faint));
    canvas.zone(line, Act::Group(group));
    if let Some(id) = project(rail, group) {
        let (_, new) = line.left(line.w.saturating_sub(4));
        canvas.put(new.left(1).1, "+", Ink::new(look.muted));
        canvas.zone(new, Act::New { project: Some(id) });
    }
}

pub fn key(rail: &mut Rail, key: KeyEvent) -> Option<Act> {
    if typing(rail) {
        return rename::key(rail, key);
    }
    let control = key.modifiers.contains(KeyModifiers::CONTROL);
    if control {
        return None;
    }
    let beside = key
        .modifiers
        .intersects(KeyModifiers::SHIFT | KeyModifiers::ALT);
    let page = isize::try_from(rail.high.get() / 3).unwrap_or(1).max(1);
    match key.code {
        KeyCode::Up | KeyCode::Char('k') => go(rail, -1),
        KeyCode::Down | KeyCode::Char('j') => go(rail, 1),
        KeyCode::PageUp => go(rail, page.saturating_neg()),
        KeyCode::PageDown => go(rail, page),
        KeyCode::Home => go(rail, isize::MIN),
        KeyCode::End => go(rail, isize::MAX),
        KeyCode::Left => fold(rail, false),
        KeyCode::Right => fold(rail, true),
        KeyCode::Esc => Some(Act::Focus(Focus::Write)),
        KeyCode::Tab | KeyCode::BackTab => Some(Act::Recent(!rail.recent)),
        KeyCode::Char('n') => Some(Act::New {
            project: rail.on.and_then(|group| project(rail, group)),
        }),
        KeyCode::Char('/') => Some(Act::Over(Over::Palette)),
        KeyCode::Enter => match rail.on {
            // One without threads gets its first.
            Some(group) if empty_project(rail, group) => Some(Act::New {
                project: project(rail, group),
            }),
            Some(group) => Some(Act::Group(group)),
            None => chosen(rail).map(|thread| Act::Open { thread, beside }),
        },
        KeyCode::Char(letter) => {
            let thread = chosen(rail).filter(|_| rail.on.is_none())?;
            about(rail, thread, letter)
        }
        _ => None,
    }
}

fn empty_project(rail: &Rail, group: Group) -> bool {
    let holds = |c: &Card| Group::project(&c.project) == group;
    project(rail, group).is_some() && !rail.cards.iter().any(holds)
}

/// What one letter does with the thread the keys are on.
fn about(rail: &mut Rail, thread: i64, letter: char) -> Option<Act> {
    match letter {
        'r' => {
            rename::begin(rail, thread);
            Some(Act::Redraw)
        }
        's' => Some(Act::Settle(thread)),
        'z' => Some(Act::Over(Over::Snooze { thread })),
        'u' => Some(Act::Unread(thread)),
        'b' => Some(Act::Open {
            thread,
            beside: true,
        }),
        'm' => Some(Act::Over(Over::Menu {
            thread,
            message: None,
        })),
        _ => None,
    }
}

fn chosen(rail: &Rail) -> Option<i64> {
    rail.cards.get(rail.at).map(|c| c.id)
}

/// Moves over cards and the names of folded groups.
fn go(rail: &mut Rail, by: isize) -> Option<Act> {
    let room = usize::from(rail.high.get());
    let rows = rows::rows(rail, room);
    let stops: Vec<(usize, Stop)> = (0..)
        .zip(&rows)
        .filter_map(|(line, r)| Some((line, r.stop(rail)?)))
        .collect();
    let last = stops.len().checked_sub(1)?;
    let here = rows.iter().position(|r| r.of(stop(rail), rail));
    let before = stops
        .iter()
        .filter(|(line, _)| here.is_some_and(|h| *line < h));
    let before = before.count();
    let own = stops
        .get(before)
        .is_some_and(|(line, _)| Some(*line) == here);
    // From the name of an open group the next stop is already one further.
    let by = if own || by <= 0 {
        by
    } else {
        by.saturating_sub(1)
    };
    let next = before.saturating_add_signed(by).min(last);
    match stops.get(next).map(|(_, stop)| stop)? {
        Stop::Card(at) => (rail.at, rail.on) = (*at, None),
        Stop::Name(group) => rail.on = Some(*group),
    }
    rail.loose = false;
    rail.top = rows::follow(&rows, (Some(stop(rail)), rail), rail.top, room);
    Some(Act::Redraw)
}

/// Left folds the group the keys are in and stays on its name, right opens it.
fn fold(rail: &mut Rail, open: bool) -> Option<Act> {
    let tree = rows::tree(rail);
    let holds = |cards: &[usize]| {
        let lead = |at: &usize| {
            *at == rail.at
                || tree
                    .agents
                    .get(at)
                    .is_some_and(|own| own.contains(&rail.at))
        };
        cards.iter().any(lead)
    };
    let own = tree.groups.iter().find(|(_, cards)| holds(cards));
    let group = rail.on.or(own.map(|(group, _)| *group))?;
    if rows::unfolded(rail, group) == open {
        return Some(Act::Redraw);
    }
    rail.on = Some(group);
    Some(Act::Group(group))
}
