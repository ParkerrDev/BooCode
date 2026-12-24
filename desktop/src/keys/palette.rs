//! The list behind Ctrl+K: every command with its shortcut, found by typing
//! and run with Enter or a click.
use super::{COMMANDS, FIXED, Input, view::caps};
use crate::{
    Action, Panel, Studio,
    controls::{CAPTION, Icon, LABEL, button, named, scroll},
};
use rune::{El, Key, Tx, col, el, row, text, text_input};

/// One line of the list.
pub struct Entry {
    pub title: &'static str,
    group: &'static str,
    keys: String,
    /// The command it runs. A key that only means something where it is
    /// pressed has none.
    id: Option<&'static str>,
}

/// Whether every word typed is somewhere in the line, keys included, so both
/// "new thr" and "ctrl n" find New thread. A single letter has to be a key or
/// begin a word, as it is in nearly every line.
fn found(entry: &Entry, query: &str) -> bool {
    let words = format!(
        "{} {} {} {}",
        entry.title,
        entry.group,
        entry.keys,
        super::parts(&entry.keys).join(" ")
    )
    .to_lowercase();
    query.split_whitespace().take(8).all(|part| {
        if part.chars().count() == 1 {
            words.split_whitespace().any(|word| word.starts_with(part))
        } else {
            words.contains(part)
        }
    })
}

