use super::{Entry, Preview, Side, Version};
use crate::{Result, Store};

pub struct FileReview {
    pub entry: Entry,
    pub rows: Vec<(Option<Side>, String)>,
    pub current: Option<Side>,
    pub blocked: Option<String>,
}

impl FileReview {
    #[must_use]
    pub fn action(&self) -> Option<(Side, &'static str)> {
        if self.blocked.is_some() {
            return None;
        }
        let next = match self.current? {
            Side::After => Side::Before,
            Side::Before => Side::After,
        };
        Some((
            next,
            match (next, self.entry.change.as_str()) {
                (Side::Before, "Created") => "Undo creation and remove file",
                (Side::After, "Deleted") => "Redo deletion and remove file",
                (Side::Before, "Deleted") => "Restore deleted file",
                (Side::After, "Created") => "Recreate file",
                (Side::Before, _) => "Undo file change",
                (Side::After, _) => "Redo file change",
            },
        ))
    }
}

impl Store {
    /// Prepare a bounded review for the graphical and terminal clients.
    /// # Errors
    /// Returns a storage error if the record is missing or invalid.
    pub fn review_file(&self, id: i64) -> Result<FileReview> {
        self.recovery_preview(id).map(Into::into)
    }
}

fn describe(v: Option<&Version>) -> String {
    let Some(v) = v else { return "Absent".into() };
    let kind = if v.text.is_some() { "" } else { "Binary · " };
    format!(
        "{kind}{} bytes · mode {:04o} · {:.12}",
        v.bytes, v.mode, v.digest
    )
}

impl From<Preview> for FileReview {
    fn from(preview: Preview) -> Self {
        let mut rows = Vec::new();
        let a = preview.before.as_ref();
        let b = preview.after.as_ref();
        rows.push((None, format!("Before   {}", describe(a))));
        rows.push((None, format!("After    {}", describe(b))));
        if a.is_none_or(|v| v.text.is_some()) && b.is_none_or(|v| v.text.is_some()) {
            let old = a.and_then(|v| v.text.as_deref()).unwrap_or_default();
            let new = b.and_then(|v| v.text.as_deref()).unwrap_or_default();
            if old != new {
                append_changes(&mut rows, old, new);
            }
        }
        Self {
            entry: preview.entry,
            rows,
            current: preview.current,
            blocked: preview.blocked,
        }
    }
}

fn append_changes(rows: &mut Vec<(Option<Side>, String)>, a: &str, b: &str) {
    let lines = |s: &str| s.bytes().filter(|c| *c == b'\n').count();
    let prefix = a.bytes().zip(b.bytes()).take_while(|(x, y)| x == y).count();
    let start = a
        .as_bytes()
        .get(..prefix)
        .and_then(|s| s.iter().rposition(|c| *c == b'\n'))
        .map_or(0, |v| v.saturating_add(1));
    let number = a.get(..start).map_or(1, |s| lines(s).saturating_add(1));
    let (Some(a), Some(b)) = (a.get(start..), b.get(start..)) else {
        return;
    };
    let tail = a
        .split_inclusive('\n')
        .rev()
        .zip(b.split_inclusive('\n').rev())
        .take_while(|(x, y)| x == y)
        .fold(0usize, |len, (x, _)| len.saturating_add(x.len()));
    let shared = a
        .chars()
        .zip(b.chars())
        .take_while(|(x, y)| x == y && *x != '\n')
        .count();
    let offset = if shared >= 160 && tail < a.len().min(b.len()) {
        shared.saturating_sub(60)
    } else {
        0
    };
    rows.push((None, format!("Changed span from line {number}")));
    for (side, s) in [(Side::Before, a), (Side::After, b)] {
        let Some(block) = s.get(..s.len().saturating_sub(tail)) else {
            continue;
        };
        for (i, line) in block.split_inclusive('\n').take(41).enumerate() {
            if i == 40 {
                rows.push((None, "… more lines in this version".into()));
                break;
            }
            let label = match side {
                Side::Before => '-',
                Side::After => '+',
            };
            let body = display_line(line, if i == 0 { offset } else { 0 });
            rows.push((
                Some(side),
                format!("{label} {:>4}   {body}", number.saturating_add(i)),
            ));
        }
    }
}

fn display_line(s: &str, offset: usize) -> String {
    let mut out = String::new();
    if offset > 0 {
        out.push('…');
    }
    let mut chars = s.strip_suffix('\n').unwrap_or(s).chars().skip(offset);
    for c in chars.by_ref().take(200) {
        match c {
            '\t' => out.push_str("    "),
            '\r' => out.push('␍'),
            c if c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}') => {
                out.push('�');
            }
            _ => out.push(c),
        }
    }
    if chars.next().is_some() {
        out.push('…');
    }
    if !s.ends_with('\n') {
        out.push_str("  ⟨no final newline⟩");
    }
    out
}
