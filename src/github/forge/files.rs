//! The changed files of a pull request, with their patches as numbered lines.
use super::{
    gh::{Answer, block, rest},
    item::{count, text},
};
use crate::{Store, alerts::repository};
use serde_json::Value;

const PAGE: usize = 100;
const PAGES: usize = 3;
const LINES: usize = 3_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Hunk,
    Same,
    Added,
    Removed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub mark: Mark,
    pub old: Option<u64>,
    pub new: Option<u64>,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct File {
    pub path: String,
    pub before: Option<String>,
    /// `added`, `removed`, `modified` or `renamed`, as GitHub names it.
    pub status: String,
    pub added: u64,
    pub removed: u64,
    /// Empty for a binary file or a patch GitHub leaves out for its size.
    pub lines: Vec<Line>,
}

/// The first old and new line a `@@ -a,b +c,d @@` header names.
fn starts(header: &str) -> Option<(u64, u64)> {
    let mut words = header.split_whitespace().skip(1);
    let number = |word: &str, sign: char| {
        let range = word.strip_prefix(sign)?;
        range.split(',').next()?.parse::<u64>().ok()
    };
    let old = number(words.next()?, '-')?;
    let new = number(words.next()?, '+')?;
    Some((old, new))
}

pub(super) fn lines(patch: &str) -> Vec<Line> {
    let (mut old, mut new) = (0u64, 0u64);
    let mut found = Vec::new();
    for raw in patch.lines().take(LINES) {
        if let Some(at) = raw.starts_with("@@").then(|| starts(raw)).flatten() {
            (old, new) = at;
            found.push(Line {
                mark: Mark::Hunk,
                old: None,
                new: None,
                text: raw.to_owned(),
            });
            continue;
        }
        let Some(mark) = (match raw.chars().next() {
            Some('+') => Some(Mark::Added),
            Some('-') => Some(Mark::Removed),
            Some('\\') => None,
            _ => Some(Mark::Same),
        }) else {
            continue;
        };
        let (left, right) = (mark != Mark::Added, mark != Mark::Removed);
        found.push(Line {
            mark,
            old: left.then_some(old),
            new: right.then_some(new),
            text: raw.get(1..).unwrap_or_default().replace('\t', "    "),
        });
        old = old.saturating_add(u64::from(left));
        new = new.saturating_add(u64::from(right));
    }
    found
}

fn file(node: &Value) -> File {
    let before = text(node, "/previous_filename");
    File {
        path: text(node, "/filename"),
        before: (!before.is_empty()).then_some(before),
        status: text(node, "/status"),
        added: count(node, "/additions"),
        removed: count(node, "/deletions"),
        lines: lines(&text(node, "/patch")),
    }
}

impl Store {
    /// Up to 300 changed files with their patches.
    /// # Errors
    /// Says whether `gh` is missing, signed out, limited or offline.
    pub fn forge_files(&self, repo: &str, number: u64) -> Answer<Vec<File>> {
        let repo = repository(repo)?;
        block(async {
            let mut files = Vec::new();
            for page in 1..=PAGES {
                let path = format!("repos/{repo}/pulls/{number}/files?per_page={PAGE}&page={page}");
                let batch = rest(&path).await?;
                let batch = batch.as_array().map_or(&[][..], Vec::as_slice);
                files.extend(batch.iter().take(PAGE).map(file));
                if batch.len() < PAGE {
                    break;
                }
            }
            Ok(files)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{Mark, lines};

    #[test]
    fn patch_lines_carry_their_numbers() {
        let patch = "@@ -3,3 +3,4 @@ fn x\n a\n-b\n+c\n+\td\n e\n\\ No newline at end of file";
        let found = lines(patch);
        let shape: Vec<_> = found.iter().map(|l| (l.mark, l.old, l.new)).collect();
        assert_eq!(
            shape,
            [
                (Mark::Hunk, None, None),
                (Mark::Same, Some(3), Some(3)),
                (Mark::Removed, Some(4), None),
                (Mark::Added, None, Some(4)),
                (Mark::Added, None, Some(5)),
                (Mark::Same, Some(5), Some(6)),
            ]
        );
        assert_eq!(found.get(4).map(|l| l.text.as_str()), Some("    d"));
        assert_eq!(lines(""), []);
    }
}
