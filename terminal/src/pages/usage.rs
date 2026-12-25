//! What was used: a large number, the days, programs, models and limits.
use super::{
    Hint, Usage, Used, back, card,
    chart::{self, Chart},
    choice, digits,
    figures::{percent, period_label, tokens, usd},
    hints,
};
use crate::{
    act::Act,
    aside::meter,
    draw::{Area, Canvas, Ink, Look, columns},
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// From this width on, the chart stands beside the number.
const WIDE: u16 = 100;
const SIDE: u16 = 38;
/// From this one on, the limits stand beside the models.
const TWO: u16 = 130;
/// Lines the page can have before it scrolls no further.
const LONGEST: u16 = 160;
const RANGES: [(&str, &str, u32); 4] = [
    ("24 hours", "24h", 1),
    ("7 days", "7d", 7),
    ("30 days", "30d", 30),
    ("90 days", "90d", 90),
];

/// The same colors as the desktop's usage page.
fn hue(program: &str, look: &Look) -> u32 {
    match program {
        "codex" | "tasto" => look.text,
        "claude" => 0x00d9_7757,
        "opencode" => 0x005b_9bbd,
        "grok" => look.soft(look.text, 72),
        "agy" => 0x008c_7bd1,
        "muse" => 0x0008_66ff,
        _ => look.soft(look.text, 50),
    }
}

fn plural(count: u64, one: &str) -> String {
    let more = if count == 1 { "" } else { "s" };
    format!("{count} {one}{more}")
}

/// As a number to compare with, where the last digits do not matter.
#[expect(clippy::cast_precision_loss, reason = "only shares and heights use it")]
fn size(count: u64) -> f64 {
    count as f64
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a mean of counts is a count again"
)]
fn count(size: f64) -> u64 {
    if size.is_finite() {
        size.max(0.0).round() as u64
    } else {
        0
    }
}

struct Paint<'a> {
    usage: &'a Usage,
    look: &'a Look,
}

