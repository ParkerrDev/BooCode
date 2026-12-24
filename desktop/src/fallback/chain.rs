//! Who takes over, from inside the thread: the composer shows the next
//! providers beside the model, and a click opens the chain. Its links are
//! dragged into another order, switched off, or left to the automatic one.
use super::Input;
use crate::{
    Action, Pane, PaneAction, Panel, Studio,
    controls::{CAPTION, Icon, LABEL, TITLE, button, scroll, small, spinning},
    settings::switch,
    theme::Colors,
};
use num_traits::ToPrimitive;
use omarchycode::{
    fallback::{Block, Entry, Mode, Settings},
    ladder::Strategy,
};
use rune::{
    Align, Color, Cursor, Drag, El, LineCap, Phase, Shape, Side, Spring, TextStyle, Tx,
    canvas_with, col, el, row, text,
};
use std::time::{Duration, Instant};

const WIDTH: f32 = 404.;
const LINK: f32 = 54.;
const RING: f32 = 34.;
/// How far each further account sticks out.
const OVERLAP: f32 = 13.;
/// The most providers the chain draws.
const LINKS: usize = 12;
/// The most accounts one provider's pile of marks shows.
const STACK: usize = 4;
/// How long the composer keeps the names it worked out.
const KEPT: Duration = Duration::from_secs(3);
const NAME: TextStyle = TextStyle::new(14., 560.);

/// The accounts the composer shows as next, for one thread and model.
pub(super) struct Next {
    at: Instant,
    key: (Option<i64>, String, Settings),
    names: Vec<Vec<String>>,
}

/// One provider with its accounts, best first.
pub(super) struct Link {
    pub(super) pool: String,
    accounts: Vec<Entry>,
}

impl Link {
    /// The account that would take the turn, or the first one there is.
    fn face(&self) -> Option<&Entry> {
        let mut all = self.accounts.iter();
        let ready = all.clone().find(|e| e.block.is_none());
        let spent = || all.find(|e| matches!(e.block, Some(Block::Spent(_))));
        ready.or_else(spent).or_else(|| self.accounts.first())
    }

    /// The accounts with usage left, other than the one in use.
    fn waiting(&self, current: &str) -> Vec<String> {
        self.accounts
            .iter()
            .filter(|e| e.block.is_none() && e.candidate.account != current)
            .map(|e| e.candidate.account.clone())
            .take(8)
            .collect()
    }

    fn ready(&self) -> usize {
        self.accounts.iter().filter(|e| e.block.is_none()).count()
    }
}

/// What the account's nearest limit has left, in percent.
fn left(entry: &Entry) -> Option<f64> {
    let windows = entry.candidate.windows.iter();
    windows.map(|w| w.left).reduce(f64::min)
}

/// A ring that empties as the nearest limit fills up.
fn ring(part: Option<f64>, color: Color, c: Colors) -> El {
    let part = part.map_or(0., |v| (v / 100.).clamp(0., 1.).to_f32().unwrap_or(0.));
    let rest = c.text.alpha(0.12);
    canvas_with(move |[w, _], _| {
        let (middle, radius) = (w / 2., w / 2. - 1.5);
        let arc = |share: f32| -> Vec<[f32; 2]> {
            (0_u8..=48)
                .map(|n| {
                    let turn = f32::from(n) / 48. * share * std::f32::consts::TAU;
                    [middle + radius * turn.sin(), middle - radius * turn.cos()]
                })
                .collect()
        };
        let shape = Shape::new().stroke(arc(1.), 2.5, rest);
        if part > 0.01 {
            shape.stroke(arc(part), 2.5, color).line(
                [middle, 1.5],
                [middle, 1.5],
                2.5,
                LineCap::Round,
                color,
            )
        } else {
            shape
        }
    })
    .w(RING)
    .h(RING)
}

impl Studio {
    /// The chain for the open thread: the provider it runs on, then the
    /// others in the order they take over.
    pub(super) fn links(&self) -> Vec<Link> {
        let mut links: Vec<Link> = Vec::new();
        for entry in self.current_order().entries.into_iter().take(64) {
            let pool = &entry.candidate.pool;
            match links.iter_mut().find(|l| l.pool == *pool) {
                Some(link) => link.accounts.push(entry),
                None => links.push(Link {
                    pool: pool.clone(),
                    accounts: vec![entry],
                }),
            }
        }
        let home = self.pool_of(&self.active.provider);
        if let Some(at) = links.iter().position(|l| Some(&l.pool) == home.as_ref())
            && let Some(head) = links.get_mut(..=at)
        {
            head.rotate_right(1);
        }
        if self.fallback.carry.is_some() {
            // What is dragged is known by its row, so the rows stay as they
            // were when it was picked up, whatever is read meanwhile.
            let held = &self.fallback.held;
            links.sort_by_key(|l| held.iter().position(|p| *p == l.pool).unwrap_or(LINKS));
        }
        links.truncate(LINKS);
        links
    }

