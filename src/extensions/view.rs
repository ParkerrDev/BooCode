//! What a panel's command prints: plain text, or JSON rows that become real
//! controls in the person's theme.
use crate::{Error, Result};
use serde::{Deserialize, Serialize};

const MOST: usize = 400;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum Row {
    Title {
        title: String,
        #[serde(default)]
        note: String,
    },
    Text {
        text: String,
        #[serde(default)]
        muted: bool,
    },
    /// From 0 to 1.
    Bar {
        bar: f32,
        #[serde(default)]
        label: String,
        #[serde(default)]
        note: String,
    },
    /// Newest last.
    Chart {
        chart: Vec<f32>,
        #[serde(default)]
        label: String,
    },
    Button {
        button: String,
        #[serde(default)]
        icon: String,
        #[serde(default)]
        run: Option<String>,
        #[serde(default)]
        prompt: Option<String>,
    },
    Switch {
        switch: bool,
        label: String,
        run: String,
    },
    /// Side by side.
    Line { line: Vec<Row> },
    /// In a frame.
    Card { card: Vec<Row> },
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Shown {
    pub rows: Vec<Row>,
}

fn count(rows: &[Row]) -> usize {
    rows.iter().fold(0usize, |sum, row| {
        sum.saturating_add(match row {
            Row::Line { line } => count(line),
            Row::Card { card } => count(card),
            _ => 1,
        })
    })
}

fn sound(rows: &[Row], depth: u8) -> bool {
    depth < 5
        && rows.iter().all(|row| match row {
            Row::Line { line } => sound(line, depth.saturating_add(1)),
            Row::Card { card } => sound(card, depth.saturating_add(1)),
            Row::Bar { bar, .. } => bar.is_finite(),
            Row::Chart { chart, .. } => chart.len() <= 500 && chart.iter().all(|n| n.is_finite()),
            _ => true,
        })
}

impl Shown {
    /// # Errors
    /// Says what is wrong with the rows.
    pub fn read(said: &str) -> Result<Self> {
        let said = said.trim();
        if !said.starts_with(['{', '[']) {
            let rows = said.lines().take(MOST).map(|line| Row::Text {
                text: line.to_owned(),
                muted: false,
            });
            return Ok(Self {
                rows: rows.collect(),
            });
        }
        let wrong = |e: serde_json::Error| Error::Invalid(format!("Its rows cannot be read: {e}"));
        let shown: Self = if said.starts_with('[') {
            Self {
                rows: serde_json::from_str(said).map_err(wrong)?,
            }
        } else {
            serde_json::from_str(said).map_err(wrong)?
        };
        crate::check(
            sound(&shown.rows, 0) && count(&shown.rows) <= MOST,
            "Its rows are too many, too deep or have no numbers",
        )?;
        Ok(shown)
    }
}

/// #rgb, #rrggbb or #rrggbbaa.
pub(super) fn color(text: &str) -> Option<[u8; 4]> {
    let hex = text.trim().strip_prefix('#')?;
    if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let long: String = if hex.len() == 3 {
        hex.chars().flat_map(|c| [c, c]).collect()
    } else {
        hex.into()
    };
    let part = |at: usize| u8::from_str_radix(long.get(at..at.checked_add(2)?)?, 16).ok();
    match long.len() {
        6 => Some([part(0)?, part(2)?, part(4)?, 255]),
        8 => Some([part(0)?, part(2)?, part(4)?, part(6)?]),
        _ => None,
    }
}

impl super::Look {
    /// A color it sets.
    #[must_use]
    pub fn color(&self, name: &str) -> Option<[u8; 4]> {
        color(self.colors.get(name)?)
    }
}