impl Paint<'_> {
    fn value(&self, used: &Used) -> f64 {
        if self.usage.tokens {
            size(used.tokens)
        } else {
            used.cost.unwrap_or_default()
        }
    }

    fn day(&self, used: &Used, at: usize) -> f64 {
        let (cost, tokens) = used.series.get(at).copied().unwrap_or_default();
        if self.usage.tokens {
            size(tokens)
        } else {
            cost
        }
    }

    fn total(&self) -> f64 {
        self.usage.programs.iter().map(|p| self.value(p)).sum()
    }

    fn write(&self, value: f64) -> String {
        if self.usage.tokens {
            tokens(count(value))
        } else {
            usd(value)
        }
    }

    /// No program said what anything cost.
    fn unpriced(&self) -> bool {
        !self.usage.tokens && self.usage.programs.iter().all(|p| p.cost.is_none())
    }

    fn head(&self, canvas: &mut Canvas, line: Area) {
        let look = self.look;
        let short = line.w < 78;
        let mut room = line;
        if line.w >= 44 {
            room = back(canvas, line, "Usage", look).left(2).1;
        }
        for (words, tokens) in [("Cost", false), ("Tokens", true)] {
            let rest = choice(canvas, room, (words, self.usage.tokens == tokens), look);
            let own = room.left(rest.x.saturating_sub(room.x)).0;
            canvas.zone(own, Act::Press(KeyCode::Tab));
            room = rest;
        }
        let name =
            |range: &(&'static str, &'static str, u32)| if short { range.1 } else { range.0 };
        let wide = RANGES.iter().map(|r| columns(name(r)).saturating_add(2));
        let wide = wide.fold(0, u16::saturating_add);
        let mut room = room.left(room.w.saturating_sub(wide)).1;
        for range in &RANGES {
            let rest = choice(
                canvas,
                room,
                (name(range), self.usage.days == range.2),
                look,
            );
            canvas.zone(
                room.left(rest.x.saturating_sub(room.x)).0,
                Act::Days(range.2),
            );
            room = rest;
        }
    }

    /// The large number and what it counts. Returns the lines it took.
    fn number(&self, canvas: &mut Canvas, area: Area, large: bool) -> u16 {
        let look = self.look;
        let words = if self.unpriced() {
            "Unpriced".to_owned()
        } else {
            self.write(self.total())
        };
        let ink = Ink::new(look.text).bold();
        let mut used = 1;
        if large && digits::put(canvas, area, &words, Ink::new(look.text)) {
            used = digits::HIGH;
        } else {
            canvas.put(area.line(0), &words, ink);
        }
        let missing = self.usage.programs.iter().any(|p| p.cost.is_none());
        let source = match (self.usage.tokens, missing) {
            (true, _) => "processed tokens",
            (false, true) => "partial cost",
            (false, false) => "reported by providers",
        };
        let words = format!("{} · {source}", plural(self.usage.threads, "thread"));
        canvas.put(area.line(used), &words, Ink::new(look.muted));
        used.saturating_add(2)
    }

    /// Each program with its share: on one line where that fits, else on two.
    /// Returns the lines it took.
    fn programs(&self, canvas: &mut Canvas, area: Area) -> u16 {
        let look = self.look;
        let high = if area.w >= 60 { 1 } else { 2 };
        let names = self.usage.programs.iter().map(|p| columns(&p.name)).max();
        let mut at = 0_u16;
        for used in self.usage.programs.iter().take(12) {
            let line = area.line(at);
            let (value, ink) = self.price(used);
            canvas.put(line, "●", Ink::new(hue(&used.program, look)));
            let x = canvas.put_right(line, &value, ink.bold());
            let name = line.left(2).1;
            let name = name.left(x.saturating_sub(name.x).saturating_sub(1)).0;
            canvas.put(name, &used.name, Ink::new(look.text));
            let below = if high == 1 {
                name.left(names.unwrap_or_default().saturating_add(3)).1
            } else {
                area.line(at.saturating_add(1)).left(2).1
            };
            canvas.put(below, &self.share(used), Ink::new(look.muted));
            at = at.saturating_add(high);
        }
        at
    }

    fn share(&self, used: &Used) -> String {
        let total = self.total();
        let share = percent(if total > 0.0 {
            self.value(used) / total
        } else {
            0.0
        });
        if self.usage.tokens {
            let cost = used.cost.map_or_else(|| "unpriced".to_owned(), usd);
            format!("{share} of tokens · {cost}")
        } else if used.cost.is_none() {
            format!("{} tokens", tokens(used.tokens))
        } else {
            format!("{share} · {} tokens", tokens(used.tokens))
        }
    }

    fn price(&self, used: &Used) -> (String, Ink) {
        if self.usage.tokens || used.cost.is_some() {
            (self.write(self.value(used)), Ink::new(self.look.text))
        } else {
            ("Unpriced".to_owned(), Ink::new(self.look.muted))
        }
    }

    fn marked(&self) -> Option<usize> {
        let last = self.usage.periods.len().checked_sub(1)?;
        self.usage.at.map(|back| last.saturating_sub(back))
    }

    fn chart(&self) -> Chart {
        let usage = self.usage;
        let count = usage.periods.len();
        let parts = usage.programs.iter().take(12).map(|used| {
            let values = (0..count).map(|at| self.day(used, at));
            (hue(&used.program, self.look), values.collect())
        });
        Chart {
            parts: parts.collect(),
            names: usage.periods.iter().map(|p| period_label(p)).collect(),
            at: self.marked(),
            words: if usage.tokens {
                |value| tokens(count_of(value))
            } else {
                dollars
            },
        }
    }

    fn days(&self, canvas: &mut Canvas, area: Area) {
        let look = self.look;
        let inner = area.inside(2, 1);
        let chart = self.chart();
        let unit = if self.usage.days == 1 { "hour" } else { "day" };
        let unit = match chart.joined(inner.w) {
            1 => unit.to_owned(),
            n => format!("{n} {unit}s"),
        };
        let what = if self.usage.tokens { "Tokens" } else { "Cost" };
        card(canvas, area, &format!("{what} by {unit}"), look);
        if self.total() <= 0.0 {
            canvas.put(
                inner,
                "Nothing to show for this time.",
                Ink::new(look.muted),
            );
            return;
        }
        let line = inner.line(0);
        if let Some(at) = self.marked() {
            self.one_day(canvas, line, at);
        } else {
            let words = self.about_days();
            if columns(&words) <= line.w {
                canvas.put(line, &words, Ink::new(look.muted));
            }
        }
        let body = inner.top(if inner.h > 10 { 2 } else { 1 }).1;
        chart::draw(canvas, body, &chart, look);
    }

    fn about_days(&self) -> String {
        let count = self.usage.periods.len();
        let all = &self.usage.programs;
        let sum = |at: usize| all.iter().map(|p| self.day(p, at)).sum::<f64>();
        let most = (0..count).max_by(|a, b| sum(*a).total_cmp(&sum(*b)));
        let most = most.unwrap_or_default();
        let day = self.usage.periods.get(most).map(|p| period_label(p));
        let days = u32::try_from(count).unwrap_or(1).max(1);
        format!(
            "{} on average, {} at most, {} {}",
            self.write(self.total() / f64::from(days)),
            self.write(sum(most)),
            if self.usage.days == 1 { "at" } else { "on" },
            day.unwrap_or_default()
        )
    }

    /// What the marked day had, by program.
    fn one_day(&self, canvas: &mut Canvas, line: Area, at: usize) {
        let look = self.look;
        let day = self.usage.periods.get(at).map(|p| period_label(p));
        let all = self.usage.programs.iter();
        let total: f64 = all.clone().map(|p| self.day(p, at)).sum();
        let words = format!("{}  {}", day.unwrap_or_default(), self.write(total));
        let mut end = canvas.put(line, &words, Ink::new(look.text));
        for used in all.filter(|p| self.day(p, at) > 0.0) {
            let words = self.write(self.day(used, at));
            let need = columns(&words).saturating_add(5);
            let room = line.left(end.saturating_sub(line.x).saturating_add(3)).1;
            if need > room.w {
                break;
            }
            let dot = canvas.put(room, "● ", Ink::new(hue(&used.program, look)));
            let room = room.left(dot.saturating_sub(room.x)).1;
            end = canvas.put(room, &words, Ink::new(look.muted));
        }
    }

    /// Tokens by kind, side by side. Returns the lines it took.
    fn kinds(&self, canvas: &mut Canvas, area: Area) -> u16 {
        let kinds = self.usage.kinds;
        let input = kinds.input.saturating_add(kinds.written);
        let all = input
            .saturating_add(kinds.cached)
            .saturating_add(kinds.output);
        let list = [
            ("Tokens", all),
            ("Cached input", kinds.cached),
            ("Uncached input", input),
            ("Output", kinds.output),
        ];
        let cols: u16 = if area.w >= 72 { 4 } else { 2 };
        // One column stays free between two cards.
        let wide = area.w.saturating_add(1).checked_div(cols);
        let wide = wide.unwrap_or(area.w);
        for (n, (name, count)) in (0_u16..).zip(list) {
            let col = n.checked_rem(cols).unwrap_or_default();
            let row = n.checked_div(cols).unwrap_or_default().saturating_mul(3);
            let own = area.top(row).1.top(3).0;
            let own = own.left(col.saturating_mul(wide)).1;
            let own = if col.saturating_add(1) == cols {
                own
            } else {
                own.left(wide.saturating_sub(1)).0
            };
            card(canvas, own, "", self.look);
            let edge = own.line(0).inside(2, 0);
            canvas.put(edge, &format!(" {name} "), Ink::new(self.look.muted));
            let ink = Ink::new(self.look.text).bold();
            canvas.put(own.inside(3, 1), &tokens(count), ink);
        }
        if cols == 4 { 3 } else { 6 }
    }

    fn models(&self, canvas: &mut Canvas, area: Area) -> u16 {
        let look = self.look;
        let muted = Ink::new(look.muted);
        let mut all: Vec<&Used> = self.usage.models.iter().collect();
        all.sort_by(|a, b| {
            let by = |u: &Used| (self.value(u), size(u.tokens));
            by(b)
                .0
                .total_cmp(&by(a).0)
                .then(by(b).1.total_cmp(&by(a).1))
        });
        all.truncate(40);
        let head = area.line(0);
        let rest = right(canvas, head, 8, ("Tokens", muted));
        let rest = right(canvas, rest, 8, ("Share", muted));
        if !self.usage.tokens {
            right(canvas, rest, 11, ("Cost", muted));
        }
        let total = self.total();
        let most = all.iter().map(|u| self.value(u)).fold(0.0, f64::max);
        let names = all
            .iter()
            .map(|u| columns(&u.name))
            .max()
            .unwrap_or_default();
        for (at, used) in (1_u16..).zip(&all) {
            let line = area.line(at);
            let known = total > 0.0 && (self.usage.tokens || used.cost.is_some());
            let share = known.then(|| percent(self.value(used) / total));
            let mut rest = right(canvas, line, 8, (&tokens(used.tokens), muted));
            rest = right(canvas, rest, 8, (&share.unwrap_or_default(), muted));
            if !self.usage.tokens {
                let (words, ink) = self.price(used);
                rest = right(canvas, rest, 11, (&words, ink));
            }
            let color = hue(&used.program, look);
            canvas.put(line.left(rest.w).0, "●", Ink::new(color));
            let (name, bar) = rest.left(2).1.left(names.min(rest.w.saturating_sub(3)));
            canvas.put(name, &used.name, Ink::new(look.text));
            let bar = bar.left(3).1;
            let bar = bar.left(bar.w.saturating_sub(3)).0;
            if bar.w >= 6 && most > 0.0 && self.value(used) > 0.0 {
                let part = self.value(used) / most * f64::from(bar.w);
                let wide = usize::try_from(count(part.max(1.0))).unwrap_or(1);
                canvas.put(bar, &"━".repeat(wide), muted);
            }
        }
        u16::try_from(all.len()).unwrap_or(40).saturating_add(1)
    }

    fn limits(&self, canvas: &mut Canvas, area: Area) -> u16 {
        let meters = &self.usage.meters;
        let notes = &self.usage.notes;
        if meters.is_empty() && notes.is_empty() {
            return 0;
        }
        let head = area.line(0);
        if !meters.is_empty() {
            canvas.put_right(head, "resets in", Ink::new(self.look.muted));
        }
        let count = meters.len().min(40);
        for (line, at) in (1_u16..).zip(0..count) {
            meter(canvas, area.line(line), (meters, at), self.look);
        }
        let used = u16::try_from(count).unwrap_or(40).saturating_add(1);
        let said = notes.len().min(20);
        for (line, (name, words)) in (used..).zip(notes.iter().take(said)) {
            let line = area.line(line);
            let next = canvas.put(line, name, Ink::new(self.look.text));
            let rest = line.left(next.saturating_sub(line.x).saturating_add(2)).1;
            canvas.put(rest, words, Ink::new(self.look.muted));
        }
        used.saturating_add(u16::try_from(said).unwrap_or(20))
    }

    /// A card as high as what `part` draws in it. Returns its lines.
    fn boxed(
        &self,
        canvas: &mut Canvas,
        area: Area,
        name: &str,
        part: impl Fn(&Self, &mut Canvas, Area) -> u16,
    ) -> u16 {
        let lines = part(self, canvas, area.inside(2, 1));
        if lines == 0 {
            return 0;
        }
        let high = lines.saturating_add(2);
        card(canvas, area.top(high).0, name, self.look);
        high
    }

    /// The large number, and each program below it.
    fn total_of(&self, canvas: &mut Canvas, area: Area, large: bool) -> u16 {
        let lines = self.number(canvas, area, large);
        lines.saturating_add(self.programs(canvas, area.top(lines).1))
    }

    /// Everything below the first line. Returns the lines it took.
    fn body(&self, canvas: &mut Canvas, area: Area, high: u16) -> u16 {
        let y = if area.w >= WIDE {
            let (side, rest) = area.left(SIDE);
            let own = self.total_of(canvas, side.inside(2, 1), true);
            let most = high.saturating_sub(self.low(area.w)).clamp(14, 30);
            // Both cards end on the same line.
            let tall = own.saturating_add(2).max(most);
            card(canvas, side.top(tall).0, "Used", self.look);
            self.days(canvas, rest.left(1).1.top(tall).0);
            tall
        } else {
            let large = high >= 30 && area.w >= 60;
            let own = self.boxed(canvas, area, "Used", |own, canvas, area| {
                own.total_of(canvas, area, large)
            });
            let tall = (high / 3).clamp(10, 16);
            self.days(canvas, area.top(own).1.top(tall).0);
            own.saturating_add(tall)
        };
        let y = y.saturating_add(self.kinds(canvas, area.top(y).1));
        let rest = area.top(y).1;
        if area.w >= TWO {
            let (left, right) = rest.left(rest.w.saturating_sub(56));
            let models = self.boxed(canvas, left, "By model", Self::models);
            let limits = self.boxed(canvas, right.left(1).1, "Limits", Self::limits);
            y.saturating_add(models.max(limits))
        } else {
            let y = y.saturating_add(self.boxed(canvas, rest, "By model", Self::models));
            let limits = area.top(y).1;
            y.saturating_add(self.boxed(canvas, limits, "Limits", Self::limits))
        }
    }

    /// Lines the cards below the chart take, and the head and foot. The chart
    /// has what they leave.
    fn low(&self, wide: u16) -> u16 {
        let count = |n: usize| u16::try_from(n.min(40)).unwrap_or(40).saturating_add(3);
        let usage = self.usage;
        let limits = count(usage.meters.len().saturating_add(usage.notes.len()));
        let models = count(usage.models.len());
        let low = if wide >= TWO {
            models.max(limits)
        } else {
            models.saturating_add(limits)
        };
        low.saturating_add(8)
    }
}

