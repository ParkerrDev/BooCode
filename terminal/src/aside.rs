//! The panel at the right: the folder, tasks, agents and what waits.
//! A section that has nothing is not there.
mod rows;
#[cfg(test)]
mod tests;

use crate::{
    act::Act,
    draw::{Area, Canvas, Icon, Ink, Look, bar, columns, percent, spinner},
    model::{Aside, Card, Changed, Focus, Meter, Screen, Side, State, TaskState},
    rail::foot::hints,
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use rows::Row;

struct Paint<'a> {
    aside: &'a Aside,
    queue: &'a [String],
    look: &'a Look,
    beat: usize,
}

pub fn draw(canvas: &mut Canvas, area: Area, screen: &Screen, look: &Look) {
    canvas.fill(area, look.ground);
    let keys = screen.focus == Focus::Aside;
    let queue = screen.panes.get(screen.active).map(|p| p.queue.as_slice());
    let paint = Paint {
        aside: &screen.aside,
        queue: queue.unwrap_or_default(),
        look,
        beat: screen.beat,
    };
    let waits = paint.queue.len();
    paint.aside.waits.set(waits);
    let low = u16::from(keys).saturating_mul(if area.h >= 16 { 2 } else { 1 });
    let (list, foot) = area.top(area.h.saturating_sub(low));
    paint.aside.high.set(list.h);
    let rows = rows::rows(paint.aside, waits);
    let on = keys.then(|| line_of(&rows, paint.aside)).flatten();
    let wanted = on.filter(|_| !paint.aside.loose);
    let room = usize::from(list.h);
    let top = rows::follow(rows.len(), wanted, paint.aside.top, room);
    let shown = (top..).zip(rows.iter().skip(top));
    for (line, (at, row)) in (0..list.h).map(|at| list.line(at)).zip(shown) {
        paint.row(canvas, line, row);
        if on == Some(at) {
            canvas.put(line.left(1).0, "▌", Ink::new(look.accent));
        }
        if let Some(act) = row.act(paint.aside) {
            canvas.zone(line, act);
        }
    }
    let close = area.line(0).left(area.w.saturating_sub(4)).1;
    canvas.fill(close, look.ground);
    canvas.put(close.left(1).1, Icon::Aside.words(), Ink::new(look.muted));
    canvas.zone(close, Act::ToggleAside);
    if keys {
        let line = foot.line(low.saturating_sub(1));
        hints(canvas, line, &[("enter", "open"), ("esc", "back")], look);
    }
}

/// The line the keys are on, out of all of them.
fn line_of(rows: &[Row], aside: &Aside) -> Option<usize> {
    let stops = rows.iter().enumerate().filter(|(_, r)| r.stops(aside));
    let stops: Vec<usize> = stops.map(|(at, _)| at).collect();
    stops.get(aside.at).or(stops.last()).copied()
}

fn side(side: Side) -> (Icon, &'static str) {
    match side {
        Side::Place => (Icon::Changes, "Changes"),
        Side::Tasks => (Icon::Tasks, "Tasks"),
        Side::Agents => (Icon::Agent, "Agents"),
        Side::Queue => (Icon::Queue, "Queue"),
    }
}

/// The name of a file first, then the folder it is in.
fn split(path: &str) -> (&str, &str) {
    path.rsplit_once('/')
        .map_or((path, ""), |(folder, name)| (name, folder))
}

