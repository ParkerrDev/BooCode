use crate::{
    Action, Pane, Studio,
    controls::CAPTION,
    controls::button,
    sidebar::{WIDTH, WIDTHS},
};
use rune::{Cursor, Drag, El, Key, KeyEvent, Phase, Tx, col, el, row, text};
use serde::{Deserialize, Serialize};

const GUTTER: f32 = 10.;
const MIN_WIDTH: f32 = 305.;
const MIN_HEIGHT: f32 = 232.;

#[derive(Clone, Copy, Serialize, Deserialize)]
pub struct Splits {
    columns: f32,
    rows: f32,
    #[serde(default)]
    rail: Option<f32>,
    #[serde(default)]
    inspector: Option<f32>,
}

impl Default for Splits {
    fn default() -> Self {
        Self {
            columns: 0.5,
            rows: 0.5,
            rail: None,
            inspector: None,
        }
    }
}

#[derive(Clone, Copy)]
enum Axis {
    Columns,
    Rows,
}

impl Axis {
    fn value(self, split: &mut Splits) -> &mut f32 {
        match self {
            Self::Columns => &mut split.columns,
            Self::Rows => &mut split.rows,
        }
    }
    fn minimum(self) -> f32 {
        match self {
            Self::Columns => MIN_WIDTH,
            Self::Rows => MIN_HEIGHT,
        }
    }
    fn ratio(self, splits: Splits, available: f32) -> f32 {
        let edge = (self.minimum() / available.max(1.)).clamp(0.15, 0.5);
        let mut copy = splits;
        self.value(&mut copy).clamp(edge, 1. - edge)
    }
}

impl Studio {
    pub fn zoom(&mut self, tx: &mut Tx) {
        if self.panel.is_none() && !self.others.is_empty() {
            self.expanded = !self.expanded;
            self.focus_editor(tx);
        }
    }