    pub(super) fn skipped(&self, pool: &str) -> bool {
        self.data.fallback.settings.skipped.contains(pool)
    }

    /// The accounts that would take over from the active pane's, provider by
    /// provider: the rest of its own first, then up to two others.
    pub(super) fn next_names(&self) -> Vec<Vec<String>> {
        let key = (
            self.active.target.thread,
            self.active.provider.clone(),
            self.data.fallback.settings.clone(),
        );
        if let Some(kept) = self.fallback.next.borrow().as_ref()
            && kept.key == key
            && kept.at.elapsed() < KEPT
        {
            return kept.names.clone();
        }
        let names: Vec<Vec<String>> = self
            .links()
            .iter()
            .enumerate()
            .filter(|(i, l)| *i == 0 || !self.skipped(&l.pool))
            .map(|(_, l)| l.waiting(&self.active.provider))
            .filter(|names| !names.is_empty())
            .take(3)
            .collect();
        self.fallback.next.replace(Some(Next {
            at: Instant::now(),
            key,
            names: names.clone(),
        }));
        names
    }

    /// One mark per account, tightly packed, so several accounts of one
    /// provider read as one step.
    pub(crate) fn stack(&self, names: &[String], size: f32) -> El {
        let c = self.data.colors;
        let step = size * 0.62;
        let shown = names.len().min(STACK);
        let more = shown.saturating_sub(1).to_f32().unwrap_or(0.);
        let mut pile = el().w(step.mul_add(more, size)).h(size).shrink_by(0.);
        for (i, name) in names.iter().take(shown).enumerate().rev() {
            let left = step * i.to_f32().unwrap_or(0.);
            pile = pile.child(
                row()
                    .pin(Some(left), Some(0.), None, None)
                    .w(size)
                    .h(size)
                    .center()
                    .radius(size / 2.)
                    .fill(c.surface)
                    .child(self.provider_mark(name, size - 3.).opacity(0.8)),
            );
        }
        pile
    }

    /// The button beside the model: what comes next when its usage is out.
    pub(crate) fn fallback_trigger(&self, pane: &Pane) -> El {
        let c = self.data.colors;
        let n = pane.number;
        let off = self.data.fallback.settings.mode == Mode::Off;
        let names = if off || pane.number != self.active.number {
            vec![]
        } else {
            self.next_names()
        };
        let help = if off {
            "Fallback is off. Click to set it up.".to_owned()
        } else if names.is_empty() {
            "Fallback order".to_owned()
        } else {
            let steps: Vec<String> = names.iter().map(|step| step.join(", ")).collect();
            format!("When usage runs out: {}", steps.join(", then "))
        };
        let mut trigger = button(
            format!("pane-{n}/fallback"),
            "Fallback order",
            c,
            Action::InPane(n, PaneAction::Show(Panel::Fallback)),
        )
        .h(28.)
        .px(6.)
        .gap(3.)
        .help(help);
        if names.is_empty() {
            let ink = if off { c.muted.alpha(0.45) } else { c.muted };
            return trigger.child(Icon::Swap.draw(14., ink));
        }
        for step in &names {
            trigger = trigger
                .child(Icon::Chevron.draw(10., c.muted.alpha(0.7)))
                .child(self.stack(step, 16.));
        }
        trigger
    }

    pub fn fallback_panel(&self, width: f32) -> El {
        let c = self.data.colors;
        let mode = self.data.fallback.settings.mode;
        let mut card = c
            .popover(col().key("fallback-panel").w((width - 22.).min(WIDTH)))
            .modal_tx(true, |s: &mut Self, tx| s.dismiss(tx))
            .child(self.chain_head())
            .child(self.mode_tabs());
        if mode == Mode::Automatic {
            card = card.child(row().px(14.).pt(8.).child(strategy_tabs(
                "fallback-strategy",
                Some(self.strategy()),
                c,
                |s| Action::Fallback(Input::Strategy(s)),
            )));
        }
        let card = if mode == Mode::Off {
            card.child(
                text("A message waits for you when its account runs out of usage.")
                    .font(LABEL)
                    .color(c.muted)
                    .wrap()
                    .px(16.)
                    .py(14.),
            )
        } else {
            card.child(self.chain()).child(self.chain_foot(mode))
        };
        self.attach(
            card,
            format!("pane-{}/fallback", self.active.number),
            (Side::Top, Align::Center, 6.),
        )
    }