impl Studio {
    /// The lines that match what is typed, best first: a title that starts
    /// with it comes before one that merely has it.
    pub fn palette(&self) -> Vec<Entry> {
        let (send, newline) = self.send_keys();
        let fixed = |title: &'static str, keys: &str| Entry {
            title,
            group: "Keys",
            keys: keys.to_owned(),
            id: None,
        };
        let commands = COMMANDS.iter().filter(|c| c.id != "help").map(|c| Entry {
            title: c.title,
            group: c.group,
            keys: self.keys.of(c).first().map_or_default(|k| (*k).to_owned()),
            id: Some(c.id),
        });
        let mut list: Vec<Entry> = commands
            .chain([fixed("Send", send), fixed("New line", newline)])
            .chain(FIXED.iter().map(|(title, _, keys)| fixed(title, keys)))
            .chain([
                fixed("Cite selection", "mod+shift+e"),
                fixed("Close", "Esc"),
            ])
            .collect();
        let query = self.keys.find.text.trim().to_lowercase();
        if !query.is_empty() {
            list.retain(|entry| found(entry, &query));
            let typed: Vec<&str> = query.split([' ', '+']).filter(|p| !p.is_empty()).collect();
            list.sort_by_key(|entry| {
                let keys = super::parts(&entry.keys);
                let same = keys.len() == typed.len()
                    && keys
                        .iter()
                        .zip(&typed)
                        .all(|(k, t)| k.to_lowercase() == **t);
                (!same, !entry.title.to_lowercase().starts_with(&query))
            });
        }
        list
    }

    /// The line Enter runs: the one the arrows are on, or the first that runs.
    fn palette_row(&self, list: &[Entry]) -> Option<usize> {
        self.keys
            .at
            .filter(|at| list.get(*at).is_some_and(|e| e.id.is_some()))
            .or_else(|| list.iter().position(|e| e.id.is_some()))
    }

    pub fn open_palette(&mut self, tx: &mut Tx) {
        self.keys.find.clear();
        self.keys.at = None;
        tx.focus("palette-filter", false);
    }

    fn palette_key(&mut self, key: &Key, tx: &mut Tx) -> bool {
        let list = self.palette();
        let now = self.palette_row(&list);
        match key {
            Key::Enter => {
                if let Some(id) = now.and_then(|at| list.get(at)).and_then(|e| e.id) {
                    self.run_command(id, tx);
                }
            }
            Key::Up | Key::Down => {
                let runs = |at: &usize| list.get(*at).is_some_and(|e| e.id.is_some());
                let at = now.unwrap_or_default();
                let next = if *key == Key::Down {
                    (at.saturating_add(1)..list.len())
                        .find(runs)
                        .or_else(|| (0..list.len()).find(runs))
                } else {
                    (0..at)
                        .rev()
                        .find(runs)
                        .or_else(|| (0..list.len()).rev().find(runs))
                };
                self.keys.at = next;
                if let Some(at) = next {
                    tx.scroll_into_view(format!("palette-{at}"));
                }
            }
            _ => return false,
        }
        true
    }

    /// Runs a command as its shortcut would from the conversation.
    pub(super) fn run_command(&mut self, id: &str, tx: &mut Tx) {
        self.panel = None;
        match self.command_action(id) {
            Some(action) => self.act(action, tx),
            None => self.note = Some("That does not apply here yet. Open a thread first.".into()),
        }
        if self.panel.is_none() {
            self.focus_editor(tx);
        }
    }

    pub fn palette_view(&self) -> El {
        let c = self.data.colors;
        let list = self.palette();
        let at = self.palette_row(&list);
        let searching = !self.keys.find.text.trim().is_empty();
        let mut rows = scroll("palette-list").gap(1.).px(8.).py(6.);
        let mut group = "";
        for (i, entry) in list.iter().enumerate() {
            if !searching && entry.group != group {
                group = entry.group;
                rows = rows.child(
                    row()
                        .h(28.)
                        .px(10.)
                        .pt(8.)
                        .center_y()
                        .child(text(group).font(CAPTION).color(c.muted)),
                );
            }
            rows = rows.child(self.palette_line(entry, i, at == Some(i)));
        }
        if list.is_empty() {
            rows = rows.child(
                row().h(96.).center().child(
                    text("No shortcut or command matches.")
                        .font(LABEL)
                        .color(c.muted),
                ),
            );
        }
        col()
            .grow(1.)
            .min_h(0.)
            .child(self.palette_filter())
            .child(el().h(1.).w_full().fill(c.line.alpha(0.6)))
            .child(rows)
            .child(el().h(1.).w_full().fill(c.line.alpha(0.6)))
            .child(
                row().h(42.).px(8.).center_y().child(
                    named(
                        "palette-change",
                        "Change shortcuts",
                        Icon::Keyboard,
                        c,
                        Action::Keys(Input::Page),
                    )
                    .h(28.),
                ),
            )
    }

    fn palette_filter(&self) -> El {
        let c = self.data.colors;
        let hint = "Search shortcuts and commands";
        let field = text_input(&self.keys.find, LABEL)
            .key("palette-filter")
            .single_line()
            .label(hint)
            .placeholder(hint, c.muted)
            .color(c.text)
            .min_w(0.)
            .grow(1.)
            .shrink()
            .on_edit(|s: &mut Self| {
                s.keys.at = None;
                &mut s.keys.find
            })
            .on_input_key(|s: &mut Self, e, tx| s.palette_key(&e.key, tx));
        row()
            .h(46.)
            .px(16.)
            .gap(9.)
            .center_y()
            .child(Icon::Search.draw(16., c.muted))
            .child(field)
    }

    fn palette_line(&self, entry: &Entry, index: usize, on: bool) -> El {
        let c = self.data.colors;
        let words = text(entry.title)
            .font(LABEL)
            .color(c.text)
            .grow(1.)
            .min_w(0.)
            .shrink()
            .truncate();
        let line = match entry.id {
            Some(id) => button(
                format!("palette-{index}"),
                entry.title,
                c,
                Action::Keys(Input::Run(id)),
            )
            .role("option"),
            None => row()
                .key(format!("palette-{index}"))
                .center_y()
                .gap(8.)
                .px(9.),
        };
        let line = line
            .h(34.)
            .radius(c.soft(7.))
            .fill(c.text.alpha(if on { 0.07 } else { 0. }))
            .child(words);
        if entry.keys.is_empty() {
            line
        } else {
            line.child(caps(&entry.keys, c))
        }
    }
}

impl Studio {
    /// Settings, on the page where shortcuts are changed.
    pub(super) fn open_keys_page(&mut self, tx: &mut Tx) {
        self.show(Panel::Settings, tx);
        self.set_section(crate::settings::Page::Shortcuts);
    }
}