fn count_of(value: f64) -> u64 {
    count(value)
}

/// Dollars on the axis: no cents where they say nothing.
fn dollars(value: f64) -> String {
    let words = usd(value);
    words
        .strip_suffix(".00")
        .map_or(words.clone(), str::to_owned)
}

/// A column against the right edge. Returns the room left of it.
fn right(canvas: &mut Canvas, room: Area, wide: u16, (words, ink): (&str, Ink)) -> Area {
    let (rest, own) = room.left(room.w.saturating_sub(wide));
    canvas.put_right(own, words, ink);
    rest
}

pub fn draw(canvas: &mut Canvas, area: Area, usage: &Usage, look: &Look) {
    let paint = Paint { usage, look };
    canvas.fill(area, look.ground);
    let margin = if area.w >= 60 { 2 } else { 1 };
    let page = area.inside(margin, 0);
    paint.head(canvas, page.line(0));
    let gap = u16::from(area.h >= 16);
    let (rest, mut foot) = page.top(page.h.saturating_sub(1));
    let body = rest.top(gap.saturating_add(1)).1;
    let body = body.top(body.h.saturating_sub(gap)).0;
    if usage.days == 0 {
        canvas.put(body, "Reading what was used…", Ink::new(look.muted));
    } else {
        let mut long = Canvas::new(body.w, LONGEST, look.text, look.ground);
        let whole = long.area;
        let lines = if usage.replies == 0 && usage.programs.is_empty() {
            long.put(
                whole,
                "Nothing was used in this time.",
                Ink::new(look.muted),
            );
            let limits = whole.top(2).1;
            let lines = paint.boxed(&mut long, limits, "Limits", Paint::limits);
            lines.saturating_add(2)
        } else {
            paint.body(&mut long, whole, area.h)
        };
        let below = lines.saturating_sub(body.h);
        usage.below.set(below);
        let top = u16::try_from(usage.top).unwrap_or(below).min(below);
        canvas.show(body, &long, top);
        if below > 0 {
            let words = if top < below { "↓ more" } else { "↑ more" };
            let x = canvas.put_right(foot, words, Ink::new(look.muted));
            foot.w = x.saturating_sub(foot.x).saturating_sub(2);
        }
    }
    let all = [
        Hint("esc", "close", Some(KeyCode::Esc)),
        Hint(
            "tab",
            if usage.tokens { "cost" } else { "tokens" },
            Some(KeyCode::Tab),
        ),
        Hint("←→", if usage.days == 1 { "hour" } else { "day" }, None),
        Hint("1-4", "period", None),
        Hint("r", "refresh", Some(KeyCode::Char('r'))),
    ];
    hints(canvas, foot, &all, look);
}