    fn chain_head(&self) -> El {
        let c = self.data.colors;
        let home = self.pool_of(&self.active.provider);
        let name = home.map_or_else(
            || self.active.provider.clone(),
            |pool| self.pool_title(&pool),
        );
        let refresh = small(
            "fallback-refresh",
            "Work the order out again from fresh scores and usage",
            Icon::Refresh,
            c,
            Action::Fallback(Input::Refresh),
        );
        row()
            .h(44.)
            .pl(16.)
            .pr(9.)
            .center_y()
            .child(
                text(format!("When {name} runs out"))
                    .font(TITLE)
                    .color(c.text)
                    .truncate()
                    .grow(1.)
                    .min_w(0.)
                    .shrink(),
            )
            .child(if self.ordering() {
                row().w(28.).h(28.).center().child(spinning(15., c.muted))
            } else {
                refresh
            })
    }

    fn mode_tabs(&self) -> El {
        let c = self.data.colors;
        let mode = self.data.fallback.settings.mode;
        let mut bar = segments("fallback-modes", c);
        for (value, name, help) in [
            (
                Mode::Automatic,
                "Automatic",
                "The best model with usage left, worked out for every switch",
            ),
            (Mode::Manual, "My order", "The order you drag them into"),
            (Mode::Off, "Off", "Never switch"),
        ] {
            let action = Action::Fallback(Input::Mode(value));
            let key = format!("chain-{value:?}").to_ascii_lowercase();
            bar = bar.child(segment(key, name, value == mode, c, action).help(help));
        }
        row().px(14.).child(bar)
    }

    /// The providers at their places. One that is dragged stays under the
    /// pointer and the others make room for it.
    fn chain(&self) -> El {
        let c = self.data.colors;
        let links = self.links();
        let count = links.len().to_f32().unwrap_or(1.);
        let mut order: Vec<(usize, &Link)> = links.iter().enumerate().collect();
        if let Some((from, to, _)) = self.fallback.carry
            && from < order.len()
            && to < order.len()
        {
            let taken = order.remove(from);
            order.insert(to, taken);
        }
        let mut rows = el().w_full().h(LINK * count + 8.).child(
            el().absolute(14. + 22. + RING / 2. - 1., LINK / 2.)
                .w(2.)
                .h(LINK * (count - 1.).max(0.))
                .fill(c.text.alpha(0.12)),
        );
        let mut carried = None;
        let mut number = 0_u8;
        for (place, (i, link)) in order.into_iter().enumerate() {
            let live = link.ready() > 0 && !self.skipped(&link.pool);
            let place_number = (place > 0 && live).then(|| {
                number = number.saturating_add(1);
                number
            });
            let lift = self.fallback.carry.filter(|(from, ..)| *from == i);
            let row = self.link_row((i, links.len()), link, place_number, lift.is_some());
            let top = lift.map_or_else(
                || LINK * place.to_f32().unwrap_or(0.),
                |(from, _, by)| {
                    LINK.mul_add(from.to_f32().unwrap_or(0.), by)
                        .clamp(0., LINK * (count - 1.).max(0.))
                },
            );
            let row = row.pin(Some(6.), Some(4. + top), Some(6.), None);
            if lift.is_some() {
                carried = Some(row.frame_motion(Spring::NONE));
            } else {
                rows = rows.child(row);
            }
        }
        let tall = LINK.mul_add(count, 8.).min(LINK * 6.5);
        let list = scroll("fallback-chain").child(rows.children(carried));
        col().h(tall).my(4.).child(list)
    }

    fn link_row(
        &self,
        (i, count): (usize, usize),
        link: &Link,
        number: Option<u8>,
        carried: bool,
    ) -> El {
        let c = self.data.colors;
        let Some(face) = link.face() else {
            return el();
        };
        let home = i == 0;
        let skipped = self.skipped(&link.pool) && !home;
        let dim = skipped || link.ready() == 0;
        let fill = if carried {
            c.surface.mix(c.text, 0.09)
        } else if home {
            c.text.alpha(0.05)
        } else {
            Color::TRANSPARENT
        };
        let base = row()
            .key(format!("link-{}", link.pool))
            .h(LINK - 4.)
            .center_y()
            .gap(10.)
            .pr(10.)
            .radius(c.soft(9.))
            .fill(fill)
            .hover_group()
            .child(if home {
                row().w(20.).shrink_by(0.)
            } else {
                self.link_grip(i, count)
            })
            .child(self.link_rings(link, face, dim))
            .child(
                col()
                    .grow(1.)
                    .w(0.)
                    .min_w(0.)
                    .gap(1.)
                    .opacity(if dim { 0.5 } else { 1. })
                    .child(self.link_title(link, face, number))
                    .child(
                        text(Self::link_facts(link, face, skipped))
                            .font(CAPTION)
                            .color(c.muted)
                            .truncate()
                            .help(face.reason.clone()),
                    ),
            );
        if home {
            return base.child(text("Now").font(CAPTION).color(c.muted));
        }
        base.child(self.link_switch(&link.pool, skipped))
    }

