//! How large a box is, where it goes and which lines it shows.
use super::{Row, Sheet};
use crate::{
    act::Over,
    draw::{Area, columns},
};

/// One line of the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    Gap,
    /// The name of a group.
    Head(String),
    /// A row, counted among those that match.
    Row(usize),
}

/// What the last drawing showed, so the pointer finds its row.
#[derive(Clone, Copy, Debug, Default)]
pub struct Spot {
    pub list: Area,
    /// The first line shown.
    pub top: usize,
    /// The matches a page has, for page up and down.
    pub page: usize,
    /// Lines are apart only when there is room, which the pointer must know.
    pub airy: bool,
}

/// How a kind of box looks.
pub struct Kind {
    pub title: &'static str,
    /// What the search line says while it is empty.
    pub hint: &'static str,
    /// Said when there are no rows at all.
    pub none: &'static str,
    /// The search line is there from the start.
    pub search: bool,
    pub width: u16,
    /// Details are sentences, shown whole for the chosen row.
    pub sentences: bool,
    pub foot: &'static str,
}

const SMALL: Kind = Kind {
    title: "",
    hint: "Search",
    none: "Nothing here",
    search: false,
    width: 0,
    sentences: false,
    foot: "",
};

const fn list(hint: &'static str, none: &'static str, width: u16) -> Kind {
    Kind {
        hint,
        none,
        search: true,
        width,
        ..SMALL
    }
}

const fn choice(title: &'static str, none: &'static str) -> Kind {
    Kind {
        title,
        none,
        ..SMALL
    }
}

/// One line to type, and no rows.
const fn name(title: &'static str, hint: &'static str) -> Kind {
    Kind {
        hint,
        search: true,
        width: 60,
        ..choice(title, "")
    }
}

/// Whether this box only takes a line of text.
pub fn bare(over: &Over) -> bool {
    matches!(over, Over::Rename { .. } | Over::Attach)
}

pub fn kind(over: &Over) -> Kind {
    match over {
        Over::Palette => Kind {
            foot: "↑↓ move, enter open, alt+enter beside, esc close",
            ..list("Search threads and commands", "No threads yet", 76)
        },
        Over::Models => list("Search models", "No account is connected yet", 64),
        Over::Projects => list("Search projects", "No projects yet", 64),
        Over::Files => list("Search files", "This folder has no files", 72),
        Over::Skills => Kind {
            sentences: true,
            ..list("Search skills", "No skills yet", 72)
        },
        Over::Commands => Kind {
            sentences: true,
            ..list("Search commands", "This agent has no commands", 72)
        },
        Over::Keys => list("Search keys", "", 64),
        Over::Settings => list("Search settings", "Nothing to set", 64),
        Over::Efforts => choice("Effort", "This model has no effort levels"),
        Over::Access => Kind {
            sentences: true,
            ..choice("Access", "")
        },
        Over::Computers => choice("Computer", "No other computer is connected"),
        Over::Snooze { .. } => choice("Snooze", ""),
        Over::Messages => list("Search this thread", "Nothing was said yet", 72),
        Over::Prompts => list(
            "Search what you wrote before",
            "Nothing was written yet",
            72,
        ),
        Over::Branches { .. } => choice("Branches", "This thread has no branches"),
        Over::Folders => list("Search folders", "No folders yet", 64),
        Over::Versions => list("Search files", "No versions are saved", 72),
        Over::Agents { delegate: false } => choice("New thread with", "No agent is set up yet"),
        Over::Agents { delegate: true } => choice("Get help from", "No agent is set up yet"),
        Over::Attach => name("Attach a file", "Its path"),
        Over::Rename { .. } => name("Rename", "Name of the thread"),
        Over::Queue => Kind {
            width: 60,
            foot: "enter edit, tab send, del remove",
            ..choice("Queued", "Nothing waits")
        },
        Over::Menu { .. } => SMALL,
    }
}

/// The parts of a box on the screen.
#[derive(Clone, Copy, Debug, Default)]
pub struct Plan {
    pub area: Area,
    /// Empty when nothing is typed and the kind does not ask for it.
    pub search: Area,
    pub list: Area,
    pub foot: Area,
    pub airy: bool,
}

/// The lines of the list. Groups have names only while nothing is typed,
/// because the best match comes first otherwise.
pub fn lines(sheet: &Sheet, airy: bool) -> Vec<Line> {
    lines_of(sheet.found(), sheet.find.trim().is_empty(), airy)
}

fn lines_of<'a>(rows: impl Iterator<Item = &'a Row>, grouped: bool, airy: bool) -> Vec<Line> {
    let mut out = Vec::new();
    let mut group = "";
    for (at, row) in rows.enumerate() {
        if grouped && row.group != group {
            group = &row.group;
            if at > 0 && airy {
                out.push(Line::Gap);
            }
            if !group.is_empty() {
                out.push(Line::Head(group.to_owned()));
            }
        }
        out.push(Line::Row(at));
    }
    out
}