impl Paint<'_> {
    fn row(&self, canvas: &mut Canvas, line: Area, row: &Row) {
        let look = self.look;
        let (text, muted) = (Ink::new(look.text), Ink::new(look.muted));
        let room = inner(line);
        match row {
            Row::Gap => {}
            Row::End => self.end(canvas, line),
            Row::Name(side) => self.name(canvas, line, *side),
            Row::Folder => {
                let room = fact(canvas, room, Icon::Folder, look);
                let room = room.left(room.w.saturating_sub(2)).0;
                canvas.put(room, &shorter(&self.aside.folder, room.w), muted);
            }
            Row::Branch => {
                let words = self.aside.branch.as_deref().unwrap_or_default();
                let room = fact(canvas, room, Icon::Branch, look);
                canvas.put(room, words, text);
            }
            Row::Pull => self.pull(canvas, room),
            _ => {
                let color = Ink::new(look.line);
                canvas.put(line.left(1).1, "│", color);
                canvas.put_right(line, "│", color);
                self.inside(canvas, room, row);
            }
        }
    }

    /// A line of an open section.
    fn inside(&self, canvas: &mut Canvas, room: Area, row: &Row) {
        let look = self.look;
        let (text, muted) = (Ink::new(look.text), Ink::new(look.muted));
        let (sign, rest) = room.left(2);
        match row {
            Row::File(at) => {
                if let Some(file) = self.aside.changed.get(*at) {
                    changed(canvas, room, file, look);
                }
            }
            Row::Task(at) => {
                if let Some((words, state)) = self.aside.tasks.get(*at) {
                    let (mark, color) = self.task(*state);
                    canvas.put(sign.left(1).0, mark, Ink::new(color));
                    let done = *state == TaskState::Done;
                    canvas.put(rest, words, if done { muted } else { text });
                }
            }
            Row::Agent(at, deep) => {
                if let Some(card) = self.aside.agents.get(*at) {
                    self.agent(canvas, room, card, *deep);
                }
            }
            Row::Queued(at) => {
                let number = at.saturating_add(1).to_string();
                canvas.put(sign, &number, Ink::new(look.faint));
                let words = self.queue.get(*at).map(String::as_str);
                canvas.put(rest, words.unwrap_or_default(), text);
            }
            Row::More(count, side) => {
                let room = if *side == Side::Place { room } else { rest };
                canvas.put(room, &format!("{count} more"), muted);
            }
            _ => {}
        }
    }

    fn end(&self, canvas: &mut Canvas, line: Area) {
        let (_, frame) = line.left(1);
        let across = "─".repeat(usize::from(frame.w.saturating_sub(2)));
        canvas.put(frame, &format!("╰{across}╯"), Ink::new(self.look.line));
    }

    fn task(&self, state: TaskState) -> (&'static str, u32) {
        let look = self.look;
        match state {
            TaskState::Waiting => ("○", look.muted),
            TaskState::Running => (spinner(self.beat), look.accent),
            TaskState::Done => ("✓", look.good),
        }
    }

    fn pull(&self, canvas: &mut Canvas, mut room: Area) {
        let (look, aside) = (self.look, self.aside);
        let Some((number, title)) = &aside.pull else {
            return;
        };
        let state = aside.pull_state.as_str();
        let color = match state {
            "open" => look.good,
            "merged" => look.accent,
            "closed" => look.bad,
            _ => look.muted,
        };
        let whole = room;
        let x = canvas.put_right(room, state, Ink::new(color));
        room.w = x.saturating_sub(room.x).saturating_sub(1);
        let end = canvas.put(room, number, Ink::new(look.text));
        let room = room.left(end.saturating_sub(room.x).saturating_add(1)).1;
        canvas.put(room, title, Ink::new(look.muted));
        if let Some(url) = &aside.pull_link {
            canvas.link(whole, url);
        }
    }

    /// The upper edge of a section: its name, and at the right what it comes
    /// to. A folded one is only that.
    fn name(&self, canvas: &mut Canvas, line: Area, which: Side) {
        let look = self.look;
        let edge = Ink::new(look.line);
        let (_, frame) = line.left(1);
        let open = rows::open(self.aside, which);
        let (left, right) = if open { ("╭", "╮") } else { ("╶", "╴") };
        let across = "─".repeat(usize::from(frame.w.saturating_sub(2)));
        canvas.put(frame, &format!("{left}{across}{right}"), edge);
        let mut room = frame.left(2).1;
        room.w = room.w.saturating_sub(2);
        if room.w < 6 {
            return;
        }
        let (icon, words) = side(which);
        let icon = if open { icon } else { Icon::Closed };
        let mark = format!(" {}", icon.with(""));
        let end = canvas.put(room, &mark, Ink::new(look.muted));
        let rest = room.left(end.saturating_sub(room.x)).1;
        let end = canvas.put(rest, &format!("{words} "), Ink::new(look.text).bold());
        let rest = rest.left(end.saturating_sub(rest.x)).1;
        self.sum(canvas, rest, which);
    }

    /// What a section comes to, on its upper edge.
    fn sum(&self, canvas: &mut Canvas, room: Area, which: Side) {
        let look = self.look;
        let muted = Ink::new(look.muted);
        let words: Vec<(String, Ink)> = match which {
            Side::Place => {
                let files = &self.aside.changed;
                let sum =
                    |of: fn(&Changed) -> usize| files.iter().map(of).fold(0, usize::saturating_add);
                let (added, removed) = (sum(|c| c.added), sum(|c| c.removed));
                let some = |n: usize, sign, color| {
                    (n > 0).then(|| (format!("{sign}{n}"), Ink::new(color)))
                };
                let both = [some(added, '+', look.good), some(removed, '-', look.bad)];
                both.into_iter().flatten().collect()
            }
            Side::Tasks => {
                let all = &self.aside.tasks;
                let done = all.iter().filter(|(_, s)| *s == TaskState::Done).count();
                vec![(format!("{done}/{}", all.len()), muted)]
            }
            Side::Agents => {
                let agents = self.aside.agents.iter();
                match agents.filter(|c| c.state == State::Working).count() {
                    0 => Vec::new(),
                    n => vec![(format!("{n} running"), Ink::new(look.accent))],
                }
            }
            Side::Queue => vec![(self.queue.len().to_string(), muted)],
        };
        let mut rest = room;
        for (words, ink) in words.iter().rev() {
            if columns(words).saturating_add(2) > rest.w {
                break;
            }
            // The words stand free of the edge at both sides.
            let x = canvas.put_right(rest, &format!(" {words} "), *ink);
            rest.w = x.saturating_add(1).saturating_sub(rest.x);
        }
    }

    fn agent(&self, canvas: &mut Canvas, room: Area, card: &Card, deep: u16) {
        let look = self.look;
        let mut room = room.left(deep.saturating_mul(2)).1;
        let (mark, color) = match card.state {
            State::Working => (spinner(self.beat), look.accent),
            State::Waiting => ("!", look.warn),
            State::Failed => ("×", look.bad),
            State::Idle | State::Fresh | State::Draft => ("✓", look.good),
        };
        canvas.put(room.left(1).0, mark, Ink::new(color));
        room = room.left(2).1;
        let x = canvas.put_right(room, &card.time, Ink::new(look.muted));
        room.w = x.saturating_sub(room.x).saturating_sub(1);
        let busy = matches!(card.state, State::Working | State::Waiting);
        let color = if busy { look.text } else { look.muted };
        canvas.put(room, &card.title, Ink::new(color));
    }
}

