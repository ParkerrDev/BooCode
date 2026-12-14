use super::{Picker, clip, fit, rgb, wrap};
use anyhow::Result;
use crossterm::{
    cursor, queue,
    style::{Print, SetBackgroundColor, SetForegroundColor},
    terminal::{Clear, ClearType},
};
use omarchycode::Palette;
use std::io::Write;

#[derive(PartialEq)]
struct Row {
    color: u32,
    text: String,
}

pub(super) struct List {
    size: (u16, u16),
    background: u32,
    rows: Vec<Row>,
    hint: Row,
}

impl Picker {
    pub fn invalidate(&mut self) {
        self.list = None;
    }

    pub fn draw_list(
        &mut self,
        out: &mut impl Write,
        size: (u16, u16),
        colors: Palette,
        hint: &str,
    ) -> Result<bool> {
        if self.edit.is_some()
            || self.queued.is_some()
            || self.prior.is_some()
            || self.files.is_some()
            || self.limits.is_some()
        {
            self.invalidate();
            return Ok(false);
        }
        let width = size.0.saturating_sub(4).min(96);
        let next = List {
            size,
            background: colors.background,
            rows: self.rows(width, size.1, colors),
            hint: Row {
                color: colors.muted,
                text: fit(hint, size.0),
            },
        };
        next.render(out, width, self.list.as_ref())?;
        self.list = Some(next);
        Ok(true)
    }

    fn rows(&self, width: u16, height: u16, colors: Palette) -> Vec<Row> {
        let count = usize::from(height.saturating_sub(4));
        let input = wrap("", &self.query, width.saturating_sub(3))
            .pop()
            .unwrap_or_default();
        let mut rows = vec![
            Row {
                color: colors.accent,
                text: clip(&self.title, width),
            },
            Row {
                color: colors.text,
                text: format!("> {input}▏"),
            },
            Row {
                color: colors.text,
                text: String::new(),
            },
        ];
        let start = self.selection.saturating_add(1).saturating_sub(count);
        for (i, item) in self.results().skip(start).take(count).enumerate() {
            let current = i.saturating_add(start) == self.selection;
            let marker = if current { "› " } else { "  " };
            let label = clip(&item.label, width.saturating_sub(2));
            rows.push(Row {
                color: if current { colors.accent } else { colors.text },
                text: format!("{marker}{label}"),
            });
        }
        if rows.len() == 3 && !self.attaching {
            rows.push(Row {
                color: colors.text,
                text: clip("No matches", width),
            });
        }
        rows
    }
}

impl List {
    fn render(&self, out: &mut impl Write, width: u16, previous: Option<&Self>) -> Result<()> {
        let old = previous.filter(|p| p.size == self.size && p.background == self.background);
        let x = self.size.0.saturating_sub(width) / 2;
        if old.is_none() {
            queue!(
                out,
                SetBackgroundColor(rgb(self.background)),
                Clear(ClearType::All)
            )?;
        }
        for (index, row) in self.rows.iter().enumerate() {
            if old.and_then(|p| p.rows.get(index)) != Some(row) {
                row.render(out, x, u16::try_from(index)?, old.is_some())?;
            }
        }
        if let Some(old) = old {
            for y in self.rows.len()..old.rows.len() {
                let y = u16::try_from(y)?;
                queue!(out, cursor::MoveTo(0, y), Clear(ClearType::CurrentLine))?;
            }
        }
        if old.is_none_or(|p| p.hint != self.hint) {
            self.hint
                .render(out, 0, self.size.1.saturating_sub(1), old.is_some())?;
        }
        Ok(())
    }
}

impl Row {
    fn render(&self, out: &mut impl Write, x: u16, y: u16, clear: bool) -> Result<()> {
        queue!(out, cursor::MoveTo(x, y))?;
        if clear {
            queue!(out, Clear(ClearType::CurrentLine))?;
        }
        queue!(out, SetForegroundColor(rgb(self.color)), Print(&self.text))?;
        Ok(())
    }
}