/// The newest day is zero, so left counts up.
fn mark(usage: &mut Usage, older: bool) {
    let last = usage.periods.len().saturating_sub(1);
    usage.at = match usage.at {
        None => Some(0),
        Some(at) if older => Some(at.saturating_add(1).min(last)),
        Some(at) => at.checked_sub(1),
    };
}

pub fn key(usage: &mut Usage, key: KeyEvent) -> Option<Act> {
    if key
        .modifiers
        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
    {
        return None;
    }
    let below = usize::from(usage.below.get());
    let top = usage.top.min(below);
    match key.code {
        KeyCode::Tab => usage.tokens = !usage.tokens,
        KeyCode::Left => mark(usage, true),
        KeyCode::Right => mark(usage, false),
        KeyCode::Up | KeyCode::Char('k') => usage.top = top.saturating_sub(1),
        KeyCode::Down | KeyCode::Char('j') => usage.top = top.saturating_add(1).min(below),
        KeyCode::PageUp => usage.top = top.saturating_sub(10),
        KeyCode::PageDown | KeyCode::Char(' ') => usage.top = top.saturating_add(10).min(below),
        KeyCode::Home => usage.top = 0,
        KeyCode::End => usage.top = below,
        KeyCode::Esc if usage.at.is_some() => usage.at = None,
        KeyCode::Char('r') => return Some(Act::Days(usage.days.max(1))),
        KeyCode::Char(c @ '1'..='4') => {
            let at = c.to_digit(10)?.saturating_sub(1);
            let range = RANGES.get(usize::try_from(at).ok()?)?;
            usage.at = None;
            return Some(Act::Days(range.2));
        }
        _ => return None,
    }
    Some(Act::Redraw)
}
