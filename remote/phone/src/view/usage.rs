//! Usage, as T3 Code shows it: what is left, and what was spent.
use super::{
    Icon, Room, Style,
    apple::{BAR, Bar, Group, Item},
    figures, scroll, viewport,
};
use crate::{
    State,
    aside::{RANGES, Section},
    pocket::{Limits, Quota, Share, Speed, Spend, Usage},
};
use num_traits::ToPrimitive;
use rune::{Color, El, LineCap, Shape, canvas_with, col, el, row};

const SECTIONS: [(Section, &str); 3] = [
    (Section::Cost, "Cost"),
    (Section::Tokens, "Tokens"),
    (Section::Limits, "Limits"),
];
const CHART: f32 = 158.;

fn real(n: u64) -> f64 {
    n.to_f64().unwrap_or_default()
}

fn share(part: f64, all: f64) -> f32 {
    if all > 0. {
        (part / all).clamp(0., 1.).to_f32().unwrap_or_default()
    } else {
        0.
    }
}

fn plural(count: u64, one: &str) -> String {
    let s = if count == 1 { "" } else { "s" };
    format!("{} {one}{s}", figures::tokens(count))
}

/// What a bar shows: what is left, and where an even pace would be.
#[derive(Clone, Copy)]
struct Gauge {
    left: f32,
    even: Option<f32>,
    ink: Color,
    hatch: Color,
    tick: Color,
}

impl Gauge {
    fn draw(self, w: f32, h: f32) -> Shape {
        let mut shape = Shape::new();
        for step in 0..200_u8 {
            let x = f32::from(step).mul_add(5., -h);
            if x > w {
                break;
            }
            shape = shape.line([x, h], [x + h, 0.], 1., LineCap::Butt, self.hatch);
        }
        let fill = w * self.left;
        if fill > 0.5 {
            shape = shape.rect([0., 0., fill, h], self.ink);
        }
        if let Some(even) = self.even {
            let x = (w * even).clamp(1.5, w - 1.5);
            shape = shape
                .rect([x - 3., 0., 6., h], self.hatch.alpha(1.))
                .rect([x - 1., 0., 2., h], self.tick);
        }
        shape
    }
}