    /// Whether a provider takes part at all.
    fn link_switch(&self, pool: &str, skipped: bool) -> El {
        let c = self.data.colors;
        let words = if skipped {
            "Use as a fallback"
        } else {
            "Leave out"
        };
        button(
            format!("skip-{pool}"),
            words,
            c,
            Action::Fallback(Input::Skip(pool.to_owned())),
        )
        .px(0.)
        .h(28.)
        .hover(Color::TRANSPARENT)
        .help(words)
        .child(switch(c, !skipped))
    }

    /// A ring per account, the one that goes first in front.
    fn link_rings(&self, link: &Link, face: &Entry, dim: bool) -> El {
        let name = &face.candidate.account;
        let rest = link
            .accounts
            .iter()
            .filter(|e| e.candidate.account != *name);
        let mut all: Vec<&Entry> = vec![face];
        all.extend(rest.take(STACK.saturating_sub(1)));
        let more = all.len().saturating_sub(1).to_f32().unwrap_or(0.);
        let mut pile = el().w(OVERLAP.mul_add(more, RING)).h(RING).shrink_by(0.);
        for (i, entry) in all.iter().enumerate().rev() {
            let left = OVERLAP * i.to_f32().unwrap_or(0.);
            let spent = dim || entry.block.is_some();
            pile = pile.child(
                self.link_ring(entry, spent)
                    .pin(Some(left), Some(0.), None, None),
            );
        }
        pile
    }

    fn link_ring(&self, face: &Entry, dim: bool) -> El {
        let c = self.data.colors;
        let part = left(face);
        let tone = match part {
            Some(v) if v < 30. => Color::srgb(0x00e0_a43a),
            _ => Color::srgb(0x004f_c27a),
        };
        row()
            .w(RING)
            .h(RING)
            .shrink_by(0.)
            .center()
            .radius(RING / 2.)
            .fill(c.surface)
            .opacity(if dim { 0.55 } else { 1. })
            .child(ring(part, tone, c).absolute(0., 0.))
            .child(self.provider_mark(&face.candidate.account, 15.))
    }

    fn link_title(&self, link: &Link, face: &Entry, number: Option<u8>) -> El {
        let c = self.data.colors;
        let mut title = row().center_y().gap(6.).min_w(0.).child(
            text(self.pool_title(&link.pool))
                .font(NAME)
                .color(c.text)
                .shrink_by(0.),
        );
        let model = &face.candidate.label;
        if !model.is_empty() {
            let effort = face.candidate.effort.as_deref();
            let effort = effort.map_or_default(|v| format!(" {}", crate::picker::effort_label(v)));
            title = title.child(
                text(format!("{model}{effort}"))
                    .font(LABEL)
                    .color(c.muted)
                    .truncate()
                    .min_w(0.)
                    .shrink(),
            );
        }
        if let Some(n) = number {
            let word = match n {
                1 => "next",
                2 => "then",
                _ => "",
            };
            if !word.is_empty() {
                title = title.child(
                    row()
                        .h(15.)
                        .px(5.)
                        .radius(c.soft(4.))
                        .center_y()
                        .shrink_by(0.)
                        .fill(c.text.alpha(0.09))
                        .child(text(word).font(CAPTION).color(c.muted)),
                );
            }
        }
        title
    }

    /// Accounts, index and the nearest limit, in one short line.
    fn link_facts(link: &Link, face: &Entry, skipped: bool) -> String {
        if skipped {
            return "Left out".into();
        }
        let now = crate::limits::now();
        let mut facts = Vec::new();
        match face.block {
            Some(Block::Spent(until)) => {
                let back = until.and_then(|at| omarchycode::fallback::span(at, now));
                facts.push(back.map_or_else(
                    || "Out of usage".to_owned(),
                    |wait| format!("Out of usage, back in {wait}"),
                ));
            }
            Some(block) => facts.push(
                match block {
                    Block::SignedOut => "Signed out",
                    Block::Disabled => "Turned off",
                    Block::Offline => "Offline",
                    _ => "Not checked: drag it to use it",
                }
                .to_owned(),
            ),
            None => {
                if let Some(score) = face.candidate.score {
                    facts.push(format!("Index {score:.0}"));
                }
                facts.push(face.candidate.tightest(now).map_or_else(
                    || "no limit known".to_owned(),
                    |w| format!("{:.0}% of {} left", w.left, w.label),
                ));
            }
        }
        let all = link.accounts.len();
        if all > 1 && link.ready() > 0 {
            facts.push(format!("{} of {all} accounts ready", link.ready()));
        }
        facts.join(" · ")
    }

