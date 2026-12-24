//! Below the list: what is used of each account, or what the keys do.
use crate::{
    act::Act,
    draw::{Area, Canvas, Ink, Look, bar, columns, percent},
    model::{Meter, Page},
};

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
    found.sort_by(|a, b| b.used.total_cmp(&a.used));
    found
}

/// Lines it takes in a list this high.
pub fn height(meters: &[Meter], high: u16) -> u16 {
    let most = match high {
        0..=17 => 1,
        18..=29 => 2,
        _ => 3,
    };
    let count = u16::try_from(tightest(meters).len()).unwrap_or(most);
    count.min(most)
}

pub fn draw(canvas: &mut Canvas, area: Area, meters: &[Meter], look: &Look) {
    let shown = tightest(meters);
    let shown: Vec<&&Meter> = shown.iter().take(usize::from(area.h)).collect();
    let names = shown.iter().map(|m| {
        let window = columns(&m.window).saturating_add(1);
        columns(&m.account).saturating_add(window)
    });
    let wide = names.max().unwrap_or_default().min(area.w / 2);
    for (line, meter) in (0..area.h).map(|at| area.line(at)).zip(shown) {
        let room = line.left(1).1;
        let room = room.left(room.w.saturating_sub(1)).0;
        let (name, rest) = room.left(wide);
        let window = columns(&meter.window);
        let own = name.w.saturating_sub(window.saturating_add(1));
        let end = canvas.put(name.left(own).0, &meter.account, Ink::new(look.text));
        let after = name.left(end.saturating_sub(name.x).saturating_add(1)).1;
        canvas.put(after, &meter.window, Ink::new(look.muted));
        let color = if meter.used >= 0.8 {
            look.level(meter.used)
        } else {
            look.muted
        };
        canvas.put_right(rest, &percent(meter.used), Ink::new(color));
        let line = rest.left(2).1;
        let line = line.left(line.w.saturating_sub(5)).0;
        bar(canvas, line, meter.used, look);
    }
    canvas.zone(area, Act::Page(Page::Usage));
}

/// Keys and what they do, as many as there is room for.
pub fn hints(canvas: &mut Canvas, line: Area, all: &[(&str, &str)], look: &Look) {
    let mut room = line.left(1).1;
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
