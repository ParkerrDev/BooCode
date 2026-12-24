//! Finding prompts as you type. Threads are found in the sidebar.
pub mod cursor;
pub mod threads;
use crate::{
    Action, Panel, Studio,
    controls::{Icon, LABEL, button, scroll, small},
};
use rune::{El, TextEdit, Tx, col, row, text, text_input};

/// The height of a search field in a popup.
pub const FIELD: f32 = 28.;
const PAD: f32 = 6.;
const GAP: f32 = 4.;
/// A one-line row and the space under it.
const LINE: f32 = 27.;
/// The rows a popup shows before it scrolls.
const MOST: usize = 7;

/// What the results on screen answer.
#[derive(Default)]
pub struct State {
    query: String,
    /// The row the arrows are on in a popup over the composer.
    pub at: usize,
}

/// A field with a magnifier in it. What it finds follows the typing.
pub fn search_field(edit: &TextEdit, input: El, c: crate::theme::Colors) -> El {
    row()
        .grow(1.)
        .min_w(0.)
        .shrink()
        .center_y()
        .px(9.)
        .gap(7.)
        .h(FIELD)
        .radius(c.round(8.))
        .fill(c.surface)
        .border(1., if edit.focused { c.signal } else { c.line })
        .child(Icon::Search.draw(14., c.muted))
        .child(input)
}

impl Studio {
    /// The search field of the open panel. Enter takes the first result.
    pub fn finder(&self, hint: &'static str) -> El {
        let c = self.data.colors;
        let input = text_input(&self.field, LABEL)
            .key("field")
            .single_line()
            .label(hint)
            .placeholder(hint, c.muted)
            .color(c.text)
            .w_full()
            .on_edit(|s: &mut Self| &mut s.field)
            .on_input_change(|s: &mut Self, _| s.searching.at = 0)
            .on_input_key(Self::finder_key)
            .on_submit(|s: &mut Self, tx| s.take_first(tx));
        search_field(&self.field, input, c)
    }

    fn take_first(&mut self, tx: &mut Tx) {
        let typed = !self.field.text.trim().is_empty();
        match self.panel {
            Some(Panel::Actions) if typed => self.add_first_action(tx),
            Some(Panel::Catalog) if typed && !self.pending.search => {
                // The whole page. The popup's arrows answer Enter themselves.
                if let Some(id) = self.first_draft() {
                    self.act(Action::Drafts(crate::drafts::Input::Insert(id)), tx);
                } else if !self.shown_prompts().is_empty() {
                    self.act(Action::Reuse(0), tx);
                }
            }
            Some(Panel::Stash) if typed => {
                if let Some(id) = self.first_draft() {
                    self.act(Action::Drafts(crate::drafts::Input::Restore(id)), tx);
                }
            }
            _ => (),
        }
    }

    /// Starts over with an empty field.
    pub fn reset_search(&mut self) {
        self.searching = State::default();
        self.matches = None;
    }

    /// Looks up what the field says now, one search at a time.
    pub fn poll_search(&mut self) -> bool {
        use crate::worker::Search;
        if self.panel != Some(Panel::Catalog) || self.editing_draft() {
            return false;
        }
        let query = self.field.text.trim().to_owned();
        if self.pending.search || query == self.searching.query {
            return false;
        }
        if query.is_empty() {
            self.reset_search();
            return true;
        }
        let Some(worker) = &self.worker else {
            return false;
        };
        match worker.search(query.clone(), Search::Prompts) {
            Ok(()) => self.pending.search = true,
            Err(e) => self.note = Some(e.to_string()),
        }
        self.searching.query = query;
        false
    }

    /// Takes the results in, unless the field was emptied meanwhile.
    pub fn search_result<T>(&mut self, result: Result<T, String>) -> Option<T> {
        self.pending.search = false;
        match result {
            Ok(found) => (!self.searching.query.is_empty()).then_some(found),
            Err(error) => {
                self.note = Some(error);
                None
            }
        }
    }

    pub fn shown_prompts(&self) -> &[String] {
        self.matches.as_ref().unwrap_or(&self.data.overview.prompts)
    }

    fn hint(&self, words: &'static str) -> El {
        text(words)
            .font(LABEL)
            .color(self.data.colors.muted)
            .wrap()
            .px(6.)
            .py(5.)
    }

    /// The prompt catalog over the composer.
    pub(crate) fn catalog_menu(&self) -> El {
        let head = row()
            .center_y()
            .gap(2.)
            .child(self.finder("Search prompts"))
            .child(self.full_page("all-prompts", Panel::Catalog));
        compact(head, self.catalog_rows(LINE - 1.))
    }

    /// The arrow that opens a popup's whole page. Every popup over the
    /// composer has it at its top right, and the page is nowhere else.
    pub(crate) fn full_page(&self, key: &'static str, panel: Panel) -> El {
        small(
            key,
            "Open the full page",
            Icon::Out,
            self.data.colors,
            Action::Page(panel),
        )
    }

    /// No taller than what is in it, whatever is typed.
    pub(crate) fn catalog_height(&self) -> f32 {
        let prompts = self.data.overview.prompts.len();
        let drafts = self.draft_rows_height(LINE);
        (tall(prompts.clamp(1, MOST), LINE) + drafts + frame_height()).min(248.)
    }

    /// The catalog page: its habits, then every prompt.
    pub(crate) fn catalog(&self) -> El {
        col()
            .grow(1.)
            .gap(12.)
            .min_h(0.)
            .child(row().child(self.finder("Search prompts")))
            .child(self.catalog_rows(38.))
    }

    fn catalog_rows(&self, height: f32) -> El {
        let c = self.data.colors;
        let items = self.shown_prompts();
        let picked = self.popup_row();
        let list = scroll("catalog").gap(1.).children(self.habits_view());
        let mut list = self.project_draft_rows(list, height);
        if items.is_empty() && self.first_draft().is_none() {
            list = list.child(self.hint(if self.matches.is_some() {
                "No matches. Try fewer words."
            } else {
                "Prompts you send are kept here to use again."
            }));
        }
        for (index, prompt) in items.iter().take(500).enumerate() {
            let value = line_of(prompt);
            let item = button(
                format!("reuse-{index}"),
                value.clone(),
                c,
                Action::Reuse(index),
            )
            .h(height)
            .px(8.)
            .fill(c.picked(picked == Some(cursor::Row::Prompt(index))))
            .help("Add to the prompt")
            .child(text(value).font(LABEL).color(c.text).shrink().truncate());
            list = list.child(item);
        }
        list
    }
}

/// The start of a prompt on one line.
pub fn line_of(body: &str) -> String {
    let start: String = body.chars().take(400).collect();
    let line = start.split_whitespace().collect::<Vec<_>>().join(" ");
    line.chars().take(200).collect()
}

fn compact(head: El, list: El) -> El {
    col()
        .w_full()
        .grow(1.)
        .min_h(0.)
        .padding(PAD)
        .gap(GAP)
        .child(head)
        .child(list)
}

fn frame_height() -> f32 {
    PAD.mul_add(2., FIELD) + GAP
}

fn tall(rows: usize, line: f32) -> f32 {
    f32::from(u16::try_from(rows).unwrap_or(u16::MAX)) * line
}

#[cfg(test)]
#[path = "search/tests.rs"]
mod tests;