fn wide(row: &Row) -> u16 {
    let gap = |words: &str| {
        let own = columns(words);
        own.saturating_add(if own > 0 { 3 } else { 0 })
    };
    columns(&row.label)
        .saturating_add(gap(&row.detail))
        .saturating_add(gap(&row.hint))
}

/// Room for the mark of the chosen value, if this list has one.
pub fn marks(sheet: &Sheet) -> u16 {
    if sheet.rows.iter().any(|row| row.on) {
        2
    } else {
        0
    }
}

fn width(sheet: &Sheet, kind: &Kind, screen: Area) -> u16 {
    let most = screen.w.saturating_sub(2);
    if kind.width > 0 {
        return kind.width.min(most);
    }
    let rows = sheet.rows.iter().map(wide).max().unwrap_or(0);
    let words = [kind.title, kind.none, sheet.find.trim()];
    let words = words.iter().map(|w| columns(w)).max().unwrap_or(0);
    let inside = rows.saturating_add(marks(sheet)).max(words);
    inside.saturating_add(6).clamp(24, 64).min(most)
}

/// Where everything goes on this screen. A box in the middle keeps its top edge
/// while it is searched and becomes shorter, so nothing jumps.
pub fn plan(sheet: &Sheet, screen: Area) -> Plan {
    let kind = kind(&sheet.kind);
    let airy = screen.h >= 20;
    let across = width(sheet, &kind, screen);
    let search = kind.search || !sheet.find.is_empty();
    let typing = u16::from(search);
    let bare = bare(&sheet.kind);
    let gap = u16::from(airy && search && !bare);
    let foot = foot_height(sheet, &kind, (across, airy));
    let lines = lines_of(sheet.rows.iter(), true, airy).len();
    let lines = u16::try_from(lines).unwrap_or(u16::MAX);
    let rows = if bare { 0 } else { lines.max(1) };
    let around = typing
        .saturating_add(gap)
        .saturating_add(foot)
        .saturating_add(2);
    let most = if airy {
        screen.h.saturating_mul(3) / 4
    } else {
        screen.h.saturating_sub(1)
    };
    let tall = rows.saturating_add(around).min(most).min(screen.h);
    let (x, y) = corner(sheet, (across, tall), screen);
    let tall = if sheet.from.is_none() && !sheet.find.is_empty() {
        let found = u16::try_from(lines_of(sheet.found(), false, airy).len());
        let found = found.unwrap_or(u16::MAX).max(1);
        let rows = if bare { 0 } else { found };
        rows.saturating_add(around).min(tall)
    } else {
        tall
    };
    let area = Area::new(x, y, across, tall);
    let inner = area.inside(1, 1);
    let (top, rest) = inner.top(typing);
    let under = rest.top(gap).1;
    let (list, end) = under.top(under.h.saturating_sub(foot));
    Plan {
        area,
        search: top,
        list,
        foot: end,
        airy,
    }
}

/// Lines under the list: what the keys do, or the whole detail of a row.
fn foot_height(sheet: &Sheet, kind: &Kind, (w, airy): (u16, bool)) -> u16 {
    if !kind.foot.is_empty() {
        return match (sheet.rows.is_empty(), airy) {
            (true, _) => 0,
            // These keys are known elsewhere, and there is no room to say so.
            (false, false) => u16::from(sheet.kind == Over::Queue),
            (false, true) => 2,
        };
    }
    let room = w.saturating_sub(6).saturating_sub(marks(sheet));
    let cut = kind.sentences && sheet.rows.iter().any(|row| wide(row) > room);
    match (cut, airy) {
        (false, _) => 0,
        (true, false) => 1,
        (true, true) => 3,
    }
}

/// Beside what was clicked, on the side with the room, or in the middle.
fn corner(sheet: &Sheet, (w, h): (u16, u16), screen: Area) -> (u16, u16) {
    let right = screen.right().saturating_sub(w);
    let Some((x, y)) = sheet.from else {
        let free = screen.h.saturating_sub(h);
        return (right / 2, free / 3);
    };
    // The screen may have become smaller since.
    let y = y.min(screen.bottom());
    let below = y.saturating_add(1);
    let top = if below.saturating_add(h) <= screen.bottom() {
        below
    } else if h <= y {
        y.saturating_sub(h)
    } else {
        screen.bottom().saturating_sub(h)
    };
    (x.saturating_sub(1).min(right), top)
}

/// The first line shown: as before, moved only as far as the chosen row
/// needs. The name of its group comes along at the very top.
pub fn top(lines: &[Line], at: usize, (before, room): (usize, usize)) -> usize {
    let here = lines.iter().position(|line| *line == Line::Row(at));
    let here = here.unwrap_or(0);
    let low = here.saturating_add(1).saturating_sub(room);
    let named = |n: &usize| matches!(lines.get(*n), Some(Line::Head(_)));
    let first = here.checked_sub(1).filter(named).unwrap_or(here);
    let most = lines.len().saturating_sub(room);
    before.min(first).max(low).min(most)
}
