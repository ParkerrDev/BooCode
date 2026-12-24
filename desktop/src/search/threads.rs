//! Finding threads in the sidebar's own search box, as T3 Code does: the
//! results take the list's place while there is something typed.
use crate::{
    Action, Panel, Studio,
    controls::{BADGE, Icon, LABEL, scroll, small},
};
use omarchycode::Target;
use rune::{El, Key, KeyEvent, TextEdit, Tx, col, row, text, text_input};
use std::cell::Cell;

const FIELD: &str = "thread-search";
/// The most results drawn.
const ROWS: usize = 100;

#[derive(Default)]
pub struct State {
    pub edit: TextEdit,
    /// What the results answer.
    query: String,
    pub found: Option<Vec<i64>>,
    waiting: bool,
    /// The result Enter opens.
    at: usize,
    /// The window has no room for the sidebar beside a thread.
    pub narrow: Cell<bool>,
}

impl State {
    fn typed(&self) -> &str {
        self.edit.text.trim()
    }

    fn empty(&mut self) {
        self.edit.clear();
        self.query.clear();
        self.found = None;
        self.at = 0;
    }
}

impl Studio {
    /// The search box, always in the sidebar.
    pub(crate) fn thread_search_box(&self) -> El {
        let c = self.data.colors;
        let edit = &self.finding.edit;
        let input = text_input(edit, LABEL)
            .key(FIELD)
            .single_line()
            .label("Search threads")
            .placeholder("Search", c.muted)
            .color(c.text)
            .min_w(0.)
            .grow(1.)
            .shrink()
            .on_edit(|s: &mut Self| &mut s.finding.edit)
            .on_input_key(Self::thread_search_key);
        let mut field = row()
            .key("find")
            .center_y()
            .h(32.)
            .pl(9.)
            .pr(5.)
            .gap(8.)
            .radius(c.round(8.))
            .fill(c.text.alpha(0.045))
            .border(
                1.,
                if edit.focused {
                    c.signal
                } else {
                    c.text.alpha(0.06)
                },
            )
            .child(Icon::Search.draw(15., c.muted))
            .child(input);
        if edit.text.is_empty() {
            field = field.children(self.search_keys(edit.focused));
        } else {
            let clear = Action::Thread(crate::threads::Input::SearchClear);
            field = field.child(
                small("find-clear", "Clear search", Icon::X, c, clear)
                    .w(22.)
                    .h(22.),
            );
        }
        field
    }

    /// The shortcut at the end of the empty box, as T3 Code shows it.
    fn search_keys(&self, focused: bool) -> Option<El> {
        let c = self.data.colors;
        let keys = self.keys.label("search");
        let shown = !focused && !keys.is_empty() && self.splits.rail() >= 230.;
        shown.then(|| {
            row()
                .key("find-keys")
                .center()
                .h(20.)
                .px(5.)
                .radius(c.soft(4.))
                .fill(c.text.alpha(if self.cues.shown { 0.16 } else { 0.07 }))
                .child(text(keys.replace(' ', "+")).font(BADGE).color(c.muted))
        })
    }

    fn thread_search_key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        let last = self
            .finding
            .found
            .as_ref()
            .map_or(0, |f| f.len().min(ROWS).saturating_sub(1));
        match event.key {
            Key::Down => self.finding.at = self.finding.at.saturating_add(1).min(last),
            Key::Up => self.finding.at = self.finding.at.saturating_sub(1),
            Key::Enter => self.open_found(tx),
            Key::Escape => self.clear_thread_search(tx),
            _ => return false,
        }
        true
    }

    fn open_found(&mut self, tx: &mut Tx) {
        let id = self
            .finding
            .found
            .as_ref()
            .and_then(|ids| ids.get(self.finding.at))
            .copied();
        if let Some(t) = id.and_then(|id| self.thread(id)) {
            let target = Target {
                project: t.project,
                thread: Some(t.id),
                parent: None,
            };
            self.act(Action::Select(target), tx);
        }
    }

    /// Puts the cursor in the box, and the sidebar on screen if it was away.
    pub(crate) fn open_thread_search(&mut self, tx: &mut Tx) {
        if self.finding.narrow.get() {
            self.show(Panel::Navigation, tx);
        } else {
            self.sidebar = true;
            if self.panel.is_some_and(|p| self.popup(p)) {
                self.dismiss(tx);
            }
        }
        tx.focus(FIELD, true);
    }

    pub(crate) fn clear_thread_search(&mut self, tx: &mut Tx) {
        self.finding.empty();
        self.focus_editor(tx);
    }

    /// Looks up what the box says now, one search at a time.
    pub(crate) fn poll_thread_search(&mut self) -> bool {
        if self.finding.waiting || self.finding.typed() == self.finding.query {
            return false;
        }
        let query = self.finding.typed().to_owned();
        self.finding.query.clone_from(&query);
        self.finding.at = 0;
        if query.is_empty() {
            self.finding.found = None;
            return true;
        }
        let Some(worker) = &self.worker else {
            return false;
        };
        match worker.search(query, crate::worker::Search::Threads) {
            Ok(()) => self.finding.waiting = true,
            Err(e) => self.note = Some(e.to_string()),
        }
        false
    }

    pub(crate) fn found_threads(&mut self, result: Result<Vec<i64>, String>) {
        self.finding.waiting = false;
        match result {
            Ok(ids) => self.finding.found = (!self.finding.query.is_empty()).then_some(ids),
            Err(error) => self.note = Some(error),
        }
    }

    /// The results where the threads were, or nothing while none are asked for.
    pub(crate) fn thread_results(&self) -> Option<El> {
        let ids = self.finding.found.as_ref()?;
        let c = self.data.colors;
        let mut list = scroll("thread-results").gap(2.);
        if ids.is_empty() {
            list = list.child(
                text("No threads found")
                    .font(LABEL)
                    .color(c.muted)
                    .padding(10.),
            );
        }
        let rows = ids.iter().filter_map(|id| self.thread(*id)).take(ROWS);
        for (at, t) in rows.enumerate() {
            let on = at == self.finding.at;
            list = list.child(
                self.thread_item(t)
                    .fill(c.text.alpha(if on { 0.09 } else { 0. })),
            );
        }
        Some(col().grow(1.).min_h(0.).child(list))
    }
}