/// One of these meters: name and window, a line, percent and when it starts
/// again. An account is named once.
pub fn meter(canvas: &mut Canvas, room: Area, (all, at): (&[Meter], usize), look: &Look) {
    let Some(meter) = all.get(at) else { return };
    let wide = |of: fn(&Meter) -> &str| all.iter().map(move |m| columns(of(m))).max();
    let account = wide(|m| &m.account).unwrap_or_default().min(room.w / 3);
    let window = wide(|m| &m.window).unwrap_or_default().min(room.w / 4);
    let (name, rest) = room.left(account);
    let above = at.checked_sub(1).and_then(|at| all.get(at));
    if above.is_none_or(|m| m.account != meter.account) {
        canvas.put(name, &meter.account, Ink::new(look.text));
    }
    let (when, mut rest) = rest.left(1).1.left(window);
    canvas.put(when, &meter.window, Ink::new(look.muted));
    let resets = meter.resets.as_deref().unwrap_or_default();
    canvas.put_right(rest, resets, Ink::new(look.muted));
    let later = wide(|m| m.resets.as_deref().unwrap_or_default());
    rest.w = rest
        .w
        .saturating_sub(later.unwrap_or_default().saturating_add(1));
    canvas.put_right(rest, &percent(meter.used), Ink::new(look.muted));
    let line = rest.left(1).1;
    bar(
        canvas,
        line.left(line.w.saturating_sub(5)).0,
        meter.used,
        look,
    );
}

