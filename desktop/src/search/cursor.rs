//! The arrow keys in the popups over the composer. One row is picked at all
//! times, the first until an arrow moves it, and Enter does what a click on
//! it does. Ctrl+Enter runs an action at once.
use crate::{Action, Panel, Studio, actions::Use, drafts::Input};
use rune::{Key, KeyEvent, Tx};

/// The most rows the arrows go through.
const ROWS: usize = 512;

/// A row of the open popup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    /// One of this project's actions, by name, and its revision.
    Own(String, u64),
    /// An action shared with `ActionShell`, by name.
    Shared(String),
    /// A saved draft: its place in the list and its id.
    Draft(usize, String),
    /// A sent prompt, by its place in the results.
    Prompt(usize),
}

impl Row {
    fn key(&self) -> String {
        match self {
            Self::Own(_, revision) => format!("action-{revision}"),
            Self::Shared(name) => format!("shell-{name}"),
            Self::Draft(at, _) => format!("draft-{at}"),
            Self::Prompt(at) => format!("reuse-{at}"),
        }
    }
}

impl Studio {
    /// What the open popup lists now, top to bottom.
    fn popup_rows(&self) -> Vec<Row> {
        if self.library_ui.page_mode {
            return Vec::new();
        }
        let mut rows = match self.panel {
            Some(Panel::Actions) => self.action_menu_rows(),
            Some(Panel::Catalog) => {
                let drafts = self.draft_ids().map(|(at, id)| Row::Draft(at, id));
                let prompts = (0..self.shown_prompts().len()).map(Row::Prompt);
                drafts.chain(prompts).take(ROWS).collect()
            }
            _ => Vec::new(),
        };
        rows.truncate(ROWS);
        rows
    }

    /// The row Enter takes.
    pub(crate) fn popup_row(&self) -> Option<Row> {
        let mut rows = self.popup_rows();
        let last = rows.len().checked_sub(1)?;
        Some(rows.swap_remove(self.searching.at.min(last)))
    }

    /// The keys of a popup's search field, before the field reads them.
    pub(super) fn finder_key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        let rows = self.popup_rows();
        let Some(last) = rows.len().checked_sub(1) else {
            return false;
        };
        let at = self.searching.at.min(last);
        let next = match event.key {
            Key::Down if at == last => 0,
            Key::Down => at.saturating_add(1),
            Key::Up if at == 0 => last,
            Key::Up => at.saturating_sub(1),
            Key::Enter => {
                if let Some(row) = rows.into_iter().nth(at) {
                    self.take_row(row, event.mods.cmd, tx);
                }
                return true;
            }
            _ => return false,
        };
        self.searching.at = next;
        if let Some(row) = rows.get(next) {
            tx.scroll_into_view(row.key());
        }
        true
    }

    fn take_row(&mut self, row: Row, run: bool, tx: &mut Tx) {
        match row {
            Row::Own(name, _) if run => self.act(Action::Use(Use::Start(name)), tx),
            Row::Own(name, _) => {
                self.pick_action(name);
                tx.focus("name", false);
            }
            Row::Shared(name) => self.take_shell(&name, run, tx),
            // What is typed has not been looked up yet.
            Row::Draft(..) | Row::Prompt(_) if self.pending.search => (),
            Row::Draft(_, id) => self.act(Action::Drafts(Input::Insert(id)), tx),
            Row::Prompt(at) => self.act(Action::Reuse(at), tx),
        }
    }
}
