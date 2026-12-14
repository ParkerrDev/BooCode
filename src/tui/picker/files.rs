use super::{KeyCode, KeyEvent, KeyModifiers, Palette, Picker, Store, clip, rgb, wrap};
use anyhow::{Result, ensure};
use crossterm::{
    cursor, queue,
    style::{Print, SetForegroundColor},
};
use omarchycode::recovery::{FileReview, Page, Side};
use std::io::Write;

pub(super) struct History {
    thread: i64,
    project: i64,
    all: bool,
    page: Page,
    older: bool,
    index: usize,
    review: Option<FileReview>,
    offset: usize,
    height: usize,
    setting: bool,
    notice: &'static str,
}

pub(super) fn open(store: &Store, thread: i64, project: i64) -> Result<Picker> {
    let mut menu = Picker::new("File history");
    menu.files = Some(Box::new(History {
        thread,
        project,
        all: false,
        page: store.recovery(thread, None)?,
        older: false,
        index: 0,
        review: None,
        offset: 0,
        height: 1,
        setting: false,
        notice: "",
    }));
    Ok(menu)
}

impl History {
    pub(super) fn hint(&self) -> &'static str {
        if self.setting {
            " Enter confirm   Esc cancel   Up/Down scroll"
        } else if self.review.is_some() {
            " Esc back   R check again   Up/Down scroll   PgUp/PgDn page"
        } else {
            " Enter preview   C capture settings   A scope   R refresh   PgDn older   Home latest   Esc close"
        }
    }

    fn load(&mut self, store: &Store, all: bool, before: Option<i64>) -> Result<()> {
        self.page = if all {
            store.project_recovery(self.project, before)?
        } else {
            store.recovery(self.thread, before)?
        };
        self.index = 0;
        self.older = before.is_some();
        self.all = all;
        Ok(())
    }

    pub(super) fn key(&mut self, store: &Store, key: KeyEvent) -> Result<bool> {
        self.notice = "";
        if self.review.is_some() || self.setting {
            self.detail_key(store, key)?;
            return Ok(false);
        }
        match key.code {
            KeyCode::Esc => return Ok(true),
            KeyCode::Char('r') | KeyCode::Home | KeyCode::PageUp => {
                self.load(store, self.all, None)?;
            }
            KeyCode::Char('a') => self.load(store, !self.all, None)?,
            KeyCode::Char('c') if key.modifiers.is_empty() => {
                self.setting = true;
                self.offset = 0;
            }
            KeyCode::PageDown if self.page.next.is_some() => {
                self.load(store, self.all, self.page.next)?;
            }
            KeyCode::Up => self.index = self.index.saturating_sub(1),
            KeyCode::Down => {
                self.index = self
                    .index
                    .saturating_add(1)
                    .min(self.page.entries.len().saturating_sub(1));
            }
            KeyCode::Enter => {
                if let Some(entry) = self.page.entries.get(self.index) {
                    self.review = Some(store.review_file(entry.id)?);
                    self.offset = 0;
                }
            }
            _ => (),
        }
        Ok(false)
    }

    fn detail_key(&mut self, store: &Store, key: KeyEvent) -> Result<()> {
        match key.code {
            KeyCode::Esc => {
                self.review = None;
                self.setting = false;
            }
            KeyCode::Up => self.offset = self.offset.saturating_sub(1),
            KeyCode::Down => self.offset = self.offset.saturating_add(1),
            KeyCode::PageUp => self.offset = self.offset.saturating_sub(self.height),
            KeyCode::PageDown => self.offset = self.offset.saturating_add(self.height),
            KeyCode::Home => self.offset = 0,
            KeyCode::Enter if self.setting => {
                let enable = self.page.roots.is_empty();
                store.enable_recovery(self.project, enable)?;
                self.setting = false;
                self.load(store, self.all, None)?;
            }
            KeyCode::Char('r') => {
                if let Some(view) = &self.review {
                    self.review = Some(store.review_file(view.entry.id)?);
                }
            }
            KeyCode::Char(k @ ('u' | 'y')) if key.modifiers.contains(KeyModifiers::CONTROL) => {
                let Some(view) = &self.review else {
                    return Ok(());
                };
                let Some((side, _)) = view.action() else {
                    return Ok(());
                };
                ensure!(k == shortcut(side), "Check the displayed action");
                let id = view.entry.id;
                let result = store.restore_file(id, side);
                self.review = Some(store.review_file(id)?);
                result?;
                self.notice = if side == Side::Before {
                    "File change undone"
                } else {
                    "File change redone"
                };
                self.offset = 0;
            }
            _ => (),
        }
        Ok(())
    }

    fn list(&self, width: u16, c: Palette) -> Vec<(String, u32)> {
        let mut lines = Vec::new();
        let scope = if self.all {
            "All conversations"
        } else {
            "This conversation"
        };
        let recording = if self.page.roots.is_empty() {
            "Off"
        } else {
            "On"
        };
        let age = if self.older { " · Older files" } else { "" };
        lines.push((format!("{scope} · Capture {recording}{age}"), c.muted));
        if let Some((id, warning)) = self.page.warnings.first() {
            lines.push((format!("Turn {id} · {warning}"), c.error));
        }
        if self.page.entries.is_empty() {
            lines.push(("No file changes recorded yet.".into(), c.text));
        }
        let start = self
            .index
            .saturating_add(lines.len())
            .saturating_add(1)
            .saturating_sub(self.height)
            .min(self.index);
        for (i, file) in self.page.entries.iter().enumerate().skip(start).take(50) {
            let (marker, color) = if i == self.index {
                ("›", c.accent)
            } else {
                (" ", c.text)
            };
            let line = format!(
                "{marker} {}  {}  ·  Turn {}  /  #{}  ·  {}",
                file.path, file.change, file.prompt, file.thread, file.root
            );
            lines.push((clip(&line, width), color));
        }
        lines
    }

    fn detail(&self, width: u16, c: Palette) -> Vec<(String, u32)> {
        let mut lines = Vec::new();
        let mut add =
            |body: &str, color| lines.extend(wrap("", body, width).into_iter().map(|s| (s, color)));
        let Some(view) = &self.review else {
            if self.page.roots.is_empty() {
                add("Turn on local file history for this project?", c.text);
                add(
                    "Versions can include private files and other edits made during a turn.",
                    c.muted,
                );
            } else {
                add(
                    "Turn off capture? Saved versions will stay on this device.",
                    c.text,
                );
            }
            for path in self.page.folders.iter().take(32) {
                add(path, c.text);
            }
            return lines;
        };
        if !self.notice.is_empty() {
            add(self.notice, c.accent);
        }
        if let Some((next, label)) = view.action() {
            let key = shortcut(next).to_ascii_uppercase();
            add(&format!("Ctrl+{key}  {label}"), c.accent);
        } else if let Some(reason) = &view.blocked {
            add(reason, c.error);
        }
        add(&format!("{}/{}", view.entry.root, view.entry.path), c.text);
        add(
            "Restore affects the whole file. Messages and staged changes stay intact.",
            c.muted,
        );
        for (side, line) in view.rows.iter().take(100) {
            let color = match side {
                Some(Side::Before) => c.error,
                Some(Side::After) => c.accent,
                None => c.text,
            };
            add(line, color);
        }
        lines
    }

    pub(super) fn draw(
        &mut self,
        out: &mut impl Write,
        size: (u16, u16),
        c: Palette,
    ) -> Result<()> {
        let width = size.0.saturating_sub(4).min(96);
        let x = size.0.saturating_sub(width) / 2;
        self.height = usize::from(size.1.saturating_sub(2));
        let lines = if self.setting || self.review.is_some() {
            self.detail(width, c)
        } else {
            self.offset = 0;
            self.list(width, c)
        };
        self.offset = self.offset.min(lines.len().saturating_sub(self.height));
        for (i, (line, color)) in lines.iter().skip(self.offset).take(self.height).enumerate() {
            let y = u16::try_from(i)?.saturating_add(1);
            queue!(
                out,
                cursor::MoveTo(x, y),
                SetForegroundColor(rgb(*color)),
                Print(clip(line, width))
            )?;
        }
        queue!(out, SetForegroundColor(rgb(c.muted)))?;
        Ok(())
    }
}
fn shortcut(side: Side) -> char {
    if side == Side::Before { 'u' } else { 'y' }
}