fn inner(line: Area) -> Area {
    let (_, room) = line.left(3);
    room.left(room.w.saturating_sub(2)).0
}

/// A picture before a fact. Returns the room after it.
fn fact(canvas: &mut Canvas, room: Area, icon: Icon, look: &Look) -> Area {
    canvas.put(room, icon.words(), Ink::new(look.muted));
    room.left(icon.room()).1
}

/// A long folder keeps its end, which says more.
fn shorter(path: &str, room: u16) -> String {
    if columns(path) <= room {
        return path.to_owned();
    }
    let mut kept = path;
    while let Some((_, rest)) = kept.split_once('/') {
        kept = rest;
        if columns(rest).saturating_add(2) <= room {
            break;
        }
    }
    format!("…/{kept}")
}

/// Added and removed lines against the right edge. Returns what is left.
pub fn plus(canvas: &mut Canvas, room: Area, count: (usize, usize), look: &Look) -> Area {
    let mut rest = room;
    for (count, sign, color) in [(count.1, '-', look.bad), (count.0, '+', look.good)] {
        if count > 0 {
            let x = canvas.put_right(rest, &format!("{sign}{count}"), Ink::new(color));
            rest.w = x.saturating_sub(rest.x).saturating_sub(1);
        }
    }
    rest
}

/// One file: its name, the folder it is in when there is room, and its lines.
pub fn changed(canvas: &mut Canvas, room: Area, file: &Changed, look: &Look) {
    let rest = plus(canvas, room, (file.added, file.removed), look);
    let (name, folder) = split(&file.path);
    let end = canvas.put(rest, name, Ink::new(look.text));
    let after = rest.left(end.saturating_sub(rest.x).saturating_add(1)).1;
    if after.w > 3 {
        canvas.put(after, folder, Ink::new(look.muted));
    }
}

/// The wheel. Down is positive.
pub fn scroll(aside: &mut Aside, lines: i32) {
    let count = rows::rows(aside, aside.waits.get()).len();
    let most = count.saturating_sub(usize::from(aside.high.get()));
    let by = usize::try_from(lines.unsigned_abs()).unwrap_or(usize::MAX);
    let top = if lines < 0 {
        aside.top.min(most).saturating_sub(by)
    } else {
        aside.top.saturating_add(by)
    };
    aside.top = top.min(most);
    aside.loose = true;
}

pub fn key(aside: &mut Aside, key: KeyEvent) -> Option<Act> {
    if key.modifiers.contains(KeyModifiers::CONTROL) {
        return None;
    }
    let rows = rows::rows(aside, aside.waits.get());
    let count = rows.iter().filter(|r| r.stops(aside)).count();
    let last = count.saturating_sub(1);
    let page = usize::from(aside.high.get() / 2).max(1);
    aside.at = match key.code {
        KeyCode::Up | KeyCode::Char('k') => aside.at.min(last).saturating_sub(1),
        KeyCode::Down | KeyCode::Char('j') => aside.at.saturating_add(1).min(last),
        KeyCode::PageUp => aside.at.min(last).saturating_sub(page),
        KeyCode::PageDown => aside.at.saturating_add(page).min(last),
        KeyCode::Home => 0,
        KeyCode::End => last,
        KeyCode::Esc => return Some(Act::Focus(Focus::Write)),
        KeyCode::Enter | KeyCode::Char(' ') => {
            return rows.get(line_of(&rows, aside)?)?.act(aside);
        }
        _ => return None,
    };
    aside.loose = false;
    let on = line_of(&rows, aside);
    // The first stop shows what is above it too.
    let on = if aside.at == 0 { Some(0) } else { on };
    aside.top = rows::follow(rows.len(), on, aside.top, usize::from(aside.high.get()));
    Some(Act::Redraw)
}
