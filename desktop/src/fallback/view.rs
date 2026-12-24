//! The order in words: Settings, Usage limits shows who takes over and why,
//! and a thread shows what it switched to.
use super::Input;
use crate::{
    Action, Studio,
    controls::{BODY, CAPTION, Icon, LABEL, TITLE, button, small},
};
use omarchycode::fallback::{Entry, Mode, Note, Order};
use rune::{El, TextStyle, col, el, row, text};

const NUMBER: TextStyle = TextStyle::new(12., 560.);

fn told(mode: Mode) -> &'static str {
    match mode {
        Mode::Automatic => {
            "When an account runs out of usage, BooCode continues on another account of the same provider. When they are all out, it goes to the best provider left, by model intelligence and usage left. It never switches while an agent works."
        }
        Mode::Manual => {
            "When an account runs out of usage, BooCode continues on another account of the same provider. When they are all out, it goes to the next provider in your order."
        }
        Mode::Off => "When an account runs out of usage, the message waits for you.",
    }
}

impl Studio {
    /// The fallback section of the usage limits page.
    pub fn fallback_section(&self) -> El {
        let c = self.data.colors;
        let mode = self.data.fallback.settings.mode;
        let mut bar = row()
            .key("fallback-mode")
            .label("Who takes over")
            .padding(2.)
            .gap(2.)
            .radius(c.soft(9.))
            .fill(c.text.alpha(0.06));
        for (value, name) in [
            (Mode::Automatic, "Automatic"),
            (Mode::Manual, "My order"),
            (Mode::Off, "Off"),
        ] {
            let active = value == mode;
            let mut item = button(
                format!("fallback-{value:?}").to_ascii_lowercase(),
                name,
                c,
                Action::Fallback(Input::Mode(value)),
            )
            .h(26.)
            .px(10.)
            .radius(c.soft(7.));
            if active {
                item = item.fill(c.background).border(1., c.line);
            }
            bar = bar.child(item.child(text(name).font(LABEL).color(if active {
                c.text
            } else {
                c.muted
            })));
        }
        let mut section = col()
            .key("fallback-section")
            .pt(14.)
            .gap(10.)
            .child(
                row()
                    .center_y()
                    .gap(8.)
                    .child(Icon::Swap.draw(18., c.muted))
                    .child(text("Fallback").font(TITLE).color(c.text))
                    .child(el().grow(1.))
                    .child(bar),
            )
            .child(text(told(mode)).font(BODY).color(c.muted).wrap());
        if mode == Mode::Off {
            return section;
        }
        let order = self.current_order();
        if let Some(note) = &order.note {
            section = section.child(text(note.clone()).font(CAPTION).color(c.muted).wrap());
        }
        section.child(self.order_card(&order, mode == Mode::Manual))
    }

    fn order_card(&self, order: &Order, manual: bool) -> El {
        let c = self.data.colors;
        let mut card = col()
            .key("fallback-order")
            .w_full()
            .radius(c.soft(12.))
            .border(1., c.line.alpha(0.6))
            .py(4.);
        let mut pools: Vec<Vec<&Entry>> = vec![];
        for entry in order.entries.iter().take(64) {
            match pools.last_mut() {
                Some(pool)
                    if pool
                        .first()
                        .is_some_and(|e| e.candidate.pool == entry.candidate.pool) =>
                {
                    pool.push(entry);
                }
                _ => pools.push(vec![entry]),
            }
        }
        let last = pools.len().saturating_sub(1);
        let mut place = 0_u32;
        for (at, pool) in pools.iter().enumerate() {
            let number = pool.iter().any(|e| e.block.is_none()).then(|| {
                place = place.saturating_add(1);
                place
            });
            let ends = manual.then_some((at == 0, at == last));
            card = match pool.as_slice() {
                [only] => card.child(self.order_row(only, number, ends)),
                _ => card.child(self.pool_order(pool, number, ends)),
            };
        }
        card
    }

    fn order_number(&self, number: Option<u32>) -> El {
        row().w(16.).center().shrink_by(0.).child(
            text(number.map_or_else(String::new, |n| n.to_string()))
                .font(NUMBER)
                .color(self.data.colors.muted),
        )
    }

    /// The buttons that move a provider. The name is any of its accounts.
    fn order_steps(&self, mut line: El, name: &str, ends: Option<(bool, bool)>) -> El {
        let c = self.data.colors;
        let Some((first, last)) = ends else {
            return line;
        };
        for (key, label, icon, input, off) in [
            (
                "up",
                "Move up",
                Icon::Up,
                Input::Earlier(name.to_owned()),
                first,
            ),
            (
                "down",
                "Move down",
                Icon::Down,
                Input::Later(name.to_owned()),
                last,
            ),
        ] {
            let step = small(
                format!("fallback-{key}-{name}"),
                label,
                icon,
                c,
                Action::Fallback(input),
            );
            line = line.child(step.disabled(off));
        }
        line
    }

