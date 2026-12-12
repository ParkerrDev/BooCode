use super::{KeyCode, Palette, Store, clip, rgb, wrap};
use anyhow::Result;
use crossterm::{
    cursor, queue,
    style::{Print, SetForegroundColor},
};
use std::{
    io::Write,
    time::{Duration, Instant},
};

#[derive(Default)]
pub(super) struct Limits {
    lines: Vec<(String, u32)>,
    offset: usize,
    page: usize,
    width: u16,
    loaded: Option<Instant>,
}

impl Limits {
    pub(super) fn key(&mut self, key: KeyCode) {
        self.offset = match key {
            KeyCode::Up => self.offset.saturating_sub(1),
            KeyCode::Down => self.offset.saturating_add(1),
            KeyCode::PageUp => self.offset.saturating_sub(self.page),
            KeyCode::PageDown => self.offset.saturating_add(self.page),
            KeyCode::Home => 0,
            KeyCode::End => self.lines.len(),
            KeyCode::Char('r') => {
                self.loaded = None;
                self.offset
            }
            _ => self.offset,
        };
    }

    pub(super) fn wait(&self) -> Duration {
        Duration::from_secs(2).saturating_sub(self.loaded.map_or(Duration::ZERO, |at| at.elapsed()))
    }

    fn append(&mut self, detail: &str, color: u32) {
        for part in detail.split(" · ").take(128) {
            self.lines.extend(
                wrap("", part, self.width)
                    .into_iter()
                    .map(|line| (line, color)),
            );
        }
    }

    fn load(&mut self, store: &Store, colors: Palette) {
        self.lines.clear();
        self.loaded = Some(Instant::now());
        let Ok(accounts) = store.providers() else {
            self.append("Unable to read provider settings", colors.error);
            return;
        };
        for provider in accounts.into_iter().take(64) {
            if !self.lines.is_empty() {
                self.lines.push((String::new(), colors.text));
            }
            self.append(&provider.name, colors.accent);
            if let Some(report) = provider.usage {
                self.append(&report, colors.text);
            } else {
                self.append(&provider.usage_status, colors.muted);
            }
            if let Some(reset) = provider.reset {
                self.append(&reset, colors.muted);
            }
        }
    }

    pub(super) fn draw(
        &mut self,
        out: &mut impl Write,
        size: (u16, u16),
        colors: Palette,
        store: &Store,
    ) -> Result<()> {
        let (w, h) = size;
        let width = w.saturating_sub(4).clamp(6, 96);
        if self.loaded.is_none() || self.width != width || self.wait().is_zero() {
            self.width = width;
            self.load(store, colors);
        }
        self.page = usize::from(h.saturating_sub(3));
        self.offset = self.offset.min(self.lines.len().saturating_sub(self.page));
        let x = w.saturating_sub(width) / 2;
        for (row, (line, color)) in self
            .lines
            .iter()
            .skip(self.offset)
            .take(self.page)
            .enumerate()
        {
            let y = 2u16.saturating_add(u16::try_from(row)?);
            queue!(
                out,
                cursor::MoveTo(x, y),
                SetForegroundColor(rgb(*color)),
                Print(clip(line, width))
            )?;
        }
        queue!(out, SetForegroundColor(rgb(colors.muted)))?;
        Ok(())
    }
}
