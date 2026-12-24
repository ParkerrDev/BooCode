//! The rows a panel's command prints, as controls in the person's theme.
use super::{Input, Which, icon};
use crate::{
    Action, Studio,
    activity::{bars, meter},
    controls::{CAPTION, LABEL, TITLE, button},
    settings::switch,
};
use omarchycode::extensions::Row;
use rune::{El, col, row, text};

impl Studio {
    pub(super) fn rows(&self, which: &Which, rows: &[Row]) -> El {
        self.row_list(which, rows, "row")
    }

    fn row_list(&self, which: &Which, rows: &[Row], at: &str) -> El {
        let mut list = col().w_full().gap(8.);
        for (i, item) in rows.iter().enumerate() {
            list = list.child(self.row_shown(which, item, &format!("{at}-{i}")));
        }
        list
    }

    fn row_shown(&self, which: &Which, item: &Row, at: &str) -> El {
        let c = self.data.colors;
        let key = format!("{}-{}-{at}", which.0, which.1);
        match item {
            Row::Title { title, note } => row()
                .w_full()
                .gap(8.)
                .center_y()
                .child(
                    text(title.clone())
                        .font(TITLE)
                        .color(c.text)
                        .wrap()
                        .grow(1.),
                )
                .child(text(note.clone()).font(CAPTION).color(c.muted)),
            Row::Text { text: words, muted } => text(words.clone())
                .font(LABEL)
                .color(if *muted { c.muted } else { c.text })
                .wrap_anywhere()
                .selectable(true),
            Row::Bar { bar, label, note } => self.row_bar(*bar, label, note),
            Row::Chart { chart, label } => self.row_chart(chart, label),
            Row::Button {
                button: name,
                icon: symbol,
                run,
                prompt,
            } => {
                let input = Input::Row(which.clone(), run.clone(), prompt.clone());
                let mut face = button(key, name.clone(), c, Action::Extend(input))
                    .h(30.)
                    .border(1., c.line);
                if !symbol.is_empty() {
                    face = face.child(icon(symbol).draw(15., c.muted));
                }
                row().child(face.child(text(name.clone()).font(LABEL).color(c.text)))
            }
            Row::Switch {
                switch: on,
                label,
                run,
            } => {
                let input = Input::Row(which.clone(), Some(run.clone()), None);
                button(key, label.clone(), c, Action::Extend(input))
                    .role("switch")
                    .checked(*on)
                    .w_full()
                    .px(0.)
                    .child(text(label.clone()).font(LABEL).color(c.text).grow(1.))
                    .child(switch(c, *on))
            }
            Row::Line { line } => self.row_line(which, line, at),
            Row::Card { card } => self.framed("").child(self.row_list(which, card, at)),
        }
    }

    fn row_line(&self, which: &Which, line: &[Row], at: &str) -> El {
        let mut out = row().w_full().gap(8.).center_y();
        for (i, one) in line.iter().enumerate() {
            let shown = self.row_shown(which, one, &format!("{at}-{i}"));
            out = out.child(if matches!(one, Row::Button { .. }) {
                shown
            } else {
                shown.grow(1.).w(0.)
            });
        }
        out
    }

    fn row_bar(&self, bar: f32, label: &str, note: &str) -> El {
        let c = self.data.colors;
        let mut out = col().w_full().gap(5.);
        if !label.is_empty() || !note.is_empty() {
            out = out.child(
                row()
                    .w_full()
                    .child(text(label.to_owned()).font(LABEL).color(c.text).grow(1.))
                    .child(text(note.to_owned()).font(CAPTION).color(c.muted)),
            );
        }
        out.child(meter(bar.clamp(0., 1.), c.accent, c))
    }

    fn row_chart(&self, chart: &[f32], label: &str) -> El {
        let c = self.data.colors;
        let most = chart
            .iter()
            .copied()
            .fold(0_f32, f32::max)
            .max(f32::EPSILON);
        let skip = chart.len().saturating_sub(60);
        let values: Vec<f32> = chart.iter().skip(skip).map(|v| v / most).collect();
        col()
            .w_full()
            .gap(4.)
            .child(bars(values.into_iter(), c.accent.alpha(0.75), 40.))
            .children(
                (!label.is_empty()).then(|| text(label.to_owned()).font(CAPTION).color(c.muted)),
            )
    }
}
