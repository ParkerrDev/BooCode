//! Versions of files that were saved while agents worked, and going back to
//! one of them.
use super::App;
use crate::{
    act::{Act, Over},
    model::{Changed, Page},
    over::{Row, Sheet},
    pages::Changes,
};
use anyhow::{Context, Result, ensure};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use omarchycode::recovery::{FileReview, Side};
use std::fmt::Write as _;

/// Pages of saved versions one list goes through.
const PAGES: usize = 8;

#[derive(Default)]
pub struct State {
    /// The list shows the whole project.
    all: bool,
    /// The version that is on the page.
    pub open: Option<i64>,
}

/// `-   12   words` as the number and the words.
fn numbered(line: &str) -> Option<(u32, &str)> {
    let (number, words) = line.get(1..)?.trim_start().split_once("   ")?;
    Some((number.parse().ok()?, words))
}

/// The file before and after, as a diff that the page of changes draws. Its
/// counts are one too high, so that notes after the last line still belong.
fn diff(view: &FileReview) -> (Changed, String) {
    let path = &view.entry.path;
    let mut file = Changed {
        path: path.clone(),
        ..Changed::default()
    };
    let (mut body, mut start) = (String::new(), 1);
    for (side, line) in &view.rows {
        let (mark, count) = match side {
            Some(Side::Before) => ('-', &mut file.removed),
            Some(Side::After) => ('+', &mut file.added),
            None => {
                let _written = writeln!(body, "\\{line}");
                continue;
            }
        };
        let (number, words) = numbered(line).unwrap_or((1, line));
        if *count == 0 {
            start = number;
        }
        *count = count.saturating_add(1);
        let _written = writeln!(body, "{mark}{words}");
    }
    let old = file.removed.saturating_add(1);
    let new = file.added.saturating_add(1);
    let head = format!("diff --git a/{path} b/{path}\n--- a/{path}\n+++ b/{path}\n");
    let out = format!("{head}@@ -{start},{old} +{start},{new} @@\n{body}");
    (file, out)
}

impl App {
    /// Opened again, the list shows the other scope.
    pub fn list_versions(&mut self) -> Result<()> {
        let again = self
            .view
            .sheet
            .as_ref()
            .is_some_and(|s| s.kind == Over::Versions);
        self.versions.all = again && !self.versions.all;
        let all = self.versions.all;
        let (slot, _) = self.active()?;
        ensure!(slot.origin.is_none(), "Its files are on another computer");
        let (id, project) = (slot.id(), slot.thread.project);
        let mut rows = Vec::new();
        let mut on = false;
        let mut before = None;
        for _ in 0..PAGES {
            let page = if all {
                self.store.project_recovery(project, before)?
            } else {
                self.store.recovery(id, before)?
            };
            on = !page.roots.is_empty();
            rows.extend(page.entries.into_iter().map(|e| {
                let detail = format!("{}  thread {}", e.change, e.thread);
                Row::new(e.path, Act::Version(e.id))
                    .detail(detail)
                    .group("Files")
            }));
            before = page.next;
            if before.is_none() {
                break;
            }
        }
        let scope = if all {
            "Only this thread"
        } else {
            "All threads of the project"
        };
        rows.push(Row::new(scope, Act::Over(Over::Versions)).group("Options"));
        let capture = if on {
            "Stop saving versions"
        } else {
            "Save versions from now on"
        };
        let about = "They can hold private files and stay on this computer.";
        rows.push(
            Row::new(capture, Act::Capture)
                .detail(about)
                .group("Options"),
        );
        self.view.sheet = Some(Sheet::new(Over::Versions, rows));
        Ok(())
    }

    pub fn capture(&mut self) -> Result<()> {
        let (slot, _) = self.active()?;
        let project = slot.thread.project;
        let on = !self.store.project_recovery(project, None)?.roots.is_empty();
        self.store.enable_recovery(project, !on)?;
        self.view.say(if on {
            "No more versions are saved. The saved ones stay."
        } else {
            "Versions of changed files are saved from now on"
        });
        Ok(())
    }

    pub fn show_version(&mut self, id: i64) -> Result<()> {
        let view = self.store.review_file(id)?;
        let (file, diff) = diff(&view);
        self.view.screen.page = Page::Changes;
        self.view.changes = Changes {
            title: format!("{}/{}", view.entry.root, view.entry.path),
            files: vec![file],
            diff,
            ..Changes::default()
        };
        self.versions.open = Some(id);
        self.view.say(match (view.action(), view.blocked) {
            (Some((side, words)), _) => {
                let key = if side == Side::Before { 'u' } else { 'y' };
                format!("ctrl+{key} {words}. It changes the whole file.   esc close")
            }
            (None, Some(why)) => why,
            (None, None) => "esc close".to_owned(),
        });
        Ok(())
    }

    /// Ctrl+U takes the change of this file back, ctrl+y makes it again.
    pub fn version_key(&mut self, key: KeyEvent) -> Result<bool> {
        let side = match key.code {
            _ if !key.modifiers.contains(KeyModifiers::CONTROL) => return Ok(false),
            KeyCode::Char('u') => Side::Before,
            KeyCode::Char('y') => Side::After,
            _ => return Ok(false),
        };
        let id = self.versions.open.context("Open a version first")?;
        let view = self.store.review_file(id)?;
        let next = view.action().map(|(side, _)| side);
        if next != Some(side) {
            self.show_version(id)?;
            return Ok(true);
        }
        let done = self.store.restore_file(id, side);
        self.show_version(id)?;
        done?;
        self.view.say(if side == Side::Before {
            "File change undone   ctrl+y makes it again"
        } else {
            "File change made again   ctrl+u undoes it"
        });
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use omarchycode::recovery::Entry;

    #[test]
    fn a_saved_version_reads_as_a_diff() {
        let row = |side, words: &str| (Some(side), words.to_owned());
        let view = FileReview {
            entry: Entry {
                id: 1,
                prompt: 1,
                thread: 1,
                created: 0,
                root: String::new(),
                path: "a b.txt".to_owned(),
                change: "Changed".to_owned(),
            },
            rows: vec![
                (None, "Before   3 bytes".to_owned()),
                row(Side::Before, "-   12   one"),
                row(Side::After, "+   12     two"),
                row(Side::After, "+   13   "),
                (None, "more lines".to_owned()),
            ],
            current: None,
            blocked: None,
        };
        let (file, text) = diff(&view);
        assert_eq!((file.added, file.removed), (2, 1));
        let hunk = text.split_once("+++ b/a b.txt\n").map(|(_, hunk)| hunk);
        let wanted = "@@ -12,2 +12,3 @@\n\\Before   3 bytes\n-one\n+  two\n+\n\\more lines\n";
        assert_eq!(hunk, Some(wanted));
    }
}
