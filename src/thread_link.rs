//! Thread links name one conversation in one workspace, as
//! `p3code://thread/WORKSPACE/ID`. The desktop, the terminal and
//! `p3code open` resolve them, and the composer shows them as chips.

use crate::{Result, Store, Thread, check};
use std::{fmt, io::Read, ops::Range};

pub const PREFIX: &str = "p3code://thread/";
const WORKSPACE_DIGITS: usize = 32;
const MAX_LINKS: usize = 64;
const MAX_LABEL: usize = 512;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ThreadLink {
    pub workspace: u128,
    pub thread: i64,
}

impl ThreadLink {
    /// A whole link, ignoring surrounding white space.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let (link, len) = Self::at_start(text)?;
        (len == text.len()).then_some(link)
    }

    /// The link that starts `text` and its length in bytes.
    fn at_start(text: &str) -> Option<(Self, usize)> {
        let rest = text.strip_prefix(PREFIX)?;
        let hex = rest.get(..WORKSPACE_DIGITS)?;
        if !hex
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return None;
        }
        let workspace = u128::from_str_radix(hex, 16).ok()?;
        let after = rest.get(WORKSPACE_DIGITS..)?.strip_prefix('/')?;
        let digits = after
            .bytes()
            .take(20)
            .take_while(u8::is_ascii_digit)
            .count();
        let id = after.get(..digits)?;
        if id.is_empty()
            || id.starts_with('0')
            || after.as_bytes().get(digits).copied().is_some_and(joins)
        {
            return None;
        }
        let thread = id.parse().ok()?;
        let len = PREFIX
            .len()
            .checked_add(WORKSPACE_DIGITS)?
            .checked_add(1)?
            .checked_add(digits)?;
        Some((Self { workspace, thread }, len))
    }

    #[must_use]
    pub fn url(&self) -> String {
        format!("{PREFIX}{:032x}/{}", self.workspace, self.thread)
    }

    /// The link as Markdown that names the thread, as a sent prompt keeps it.
    #[must_use]
    pub fn markdown(&self, title: &str) -> String {
        let mut label = String::with_capacity(title.len());
        for c in title.chars().take(MAX_LABEL) {
            match c {
                '\\' | '[' | ']' => {
                    label.push('\\');
                    label.push(c);
                }
                c if c.is_control() => label.push(' '),
                c => label.push(c),
            }
        }
        format!("[{}]({})", label.trim(), self.url())
    }
}

impl fmt::Display for ThreadLink {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.url())
    }
}

/// A byte that would continue a link past its thread number.
fn joins(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'/' | b'_' | b'-' | b'%')
}

/// A thread link in text: where it sits, the link and the label written with it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub range: Range<usize>,
    pub link: ThreadLink,
    pub label: Option<String>,
}

/// Every thread link in `text`, in order and at most 64: bare, `<link>` or `[label](link)`.
#[must_use]
pub fn find(text: &str) -> Vec<Found> {
    let mut found: Vec<Found> = Vec::new();
    for (start, _) in text.match_indices(PREFIX).take(MAX_LINKS.saturating_mul(4)) {
        if found.len() >= MAX_LINKS {
            break;
        }
        let before = text.get(..start).unwrap_or_default();
        if before.as_bytes().last().copied().is_some_and(joins)
            || found.last().is_some_and(|f| f.range.end > start)
        {
            continue;
        }
        let Some((link, len)) = text.get(start..).and_then(ThreadLink::at_start) else {
            continue;
        };
        let Some(end) = start.checked_add(len) else {
            continue;
        };
        let after = text.get(end..).unwrap_or_default();
        let wrapped = if after.starts_with(')') && before.ends_with("](") {
            labelled(before).map(|(open, label)| (open, Some(label), 1))
        } else if after.starts_with('>') && before.ends_with('<') {
            Some((start.saturating_sub(1), None, 1))
        } else {
            None
        };
        let (open, label, close) = wrapped.unwrap_or((start, None, 0));
        // A link written inside a Markdown label belongs to the labelled link.
        while found.last().is_some_and(|f| f.range.end > open) {
            found.pop();
        }
        found.push(Found {
            range: open..end.saturating_add(close),
            link,
            label,
        });
    }
    found
}

/// The opening bracket and unescaped label of a Markdown link whose text ends `before`.
fn labelled(before: &str) -> Option<(usize, String)> {
    let close = before.len().checked_sub(2)?;
    let line = before
        .get(..close)?
        .rfind('\n')
        .map_or(0, |n| n.saturating_add(1));
    let segment = before.get(line..close)?;
    if segment.len() > MAX_LABEL.saturating_mul(4) {
        return None;
    }
    let mut open = None;
    let mut chars = segment.char_indices();
    while let Some((i, c)) = chars.next() {
        match c {
            '\\' => {
                chars.next();
            }
            '[' => open = Some(i),
            ']' => open = None,
            _ => {}
        }
    }
    let open = open?;
    let mut label = String::new();
    let mut chars = segment.get(open.checked_add(1)?..)?.chars();
    while let Some(c) = chars.next() {
        label.push(if c == '\\' { chars.next()? } else { c });
    }
    Some((line.checked_add(open)?, label))
}

