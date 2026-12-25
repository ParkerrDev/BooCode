//! Below the list: what is used of each account, and the way to other pages.
use crate::{
    act::{Act, Over},
    draw::{Area, Canvas, Icon, Ink, Look, bar, brand, columns, percent},
    model::{Meter, Page},
};

/// The pages have a line of their own in a window this high.
const ROOMY: u16 = 20;

/// The window of each account that is closest to its end.
fn tightest(meters: &[Meter]) -> Vec<&Meter> {
    let mut found: Vec<&Meter> = Vec::new();
    for meter in meters.iter().take(64) {
        match found.iter_mut().find(|m| m.account == meter.account) {
            Some(kept) if meter.used > kept.used => *kept = meter,
            Some(_) => {}
            None => found.push(meter),
        }
    }
    found
}

/// Lines it takes in a list this high.
pub fn height(meters: &[Meter], high: u16) -> u16 {
    let most = match high {
        0..=17 => 1,
        18..=29 => 2,
        _ => 4,
    };
    let count = u16::try_from(tightest(meters).len()).unwrap_or(most);
    let pages = if high >= ROOMY { 2 } else { 0 };
    count.min(most).saturating_add(pages)
}

pub fn draw(canvas: &mut Canvas, area: Area, meters: &[Meter], look: &Look) {
    let shown = tightest(meters);
    let count = u16::try_from(shown.len()).unwrap_or(u16::MAX);
    let (bars, pages) = area.top(count.min(area.h));
    // The pages need two lines, and take them from the bars.
    let (bars, pages) = if pages.h < 2 && area.h >= 4 {
        area.top(area.h.saturating_sub(2))
    } else {
        (bars, pages)
    };
    let names = shown.iter().map(|m| columns(&m.account));
    let wide = names.max().unwrap_or_default().min(area.w / 3);
    for (line, meter) in (0..bars.h).map(|at| bars.line(at)).zip(&shown) {
        let room = line.left(2).1;
        let room = room.left(room.w.saturating_sub(2)).0;
        let (mark, color) = brand(&meter.account);
        canvas.put(room, &mark, Ink::new(color.unwrap_or(look.text)));
        let (name, rest) = room.left(2).1.left(wide);
        canvas.put(name, &meter.account, Ink::new(look.text));
        canvas.put_right(rest, &percent(meter.used), Ink::new(look.muted));
        let line = rest.left(2).1;
        let line = line.left(line.w.saturating_sub(5)).0;
        bar(canvas, line, meter.used, look);
    }
    canvas.zone(bars, Act::Page(Page::Usage));
    if pages.h >= 2 {
        ways(canvas, pages, look);
    }
}

fn ways(canvas: &mut Canvas, area: Area, look: &Look) {
    let rule = area.line(0).left(1).1;
    let rule = rule.left(rule.w.saturating_sub(1)).0;
    let line = "─".repeat(usize::from(rule.w));
    canvas.put(rule, &line, Ink::new(look.line));
    let mut room = area.line(1).left(1).1;
    for (icon, words, act) in [
        (Icon::Settings, "Settings", Act::Over(Over::Settings)),
        (Icon::Usage, "Usage", Act::Page(Page::Usage)),
        (Icon::Help, "Keys", Act::Over(Over::Keys)),
    ] {
        let need = columns(words).saturating_add(4);
        if need > room.w {
            break;
        }
        let (place, rest) = room.left(need);
        let words = format!("{} {words}", icon.words());
        canvas.put(place.left(1).1, &words, Ink::new(look.muted));
        canvas.zone(place, act);
        room = rest;
    }
}

/// Keys and what they do, as many as there is room for.
pub fn hints(canvas: &mut Canvas, line: Area, all: &[(&str, &str)], look: &Look) {
    let mut room = line.left(2).1;
    for (key, words) in all {
        let need = columns(key)
            .saturating_add(columns(words))
            .saturating_add(1);
        if need > room.w {
            break;
        }
        let end = canvas.put(room, key, Ink::new(look.text));
        room = room.left(end.saturating_sub(room.x).saturating_add(1)).1;
        let end = canvas.put(room, words, Ink::new(look.muted));
        room = room.left(end.saturating_sub(room.x).saturating_add(2)).1;
    }
}