impl Style<'_> {
    pub fn usage(&self, s: &State, room: Room) -> El {
        let picker = self.segments("usage", &SECTIONS, s.aside.section, |s, section, _| {
            s.aside.section = section;
        });
        if self.native.is_some() {
            let head = room.top + BAR + 44.;
            let bars = col()
                .w_full()
                .child(self.nav("home/nav", &usage_bar(s)))
                .child(col().w_full().px(16.).child(picker));
            let page = self.under(room, head + 10., self.usage_list(s, room, head + 12.), bars);
            return self.tabbed(s, room, page);
        }
        let head = self.head("Usage").child(self.round(
            "usage-refresh",
            "Refresh",
            Icon::Refresh,
            |s, _| s.load_usage(),
        ));
        let page = col()
            .w_full()
            .h_full()
            .pt(room.top)
            .child(head)
            .child(col().w_full().px(16.).pt(12.).pb(4.).child(picker))
            .child(self.usage_list(s, room, 10.));
        self.tabbed(s, room, page)
    }

    fn usage_list(&self, s: &State, room: Room, top: f32) -> El {
        let list = scroll("usage-list", false)
            .px(16.)
            .pt(top)
            .pb(room.bottom + 90.)
            .gap(14.);
        viewport(match &s.aside.usage {
            None => list.child(self.nothing(Icon::Usage, "Loading…")),
            Some(usage) if s.aside.section == Section::Limits => {
                if usage.limits.is_empty() {
                    list.child(self.nothing(Icon::Usage, "No limits reported yet"))
                } else {
                    list.children(usage.limits.iter().map(|l| self.limits(l)))
                }
            }
            Some(usage) => list
                .children(self.native.is_none().then(|| self.ranges(s)))
                .child(self.spent(s, usage))
                .child(self.totals(usage)),
        })
    }

    fn ranges(&self, s: &State) -> El {
        let all: Vec<(usize, &'static str)> = RANGES
            .iter()
            .enumerate()
            .map(|(i, (_, name))| (i, *name))
            .collect();
        self.segments("range", &all, s.aside.range, |s, range, _| {
            pick_range(s, range);
        })
    }

    fn sheet_card(&self) -> El {
        col()
            .w_full()
            .padding(16.)
            .gap(14.)
            .radius(24.)
            .fill(self.group)
    }

    fn limits(&self, limits: &Limits) -> El {
        let mut head = row()
            .w_full()
            .gap(10.)
            .center_y()
            .child(self.mark(&limits.command, 21.))
            .child(self.words(&limits.title, 17., 600.).grow(1.));
        if limits.credits > 0 {
            let name = if limits.credits == 1 {
                "1 reset".into()
            } else {
                format!("{} resets", limits.credits)
            };
            head = head.child(
                row()
                    .h(26.)
                    .px(10.)
                    .gap(6.)
                    .center_y()
                    .radius(13.)
                    .fill(self.blue.alpha(0.13))
                    .child(Icon::Ticket.draw(14., self.blue))
                    .child(self.words(name, 13., 600.).color(self.blue)),
            );
        }
        let mut card = self.sheet_card().child(head);
        if limits.quotas.is_empty() {
            let note = match limits.note.as_str() {
                "" => "No reading yet",
                note => note,
            };
            card = card.child(self.note(note));
        }
        let mut number = 0_usize;
        for quota in &limits.quotas {
            card = card.child(self.quota(limits, quota, &mut number));
        }
        card
    }

    fn quota(&self, limits: &Limits, quota: &Quota, number: &mut usize) -> El {
        let head = row()
            .w_full()
            .center_y()
            .child(self.words(&quota.label, 16., 500.).grow(1.))
            .child(self.words(format!("{:.0}% left", quota.left), 16., 500.));
        let block = col().w_full().gap(7.).child(head);
        let ink = self.limit_ink(&limits.command);
        if quota.accounts.len() < 2 {
            let gauge = self.gauge(quota.left, quota.even, ink);
            return block.child(bar(gauge, 9.)).child(self.pace(quota));
        }
        let mut cells = row().w_full().gap(4.);
        let mut rows = Vec::new();
        for account in quota.accounts.iter().take(12) {
            *number = number.saturating_add(1);
            let gauge = self.gauge(account.left, quota.even, ink);
            cells = cells.child(
                el().grow(1.)
                    .flex_basis(0.)
                    .h(26.)
                    .child(bar(gauge, 26.).radius(5.))
                    .child(
                        row()
                            .h(26.)
                            .center()
                            .child(self.words(number.to_string(), 13., 600.))
                            .pin(Some(0.), Some(0.), Some(0.), None),
                    ),
            );
            rows.push(self.account(*number, account));
        }
        block
            .child(self.pace(quota))
            .child(cells)
            .child(col().w_full().pt(6.).gap(12.).children(rows))
    }

    fn gauge(&self, left: f64, even: Option<f64>, ink: Color) -> Gauge {
        Gauge {
            left: share(left, 100.),
            even: even.map(|e| share(e, 100.)),
            ink,
            hatch: if self.dark {
                self.line.mix(self.text, 0.1)
            } else {
                Color::srgb(0x00dd_dde0)
            },
            tick: self.text,
        }
    }

    /// T3 Code draws Claude's limits in its orange and the rest in gray.
    fn limit_ink(&self, command: &str) -> Color {
        if command.rsplit('/').next() == Some("claude") {
            Color::srgb(0x00d9_8a70)
        } else {
            Color::srgb(if self.dark { 0x0070_7074 } else { 0x00b4_b4b6 })
        }
    }

    /// What comes back next, and how the spending goes.
    fn pace(&self, quota: &Quota) -> El {
        let mut line = row().w_full().gap(5.).center_y();
        if let Some((gain, when)) = &quota.returns {
            line = line
                .child(Icon::Refresh.draw(12., self.muted))
                .child(self.small(format!("+{gain:.0}% in {when}")));
        }
        line = line.child(el().grow(1.));
        let speed = match quota.speed {
            Some(Speed::Ahead) => "Ahead of pace",
            Some(Speed::Even) => "On pace",
            Some(Speed::Under) => "Under pace",
            None => return line,
        };
        line.child(self.small(speed))
    }

    fn account(&self, number: usize, account: &Share) -> El {
        let badge = el()
            .w(20.)
            .h(20.)
            .center()
            .radius(5.)
            .fill(self.track)
            .child(self.words(number.to_string(), 12., 600.));
        let mut line = row()
            .w_full()
            .gap(9.)
            .center_y()
            .child(badge)
            .child(
                self.words(&account.name, 15., 400.)
                    .grow(1.)
                    .min_w(0.)
                    .shrink()
                    .max_lines(1)
                    .truncate(),
            )
            .child(self.words(format!("{:.0}%", account.left), 15., 500.));
        if let Some(when) = &account.resets {
            line = line
                .child(Icon::Refresh.draw(12., self.muted))
                .child(self.small(when));
        }
        line
    }

    fn color(&self, command: &str) -> Color {
        match command.rsplit('/').next().unwrap_or(command) {
            "codex" => self.text,
            "claude" => Color::srgb(0x00d9_7757),
            "opencode" => Color::srgb(0x005b_9bbd),
            "agy" => Color::srgb(0x008c_7bd1),
            "muse" => Color::srgb(0x0008_66ff),
            "grok" => self.text.mix(self.group, 0.28),
            _ => self.text.mix(self.group, 0.5),
        }
    }

    fn spent(&self, s: &State, usage: &Usage) -> El {
        let cost = s.aside.section == Section::Cost;
        let value = |spend: &Spend| {
            if cost {
                spend.cost.unwrap_or_default()
            } else {
                real(spend.tokens)
            }
        };
        let total: f64 = usage.spend.iter().map(value).sum();
        let title = if cost {
            figures::usd(total)
        } else {
            figures::tokens(
                usage
                    .spend
                    .iter()
                    .map(|p| p.tokens)
                    .fold(0, u64::saturating_add),
            )
        };
        let mut spend: Vec<&Spend> = usage.spend.iter().collect();
        spend.sort_by(|a, b| value(b).total_cmp(&value(a)));
        let ends = |i: Option<&String>| self.small(i.map_or_default(|p| figures::period_label(p)));
        let mut card = self
            .sheet_card()
            .child(
                col()
                    .w_full()
                    .child(self.words(title, 30., 700.))
                    .child(self.small(plural(usage.threads, "thread"))),
            )
            .child(self.chart(&spend, usage.periods.len(), cost))
            .child(
                row()
                    .w_full()
                    .justify_between()
                    .child(ends(usage.periods.first()))
                    .child(ends(usage.periods.last())),
            );
        for spend in spend {
            card = card.child(self.provider(s, spend, share(value(spend), total)));
        }
        card
    }

    fn chart(&self, spend: &[&Spend], count: usize, cost: bool) -> El {
        let bars: Vec<(Color, Vec<f64>)> = spend
            .iter()
            .map(|p| {
                let values = p.series.iter().take(count);
                (
                    self.color(&p.command),
                    values
                        .map(|(t, c)| if cost { *c } else { real(*t) })
                        .collect(),
                )
            })
            .collect();
        let tall = (0..count)
            .map(|i| bars.iter().filter_map(|(_, v)| v.get(i)).sum::<f64>())
            .fold(0., f64::max);
        let base = self.line;
        canvas_with(move |[w, h], _| {
            let step = w / count.max(1).to_f32().unwrap_or(1.);
            let wide = (step * 0.7).min(26.);
            let mut shape = Shape::new().rect([0., h - 1., w, 1.], base);
            for i in 0..count {
                let x = (step - wide).mul_add(0.5, i.to_f32().unwrap_or_default() * step);
                let mut floor = h;
                for (color, values) in &bars {
                    let part = share(values.get(i).copied().unwrap_or_default(), tall) * h;
                    if part > 0.3 {
                        floor -= part;
                        shape = shape.rounded_rect([x, floor, wide, part], 1.5, *color);
                    }
                }
            }
            shape
        })
        .w_full()
        .h(CHART)
    }

    fn provider(&self, s: &State, spend: &Spend, part: f32) -> El {
        let name =
            s.ws.desk
                .commands
                .iter()
                .find(|(_, command)| **command == spend.command)
                .map_or(spend.command.as_str(), |(name, _)| name.as_str());
        let under = format!(
            "{} · {}",
            figures::percent(f64::from(part)),
            plural(spend.threads, "thread")
        );
        let names = col()
            .grow(1.)
            .min_w(0.)
            .shrink()
            .child(self.words(name, 16., 500.).max_lines(1).truncate())
            .child(
                row()
                    .gap(6.)
                    .center_y()
                    .child(
                        el().w(7.)
                            .h(7.)
                            .radius(3.5)
                            .fill(self.color(&spend.command)),
                    )
                    .child(self.small(under)),
            );
        let cost = spend.cost.map_or_else(|| "Unpriced".into(), figures::usd);
        row()
            .w_full()
            .gap(11.)
            .center_y()
            .child(self.mark(&spend.command, 21.))
            .child(names)
            .child(
                col()
                    .items_end()
                    .child(self.words(figures::tokens(spend.tokens), 16., 500.))
                    .child(self.small(cost)),
            )
    }

    fn totals(&self, usage: &Usage) -> El {
        let all = usage
            .fresh
            .saturating_add(usage.cached)
            .saturating_add(usage.output);
        let facts = [
            ("Processed tokens", all),
            ("Cached", usage.cached),
            ("New input", usage.fresh),
            ("Output", usage.output),
            ("Replies", usage.replies),
            ("Without a price", usage.unpriced),
        ];
        let mut card = self.sheet_card();
        for pair in facts.chunks(2) {
            card = card.child(row().w_full().children(pair.iter().map(|(name, value)| {
                col()
                    .grow(1.)
                    .flex_basis(0.)
                    .child(self.small(*name))
                    .child(self.words(figures::tokens(*value), 20., 500.))
            })));
        }
        col().w_full().child(self.heading("Totals")).child(card)
    }
}

fn bar(gauge: Gauge, height: f32) -> El {
    canvas_with(move |[w, h], _| gauge.draw(w, h))
        .w_full()
        .h(height)
        .clip_rounded(3.)
}

fn pick_range(s: &mut State, range: usize) {
    s.aside.range = range;
    s.load_usage();
}

/// How far back the numbers go is a menu in the bar. Limits have no past.
fn usage_bar(s: &State) -> Bar {
    let mut trailing = Vec::new();
    if s.aside.section != Section::Limits {
        let days = RANGES.iter().enumerate().map(|(at, (_, name))| {
            Item::new(format!("range-{name}"), *name, move |s, _| {
                pick_range(s, at);
            })
            .when("ticked", at == s.aside.range)
        });
        let name = RANGES.get(s.aside.range).map_or("", |(_, name)| *name);
        trailing.push(
            Item::still("range", name)
                .titled()
                .menu(vec![Group::of(days)]),
        );
    }
    let again = Item::new("usage-refresh", "Refresh", |s, _| s.load_usage());
    trailing.push(again.icon(Icon::Refresh));
    Bar {
        title: "Usage".into(),
        trailing,
        ..Bar::default()
    }
}