    pub fn resize_key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        if self.others.is_empty() || self.expanded || self.panel.is_some() {
            return false;
        }
        match event.key {
            Key::Command('[') => self.splits.columns = (self.splits.columns - 0.05).max(0.15),
            Key::Command(']') => self.splits.columns = (self.splits.columns + 0.05).min(0.85),
            Key::Command('-') if self.others.len() > 1 => {
                self.splits.rows = (self.splits.rows - 0.05).max(0.15);
            }
            Key::Command('=') if self.others.len() > 1 => {
                self.splits.rows = (self.splits.rows + 0.05).min(0.85);
            }
            Key::Command('0') => self.splits = Splits::default(),
            _ => return false,
        }
        tx.settle();
        self.focus_editor(tx);
        true
    }

    pub fn grid(&self, width: f32, height: f32) -> El {
        let horizontal = width - 20. - GUTTER;
        let vertical = height - 18. - GUTTER;
        let tabs =
            horizontal < MIN_WIDTH * 2. || self.others.len() > 1 && vertical < MIN_HEIGHT * 2.;
        let mut area = col()
            .key("tiles")
            .grow(1.)
            .shrink()
            .min_h(0.)
            .px(10.)
            .py(9.);
        if tabs && !self.others.is_empty() {
            area = area.child(self.tab_strip());
        }
        let visible: Vec<_> = self
            .panes()
            .filter(|p| !(self.expanded || tabs) || p.number == self.active.number)
            .collect();
        let rows = Axis::Rows.ratio(self.splits, vertical);
        self.tasks
            .measure(visible.len() == 1, [width - 20., height - 18.]);
        for (index, pair) in visible.chunks(2).enumerate() {
            if index > 0 {
                area = area.child(self.divider("rows", Axis::Rows, vertical));
            }
            let share = if visible.len() < 3 {
                1.
            } else if index == 0 {
                rows
            } else {
                1. - rows
            };
            let line = self.pane_row(pair, index, horizontal, visible.len() > 1);
            area = area.child(line.grow(share * 100.));
        }
        area
    }

    fn pane_row(&self, panes: &[&Pane], index: usize, width: f32, multiple: bool) -> El {
        let mut line = row().key(format!("row-{index}")).h(0.).min_h(0.).shrink();
        let columns = Axis::Columns.ratio(self.splits, width);
        for (i, pane) in panes.iter().take(2).enumerate() {
            if i > 0 {
                let key = if index == 0 {
                    "columns-top"
                } else {
                    "columns-bottom"
                };
                line = line.child(self.divider(key, Axis::Columns, width));
            }
            let share = if panes.len() == 1 {
                1.
            } else if i == 0 {
                columns
            } else {
                1. - columns
            };
            self.places.measure(pane.number, width * share);
            line = line.child(self.pane_view(pane, multiple).grow(share * 100.));
        }
        line
    }

    fn divider(&self, key: &'static str, axis: Axis, available: f32) -> El {
        let c = self.data.colors;
        let (target, handle, label) = match axis {
            Axis::Columns => (
                el().w(GUTTER).h_full().cursor(Cursor::ResizeColumn),
                el().w(2.).h(30.),
                "Resize columns",
            ),
            Axis::Rows => (
                el().h(GUTTER).w_full().cursor(Cursor::ResizeRow),
                el().h(2.).w(30.),
                "Resize rows",
            ),
        };
        target
            .key(key)
            .center()
            .role("separator")
            .label(label)
            .help(label)
            .hit()
            .hover(c.tint)
            .radius(c.soft(5.))
            .child(handle.fill(c.line).radius(1.))
            .on_drag(move |app: &mut Self, d: &mut Drag, tx| {
                if d.phase == Phase::Down {
                    d.data = axis.ratio(app.splits, available);
                }
                let delta = match axis {
                    Axis::Columns => d.dx,
                    Axis::Rows => d.dy,
                };
                *axis.value(&mut app.splits) = if d.clicks == 2 {
                    0.5
                } else {
                    d.data + delta / available.max(1.)
                };
                *axis.value(&mut app.splits) = axis.ratio(app.splits, available);
                tx.settle();
                if d.phase == Phase::Up {
                    app.focus_editor(tx);
                }
            })
    }

    fn tab_strip(&self) -> El {
        let c = self.data.colors;
        let mut strip = row().key("pane-tabs").gap(6.);
        for pane in self.panes() {
            let project = pane.target.project;
            let thread = pane.target.thread.and_then(|id| self.thread(id));
            let title = thread.map_or("New thread", |t| self.display_title(t));
            let mut tab = button(
                format!("tab-{}", pane.number),
                format!("{title}, {}", self.project_name(project)),
                c,
                Action::Focus(pane.number),
            )
            .gap(6.)
            .max_w(180.)
            .child(
                text(self.place(pane.number).to_string())
                    .font(CAPTION.mono())
                    .color(c.muted),
            )
            .child(self.project_mark(project, 14.))
            .child(
                text(title.to_owned())
                    .font(CAPTION)
                    .color(c.text)
                    .truncate()
                    .min_w(0.)
                    .shrink(),
            )
            .min_w(0.)
            .shrink();
            if pane.number == self.active.number {
                tab = tab.fill(c.tint);
            }
            strip = strip.child(tab);
        }
        strip
    }
}

impl Splits {
    pub fn rail(self) -> f32 {
        self.rail.unwrap_or(WIDTH).clamp(WIDTHS.0, WIDTHS.1)
    }
    pub fn inspector(self) -> f32 {
        self.inspector.unwrap_or(265.).clamp(220., 460.)
    }
}

impl Studio {
    pub fn edge(&self, right: bool) -> El {
        let c = self.data.colors;
        let (id, label) = if right {
            ("size-inspector", "Resize workspace panel")
        } else {
            ("size-navigation", "Resize sidebar")
        };
        el().key(id)
            .role("separator")
            .label(label)
            .help("Drag to resize · Double click to reset")
            .w(5.)
            .h_full()
            .center()
            .cursor(Cursor::ResizeColumn)
            .hit()
            .hover(c.signal)
            .child(el().w(1.).h_full().fill(c.line))
            .on_drag(move |app: &mut Self, d: &mut Drag, tx| {
                let split = &mut app.splits;
                if d.phase == Phase::Down {
                    d.data = if right {
                        split.inspector()
                    } else {
                        split.rail()
                    };
                }
                if right {
                    split.inspector =
                        (d.clicks != 2).then(|| (d.data - d.dx).round().clamp(220., 460.));
                } else {
                    split.rail =
                        (d.clicks != 2).then(|| (d.data + d.dx).round().clamp(WIDTHS.0, WIDTHS.1));
                }
                tx.settle();
            })
    }
}
