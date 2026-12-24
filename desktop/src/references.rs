//! Thread references, as in T3 Code. Copy reference copies the thread's linked
//! pull request, or else its link, and Copy link always copies the link. A
//! pasted link to a thread here becomes a chip that names it.

use crate::{Studio, Target, controls::Icon, theme::Colors};
use omarchycode::thread_link::{self, Reference, ThreadLink};
use rune::{ClipboardContent, El, Mark, MarkRange, TextEdit, Tx};
use std::ops::Range;

/// Chips one paste or one restored draft can hold.
const MAX_CHIPS: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    /// Open the menu for a thread, or close it with `None`.
    Menu(Option<i64>),
    Reference(i64),
    Link(i64),
}

#[derive(Default)]
pub struct State {
    pub menu: Option<i64>,
}

/// The draft as it is sent and saved: each thread or pull request chip becomes a Markdown link.
pub fn markdown(edit: &TextEdit) -> String {
    markdown_in(edit, 0..edit.text.len())
}

/// The same for a part of it.
pub fn markdown_in(edit: &TextEdit, part: std::ops::Range<usize>) -> String {
    let text = &edit.text;
    let mut out = String::with_capacity(part.len());
    let mut at = part.start;
    let links = edit
        .pills()
        .filter(|(_, id)| !crate::inline::styled(id))
        .filter(|(range, _)| range.start >= part.start && range.end <= part.end);
    for (range, id) in links.take(MAX_CHIPS) {
        let (Some(before), Some(label)) = (text.get(at..range.start), text.get(range.clone()))
        else {
            continue;
        };
        let link = match ThreadLink::parse(id) {
            Some(link) => link.markdown(label),
            None if id.starts_with("https://") => format!("[{label}]({id})"),
            None => continue,
        };
        out.push_str(before);
        out.push_str(&link);
        at = range.end;
    }
    out.push_str(text.get(at..part.end).unwrap_or_default());
    out
}

/// Writes text over the selection, with its links to threads as chips.
pub fn insert(edit: &mut TextEdit, text: &str, workspace: Option<u128>) {
    let new = restore(text, workspace);
    let mut at = 0;
    for (range, id) in new.pills().take(MAX_CHIPS) {
        if let (Some(before), Some(label)) =
            (new.text.get(at..range.start), new.text.get(range.clone()))
        {
            if !before.is_empty() {
                edit.insert(before);
            }
            edit.insert_pill(id, label);
            at = range.end;
        }
    }
    edit.insert(new.text.get(at..).unwrap_or_default());
}

/// A saved draft back in the editor: Markdown links to threads in this workspace become chips.
pub fn restore(text: &str, workspace: Option<u128>) -> TextEdit {
    let mut plain = String::with_capacity(text.len());
    let mut marks = Vec::new();
    let mut at = 0;
    for found in thread_link::find(text).into_iter().take(MAX_CHIPS) {
        let (Some(before), Some(label)) = (text.get(at..found.range.start), found.label) else {
            continue;
        };
        if Some(found.link.workspace) != workspace {
            continue;
        }
        plain.push_str(before);
        let start = plain.len();
        plain.push_str(&chip_label(&label));
        marks.push(MarkRange {
            start,
            end: plain.len(),
            mark: Mark::Pill(found.link.url()),
        });
        at = found.range.end;
    }
    plain.push_str(text.get(at..).unwrap_or_default());
    let mut edit = TextEdit::new(plain);
    if !marks.is_empty() {
        edit.set_marks(marks);
    }
    edit
}

/// The composer's thread chips: a pasted link to a thread here becomes one, a click opens
/// the thread, and copying a chip copies its link.
pub fn thread_chips(field: El, n: u8, c: Colors) -> El {
    field
        .pill_style(move |id| crate::inline::chip(id, c))
        .pill_icon(|id| match ThreadLink::parse(id) {
            Some(_) => Some(Icon::Prompt.symbol()),
            None if id.starts_with("https://") => Some(Icon::Pull.symbol()),
            None => crate::inline::icon(id).map(Icon::symbol),
        })
        .pill_copy_text(|id| match ThreadLink::parse(id) {
            Some(link) => Some(link.url()),
            None => id.starts_with("https://").then(|| id.to_owned()),
        })
        .on_input_paste(move |s: &mut Studio, content, tx| s.paste_threads(n, content, tx))
        .on_pill_press(|s: &mut Studio, id, _, tx| {
            if crate::inline::styled(id) {
                return false;
            }
            if id.starts_with("https://") {
                s.browse_to(id, tx);
            } else {
                s.open_link(id, tx);
            }
            true
        })
}