    /// A provider with several accounts. They are used up from the top before
    /// the next provider is.
    fn pool_order(&self, pool: &[&Entry], number: Option<u32>, ends: Option<(bool, bool)>) -> El {
        let c = self.data.colors;
        let Some(head) = pool.first().map(|e| &e.candidate) else {
            return el();
        };
        let ready = pool.iter().filter(|e| e.block.is_none()).count();
        let title = row()
            .w_full()
            .min_h(40.)
            .px(12.)
            .gap(10.)
            .center_y()
            .child(self.order_number(number))
            .child(self.provider_mark(&head.account, 18.))
            .child(
                text(self.pool_title(&head.pool))
                    .font(TITLE)
                    .color(if number.is_some() { c.text } else { c.muted }),
            )
            .child(
                text(format!("{ready} of {} accounts ready", pool.len()))
                    .font(CAPTION)
                    .color(c.muted)
                    .grow(1.)
                    .w(0.)
                    .min_w(0.)
                    .truncate(),
            );
        let mut card = col()
            .key(format!("fallback-pool-{}", head.pool))
            .w_full()
            .pb(4.)
            .child(self.order_steps(title, &head.account, ends));
        for entry in pool {
            card = card.child(
                col()
                    .key(format!("fallback-{}", entry.candidate.account))
                    .w_full()
                    .py(4.)
                    .gap(1.)
                    .child(self.order_title(entry, entry.block.is_none()))
                    .child(self.order_reason(entry))
                    .pl(66.)
                    .pr(12.),
            );
        }
        card
    }

    fn order_reason(&self, entry: &Entry) -> El {
        text(entry.reason.clone())
            .font(CAPTION)
            .color(self.data.colors.muted)
            .wrap()
    }

    /// One account: its place, model, and why it sits there. `ends` says
    /// whether it is first or last, when the user moves the rows.
    fn order_row(&self, entry: &Entry, number: Option<u32>, ends: Option<(bool, bool)>) -> El {
        let name = &entry.candidate.account;
        let line = row()
            .key(format!("fallback-{name}"))
            .w_full()
            .min_h(46.)
            .px(12.)
            .py(6.)
            .gap(10.)
            .center_y()
            .child(self.order_number(number))
            .child(self.provider_mark(name, 18.))
            .child(
                col()
                    .grow(1.)
                    .w(0.)
                    .min_w(0.)
                    .gap(1.)
                    .child(self.order_title(entry, number.is_some()))
                    .child(self.order_reason(entry)),
            );
        self.order_steps(line, name, ends)
    }

    /// The account, its model, and whether the open thread runs on it.
    fn order_title(&self, entry: &Entry, usable: bool) -> El {
        let c = self.data.colors;
        let candidate = &entry.candidate;
        let name = &candidate.account;
        let tone = if usable { c.text } else { c.muted };
        let mut title = row().center_y().gap(6.).min_w(0.).child(
            text(name.clone())
                .font(TITLE)
                .color(tone)
                .truncate()
                .min_w(0.)
                .shrink(),
        );
        if !candidate.label.is_empty() {
            title = title.child(
                text(candidate.label.clone())
                    .font(LABEL)
                    .color(c.muted)
                    .truncate()
                    .min_w(0.)
                    .shrink(),
            );
        }
        if *name == self.active.provider {
            title = title.child(
                row()
                    .h(16.)
                    .px(6.)
                    .radius(c.soft(5.))
                    .center_y()
                    .fill(c.text.alpha(0.08))
                    .shrink_by(0.)
                    .child(text("In use").font(CAPTION).color(c.muted)),
            );
        }
        title
    }

    /// What the thread switched to, after the message with this id.
    pub fn switches_after(&self, thread: i64, message: i64) -> Vec<El> {
        self.data
            .histories
            .get(&thread)
            .into_iter()
            .flat_map(|h| &h.switches)
            .filter(|n| n.after == message)
            .take(16)
            .map(|n| self.switch_note(n))
            .collect()
    }

    fn switch_note(&self, note: &Note) -> El {
        let c = self.data.colors;
        row()
            .key(format!("switch-{}", note.id))
            .label(note.body.clone())
            .w_full()
            .max_w(self.column_width())
            .px(10.)
            .py(8.)
            .gap(8.)
            .radius(c.soft(10.))
            .fill(c.text.alpha(0.05))
            .child(Icon::Swap.draw(16., c.muted))
            .child(
                text(note.body.clone())
                    .font(LABEL)
                    .color(c.text)
                    .grow(1.)
                    .w(0.)
                    .min_w(0.)
                    .wrap(),
            )
    }
}
