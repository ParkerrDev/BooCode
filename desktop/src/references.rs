//! Thread references, as in T3 Code. Copy reference copies the thread's linked
//! pull request, or else its link, and Copy link always copies the link. A
//! pasted link to a thread here becomes a chip that names it.

use crate::{
    Action, Studio, Target,
    controls::{CAPTION, Icon, LABEL, button},
    theme::Colors,
};
use omarchycode::thread_link::{self, Reference, ThreadLink};
use rune::{Align, ClipboardContent, El, Mark, MarkRange, Side, TextEdit, Tx, col, row, text};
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

/// The draft as it is sent and saved: each thread chip becomes a Markdown link with its title.
pub fn markdown(edit: &TextEdit) -> String {
    let text = &edit.text;
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for (range, id) in edit.pills().take(MAX_CHIPS) {
        let (Some(before), Some(label), Some(link)) = (
            text.get(at..range.start),
            text.get(range.clone()),
            ThreadLink::parse(id),
        ) else {
            continue;
        };
        out.push_str(before);
        out.push_str(&link.markdown(label));
        at = range.end;
    }
    out.push_str(text.get(at..).unwrap_or_default());
    out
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
        .pill_colors(c.text.alpha(0.08), Some(c.text))
        .pill_icon(|id| ThreadLink::parse(id).map(|_| Icon::Prompt.symbol()))
        .pill_copy_text(|id| ThreadLink::parse(id).map(|l| l.url()))
        .on_input_paste(move |s: &mut Studio, content, tx| s.paste_threads(n, content, tx))
        .on_pill_press(|s: &mut Studio, id, _, tx| {
            s.open_link(id, tx);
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

/// The pull request number a GitHub URL ends with, for the menu.
fn pull_label(url: &str) -> String {
    url.rsplit('/')
        .next()
        .filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        .map_or_else(|| "Pull request".into(), |n| format!("PR #{n}"))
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
                self.references.menu = open.filter(|id| self.references.menu != Some(*id));
                return;
            }
            Input::Reference(id) => self.reference(id).map(|r| (r.text(), r.copied())),
            Input::Link(id) => self.thread_link(id).map(|l| (l.url(), "Thread copied")),
        };
        self.references.menu = None;
        let Some((value, done)) = copy else {
            self.note = Some("This workspace has no thread links. Reload P3 Code.".into());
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

    /// The thread menu, beside the row it belongs to. It offers only what can be copied.
    pub fn thread_menu(&self) -> Option<El> {
        let id = self.references.menu?;
        let reference = self.reference(id)?;
        self.thread_link(id)?;
        let c = self.data.colors;
        let what = match &reference {
            Reference::Pull(url) => pull_label(url),
            Reference::Thread(_) => "Thread link".into(),
        };
        let shortcut = if cfg!(target_os = "macos") {
            "⇧⌘C"
        } else {
            "Ctrl Shift C"
        };
        let items = col()
            .gap(1.)
            .padding(5.)
            .child(
                self.menu_item(
                    "thread-menu-reference",
                    "Copy reference",
                    Icon::Copy,
                    Input::Reference(id),
                )
                .help(format!("{what} · {shortcut}"))
                .child(text(what).font(CAPTION).color(c.muted)),
            )
            .child(self.menu_item("thread-menu-link", "Copy link", Icon::Link, Input::Link(id)));
        Some(
            col()
                .key("thread-menu")
                .w(230.)
                .fill(c.surface.mix(c.text, 0.012))
                .radius(10.)
                .border(1., c.text.alpha(0.16))
                .anchored_fit(format!("thread-row-{id}"), Side::Bottom, Align::End, 4.)
                .modal_tx(true, |s: &mut Self, _| s.references.menu = None)
                .child(items),
        )
    }

    fn menu_item(&self, key: &'static str, label: &'static str, icon: Icon, input: Input) -> El {
        let c = self.data.colors;
        button(key, label, c, Action::Reference(input))
            .h(32.)
            .gap(9.)
            .child(icon.draw(15., c.muted))
            .child(row().grow(1.).child(text(label).font(LABEL).color(c.text)))
    }
}

#[cfg(test)]
mod tests;