fn chip_label(title: &str) -> String {
    let flat: String = title
        .chars()
        .take(256)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let flat = flat.trim();
    if flat.is_empty() {
        "Thread".into()
    } else {
        flat.to_owned()
    }
}

impl Studio {
    pub fn thread_link(&self, thread: i64) -> Option<ThreadLink> {
        Some(ThreadLink {
            workspace: self.data.workspace?,
            thread,
        })
    }

    /// T3 Code's Copy reference: the linked pull request, otherwise the thread link.
    pub fn reference(&self, thread: i64) -> Option<Reference> {
        match self.thread(thread).and_then(|t| t.pull.clone()) {
            Some(url) => Some(Reference::Pull(url)),
            None => self.thread_link(thread).map(Reference::Thread),
        }
    }

    pub fn reference_input(&mut self, input: Input, tx: &mut Tx) {
        let copy = match input {
            Input::Menu(open) => {
                self.toggle_thread_menu(open);
                return;
            }
            Input::Reference(id) => self.reference(id).map(|r| (r.text(), r.copied())),
            Input::Link(id) => self.thread_link(id).map(|l| (l.url(), "Thread copied")),
        };
        self.close_thread_menus();
        let Some((value, done)) = copy else {
            self.note = Some("This workspace has no thread links. Reload BooCode.".into());
            return;
        };
        tx.copy(value);
        self.note = Some(done.into());
        tx.announce(done, rune::LiveRegion::Polite);
    }

    /// Opens the thread a link names, or says why it cannot.
    pub fn open_link(&mut self, url: &str, tx: &mut Tx) {
        let Some(link) = ThreadLink::parse(url) else {
            return;
        };
        let Some(store) = &self.store else { return };
        match store.linked_thread(link) {
            Ok(t) => self.select(
                Target {
                    project: t.project,
                    thread: Some(t.id),
                    parent: None,
                },
                tx,
            ),
            Err(e) => self.note = Some(e.to_string()),
        }
    }

    /// Opens the thread `p3code open LINK` asked for.
    pub fn open_requested(&mut self, tx: &mut Tx) {
        if let Some(id) = self.pending.open.take()
            && let Some(link) = self.thread_link(id)
        {
            self.open_link(&link.url(), tx);
        }
    }

    /// The pasted text with each link to a thread here replaced by a chip naming it.
    /// Returns false, so the field pastes as usual, when there is none.
    pub fn paste_threads(&mut self, n: u8, content: &ClipboardContent, tx: &mut Tx) -> bool {
        self.insert_threads(n, content.text(), tx)
    }

    /// Inserts text at the caret of pane `n` with links to threads here as chips. False,
    /// with nothing inserted, when the text names no thread here.
    pub fn insert_threads(&mut self, n: u8, text: &str, tx: &mut Tx) -> bool {
        let chips = self.chips(text);
        if chips.is_empty() {
            return false;
        }
        let Some(pane) = self.pane_mut(n) else {
            return false;
        };
        let mut at = 0;
        for (range, url, title) in &chips {
            pane.draft
                .insert(text.get(at..range.start).unwrap_or_default());
            pane.draft.insert_pill(url.as_str(), title);
            at = range.end;
        }
        pane.draft.insert(text.get(at..).unwrap_or_default());
        self.draft_changed(tx);
        let said = if chips.len() == 1 {
            "Thread added to the draft"
        } else {
            "Threads added to the draft"
        };
        tx.announce(said, rune::LiveRegion::Polite);
        true
    }

    fn chips(&self, text: &str) -> Vec<(Range<usize>, String, String)> {
        let Some(workspace) = self.data.workspace else {
            return Vec::new();
        };
        thread_link::find(text)
            .into_iter()
            .filter(|f| f.link.workspace == workspace)
            .filter_map(|f| {
                let title = self.thread(f.link.thread).map_or_else(
                    || {
                        let store = self.store.as_ref()?;
                        store.thread_by_id(f.link.thread).ok().map(|t| t.title)
                    },
                    |t| Some(self.display_title(t).to_owned()),
                )?;
                Some((f.range, f.link.url(), chip_label(&title)))
            })
            .take(MAX_CHIPS)
            .collect()
    }
}

#[cfg(test)]
mod tests;
