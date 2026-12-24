//! The site's side panel as a menu: reasoning levels and the models on show.
use super::{
    FAINT, Step, WORD, act, colors,
    palette::{Group, Line, lines},
};
use crate::{
    Studio,
    controls::{Icon, button, scroll, small},
    models::site::creator,
    theme::Colors,
};
use rune::{Align, El, Side, Tx, col, el, row, text, text_input};

const LEVELS: [&str; 8] = [
    "none",
    "minimal",
    "low",
    "medium",
    "high",
    "xhigh",
    "max",
    "persistent",
];
const OTHERS: usize = 60;

impl Studio {
    /// The menu of models, when it is open over the popup.
    pub(crate) fn slop_over(&self) -> Option<El> {
        let state = &self.selector.slop;
        if !state.menu || !self.slop_shown() {
            return None;
        }
        let list = self.selector.scores.list()?;
        let c = colors(self.data.colors);
        let all = lines(list);
        let on = all.iter().filter(|l| state.on(l)).count();
        let head = row()
            .center_y()
            .gap(7.)
            .child(text("Models").font(super::TITLE).color(c.text))
            .child(text(on.to_string()).font(FAINT).color(c.muted).grow(1.))
            .child(small(
                "slop-reset",
                "Back to the site's choice",
                Icon::Restart,
                c,
                act(Step::Reset),
            ));
        let body = c
            .popover(col().key("slop-menu").w(250.).padding(12.).gap(7.))
            .child(head)
            .child(self.slop_find())
            .child(self.slop_levels())
            .child(self.slop_list(&all));
        let body = body.modal_tx(true, |s: &mut Self, _: &mut Tx| {
            s.selector.slop.menu = false;
        });
        let side = (Side::Bottom, Align::End, 4.);
        Some(self.attach(body, "slop-models", side))
    }

    fn slop_find(&self) -> El {
        let c = colors(self.data.colors);
        let find = &self.selector.slop.find;
        row()
            .h(26.)
            .gap(7.)
            .center_y()
            .border_sides(
                [0., 0., 1., 0.],
                if find.focused { c.muted } else { c.line },
            )
            .child(Icon::Search.draw(12., c.muted))
            .child(
                text_input(find, WORD)
                    .key("slop-find")
                    .single_line()
                    .label("Find models")
                    .placeholder("Find models", c.muted)
                    .color(c.text)
                    .grow(1.)
                    .on_edit(|s: &mut Self| &mut s.selector.slop.find),
            )
    }

    fn slop_levels(&self) -> El {
        let c = colors(self.data.colors);
        let mut words = row().flex_wrap().gap(2.);
        for level in LEVELS {
            let off = self.selector.slop.without.contains(level);
            let word = text(level).font(FAINT);
            let word = if off {
                word.color(c.muted.alpha(0.6)).strike(0, level.len(), None)
            } else {
                word.color(c.text)
            };
            words = words.child(
                button(
                    format!("slop-level-{level}"),
                    if off {
                        "Show this reasoning level"
                    } else {
                        "Leave this reasoning level out"
                    },
                    c,
                    act(Step::Level(level.to_owned())),
                )
                .h(18.)
                .px(3.)
                .child(word),
            );
        }
        col()
            .gap(2.)
            .child(text("Reasoning").font(WORD).color(c.text))
            .child(words)
    }

    fn slop_list(&self, all: &[Line<'_>]) -> El {
        let c = colors(self.data.colors);
        let query = self.selector.slop.find.text.trim().to_lowercase();
        let fits = |l: &&Line<'_>| {
            query.is_empty()
                || format!("{} {}", l.name, l.maker)
                    .to_lowercase()
                    .contains(&query)
        };
        let mut list = scroll("slop-list");
        for (group, title) in [
            (Group::Frontier, "Frontier"),
            (Group::Notable, "Notable"),
            (Group::Other, "Other"),
        ] {
            let rows: Vec<&Line<'_>> = all
                .iter()
                .filter(|l| l.group == group)
                .filter(fits)
                .take(OTHERS)
                .collect();
            if rows.is_empty() {
                continue;
            }
            list = list.child(text(title).font(WORD).color(c.text).py(4.));
            for l in rows {
                list = list.child(line_row(l, self.selector.slop.on(l), c));
            }
        }
        col().h(232.).child(list)
    }
}

fn line_row(l: &Line<'_>, on: bool, c: Colors) -> El {
    let tone = l.color(c.dark());
    let dot = el().w(7.).h(7.).radius(3.5);
    let dot = if on {
        dot.fill(tone)
    } else {
        dot.border(1., tone.alpha(0.7))
    };
    button(
        format!("slop-line-{}", l.key),
        l.name.clone(),
        c,
        act(Step::Toggle(l.key.clone())),
    )
    .w_full()
    .h(24.)
    .px(3.)
    .gap(8.)
    .child(
        row()
            .grow(1.)
            .min_w(0.)
            .gap(8.)
            .center_y()
            .opacity(if on { 1. } else { 0.55 })
            .child(creator(l.maker).mark(l.maker, 12., c))
            .child(text(l.name.clone()).font(WORD).color(c.text).truncate()),
    )
    .child(dot)
}