    fn link_grip(&self, i: usize, count: usize) -> El {
        let c = self.data.colors;
        row()
            .key(format!("link-{i}-grip"))
            .label("Drag to another place")
            .w(20.)
            .h(LINK - 4.)
            .shrink_by(0.)
            .center()
            .hit()
            .cursor(Cursor::Pointer)
            .child(Icon::Grip.draw(14., c.muted).group_opacity(0.35, 1.))
            .on_drag(move |s: &mut Self, d: &mut Drag, tx: &mut Tx| {
                let place = i.to_f32().unwrap_or(0.) + d.dy / LINK;
                let to = (1..count.min(LINKS))
                    .rev()
                    .find(|n| n.to_f32().unwrap_or(0.) <= place.round())
                    .unwrap_or(1);
                let input = match (d.phase, d.cancelled()) {
                    (Phase::Up, false) => Input::Drop(i, to),
                    (Phase::Up, true) => Input::Drop(i, i),
                    _ => Input::Carry(i, to, d.dy),
                };
                s.act(Action::Fallback(input), tx);
            })
    }

    fn chain_foot(&self, mode: Mode) -> El {
        let c = self.data.colors;
        let words = if mode == Mode::Automatic {
            "Drag a provider to make this your own order."
        } else {
            "Accounts of one provider are used up before the next one."
        };
        row().px(16.).pb(11.).child(
            text(words)
                .font(CAPTION)
                .color(c.muted.alpha(0.85))
                .truncate(),
        )
    }

    /// A provider is on its way to another place.
    pub(super) fn carry_link(&mut self, from: usize, to: usize, by: f32) {
        if self.fallback.carry.is_none() {
            self.fallback.held = self.links().into_iter().map(|l| l.pool).collect();
        }
        self.fallback.carry = Some((from, to, by));
    }

    /// A provider was let go of at a new place, which makes the order the
    /// user's own. The provider in use keeps its place in it.
    pub(super) fn drop_link(&mut self, from: usize, to: usize) {
        let mut links = self.links();
        self.fallback.carry = None;
        self.fallback.held.clear();
        if from == to || from == 0 || to == 0 || from >= links.len() || to >= links.len() {
            return;
        }
        let taken = links.remove(from);
        links.insert(to, taken);
        let mut settings = self.data.fallback.settings.clone();
        settings.mode = Mode::Manual;
        settings.accounts = links
            .into_iter()
            .flat_map(|l| l.accounts)
            .filter(|e| e.block != Some(Block::Unchecked))
            .map(|e| e.candidate.account)
            .collect();
        // Shown at once. The saved order follows when the store has it.
        self.data.fallback.settings = settings.clone();
        self.write(crate::Change::FallbackOrder(settings));
    }
}

/// The frame of a row of choices of which one is on.
pub(crate) fn segments(key: &'static str, c: Colors) -> El {
    row()
        .key(key)
        .grow(1.)
        .padding(2.)
        .gap(2.)
        .radius(c.soft(9.))
        .fill(c.text.alpha(0.06))
}

pub(crate) fn segment(key: String, name: &'static str, on: bool, c: Colors, action: Action) -> El {
    let item = button(key, name, c, action)
        .grow(1.)
        .w(0.)
        .h(25.)
        .px(4.)
        .center()
        .radius(c.soft(7.));
    let item = if on {
        item.fill(c.text.alpha(0.11))
    } else {
        item
    };
    item.child(
        text(name)
            .font(LABEL)
            .color(if on { c.text } else { c.muted }),
    )
}

/// What the automatic order favors. Presets and the fallback share it.
pub(crate) fn strategy_tabs(
    key: &'static str,
    current: Option<Strategy>,
    c: Colors,
    action: impl Fn(Strategy) -> Action,
) -> El {
    let mut bar = segments(key, c);
    for strategy in Strategy::ALL {
        let on = current == Some(strategy);
        bar = bar.child(
            segment(
                format!("{key}-{strategy:?}").to_ascii_lowercase(),
                strategy.label(),
                on,
                c,
                action(strategy),
            )
            .help(strategy.about()),
        );
    }
    bar
}