/// The name a thread list gives a pull request URL, such as `PR #42`.
#[must_use]
pub fn pull_label(url: &str) -> String {
    url.rsplit('/')
        .next()
        .filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        .map_or_else(|| "Pull request".into(), |n| format!("PR #{n}"))
}

/// What Copy reference puts on the clipboard.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reference {
    /// The thread's most recently linked pull request.
    Pull(String),
    Thread(ThreadLink),
}

impl Reference {
    #[must_use]
    pub fn text(&self) -> String {
        match self {
            Self::Pull(url) => url.clone(),
            Self::Thread(link) => link.url(),
        }
    }

    /// T3 Code's confirmation for each kind of copy.
    #[must_use]
    pub fn copied(&self) -> &'static str {
        match self {
            Self::Pull(_) => "PR link copied",
            Self::Thread(_) => "Thread copied",
        }
    }
}

impl Store {
    /// This workspace's random identity, created on first use. Sync and thread links share it.
    /// # Errors
    /// Reports an unreadable or malformed identity file.
    pub fn workspace_id(&self) -> Result<u128> {
        let path = self.directory().join("sync-id");
        if !path.try_exists()? {
            let mut bytes = [0; 16];
            std::fs::File::open("/dev/urandom")?.read_exact(&mut bytes)?;
            let mut temp = tempfile::NamedTempFile::new_in(self.directory())?;
            std::io::Write::write_all(&mut temp, &bytes)?;
            temp.as_file().sync_all()?;
            if let Err(err) = temp.persist_noclobber(&path)
                && err.error.kind() != std::io::ErrorKind::AlreadyExists
            {
                return Err(err.error.into());
            }
        }
        let mut bytes = [0; 16];
        let mut file = std::fs::File::open(path)?;
        check(file.metadata()?.len() == 16, "Invalid store identifier")?;
        file.read_exact(&mut bytes)?;
        Ok(u128::from_be_bytes(bytes))
    }

    /// The link that opens `thread` in this workspace.
    /// # Errors
    /// Rejects an unknown thread.
    pub fn thread_link(&self, thread: i64) -> Result<ThreadLink> {
        self.thread_by_id(thread)?;
        Ok(ThreadLink {
            workspace: self.workspace_id()?,
            thread,
        })
    }

    /// The thread a link names.
    /// # Errors
    /// Rejects a link to another workspace or to a thread that no longer exists.
    pub fn linked_thread(&self, link: ThreadLink) -> Result<Thread> {
        check(
            link.workspace == self.workspace_id()?,
            "This thread belongs to another P3 Code workspace",
        )?;
        match self.thread_by_id(link.thread) {
            Err(crate::Error::Storage(rusqlite::Error::QueryReturnedNoRows)) => Err(
                crate::Error::Invalid("This thread is no longer in this workspace".into()),
            ),
            found => found,
        }
    }

    /// A thread named by its number or by its link.
    /// # Errors
    /// Rejects anything else, and links that [`Store::linked_thread`] rejects.
    pub fn thread_argument(&self, text: &str) -> Result<i64> {
        if let Some(link) = ThreadLink::parse(text) {
            return Ok(self.linked_thread(link)?.id);
        }
        text.trim()
            .parse()
            .map_err(|_| crate::Error::Invalid("Use a thread number or a thread link".into()))
    }

    /// The linked pull request when the thread has one, otherwise the thread link.
    /// # Errors
    /// Rejects an unknown thread.
    pub fn thread_reference(&self, thread: i64) -> Result<Reference> {
        let pull = self.thread_by_id(thread)?.pull;
        let link = ThreadLink {
            workspace: self.workspace_id()?,
            thread,
        };
        Ok(pull.map_or(Reference::Thread(link), Reference::Pull))
    }

    /// `text` with each bare link to a thread here written as a Markdown link that names
    /// the thread, as the desktop sends a chip. Labelled links, links to other workspaces
    /// and links to threads that are gone stay as they are.
    #[must_use]
    pub fn name_thread_links(&self, text: &str) -> String {
        let Ok(workspace) = self.workspace_id() else {
            return text.to_owned();
        };
        let mut out = String::with_capacity(text.len());
        let mut at = 0;
        for found in find(text) {
            if found.label.is_some() || found.link.workspace != workspace {
                continue;
            }
            let (Some(before), Ok(thread)) = (
                text.get(at..found.range.start),
                self.thread_by_id(found.link.thread),
            ) else {
                continue;
            };
            out.push_str(before);
            out.push_str(&found.link.markdown(&thread.title));
            at = found.range.end;
        }
        out.push_str(text.get(at..).unwrap_or_default());
        out
    }
}

#[cfg(test)]
mod tests;
