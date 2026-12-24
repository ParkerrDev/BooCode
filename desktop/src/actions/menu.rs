use super::{ActionRevision, Use, description};
use crate::{
    Action, Panel, Studio,
    controls::{CAPTION, Icon, LABEL, button, scroll, small},
    search::cursor::Row,
};
use rune::{El, col, el, row, text};

/// Requests that can become a first action.
const STARTERS: [&str; 2] = [
    "How many lines are in README.md?",
    "Branch name: Improve search",
];

impl Studio {
    /// The Actions popup over the composer: a search, one short row for each
    /// action, and the picked one's inputs right under it.
    pub(super) fn action_menu(&self) -> El {
        let c = self.data.colors;
        let page = self.show_lesson(
            col()
                .w_full()
                .grow(1.)
                .min_h(0.)
                .padding(8.)
                .gap(6.)
                .child(self.action_menu_head()),
        );
        if let Some(error) = &self.library.error {
            let page = page.child(self.action_error(error).padding(6.));
            if self.shell_shown() {
                page.child(self.shell_rows(scroll("action-list").gap(1.)))
            } else {
                page.child(el().grow(1.))
            }
        } else if self.library.loading {
            page.child(text("Reading project history…").font(LABEL).color(c.muted))
                .child(el().grow(1.))
        } else {
            self.action_rows(self.missing_action_hint(page))
        }
    }

    fn action_menu_head(&self) -> El {
        let c = self.data.colors;
        row()
            .center_y()
            .gap(4.)
            .child(self.finder("Search actions"))
            .child(
                small(
                    "experiments",
                    "Experiments",
                    Icon::Flask,
                    c,
                    Action::Experiment(crate::experiments::Input::Open),
                )
                .help("Improve the thread organizer with Auto Hillclimb"),
            )
            .children(self.new_action_button())
            .child(self.full_page("all-actions", Panel::Actions))
    }

    /// Tall enough for a few actions and the picked one's inputs, no taller.
    pub fn action_menu_height(&self) -> f32 {
        let calm = self.library.error.is_none() && !self.library.loading;
        if self.shell_shown() {
            return 420.;
        }
        let empty = calm && self.library.log.actions.is_empty() && self.field.text.is_empty();
        if empty { 232. } else { 340. }
    }

    /// The rows the arrow keys go through: this project's, then the shared.
    pub(crate) fn action_menu_rows(&self) -> Vec<Row> {
        if self.library.loading || self.library.error.is_some() && !self.shell_shown() {
            return Vec::new();
        }
        let query = self.field.text.trim().to_lowercase();
        let own: &[_] = if self.library.error.is_some() {
            &[]
        } else {
            &self.matching_actions(&query)
        };
        own.iter()
            .map(|a| Row::Own(a.action.clone(), a.revision))
            .chain(self.shared_rows())
            .collect()
    }

    fn action_rows(&self, page: El) -> El {
        let query = self.field.text.trim().to_lowercase();
        let records = self.matching_actions(&query);
        let at = self.popup_row();
        let mut list = scroll("action-list").gap(1.);
        if self.shell_shown() && !records.is_empty() {
            list = list.child(self.action_group("This project"));
        } else if !self.shell_shown() && records.is_empty() {
            return page.child(self.no_actions(&query)).child(el().grow(1.));
        }
        for item in records {
            let open = !self.shell_picked() && self.library.selected.as_ref() == Some(&item.action);
            let here = at == Some(Row::Own(item.action.clone(), item.revision));
            list = list.child(self.action_line(item, open || here));
            if open {
                list = list.child(self.action_inputs(item));
            }
        }
        page.child(if self.shell_shown() {
            self.shell_rows(list)
        } else {
            list
        })
    }

    /// Nothing is learned without a review, so say how the first one is made.
    pub(super) fn no_actions(&self, query: &str) -> El {
        let c = self.data.colors;
        let note = |line: &'static str| text(line).font(LABEL).color(c.muted).wrap().px(6.);
        if !query.is_empty() {
            return note("No matching actions.");
        }
        let mut block = col().min_w(0.).gap(2.).child(
            note("No actions here yet. Ask one of these, then open Actions on the reply and choose Learn.")
                .pb(6.),
        );
        for (index, starter) in STARTERS.into_iter().enumerate() {
            block = block.child(
                button(
                    format!("starter-{index}"),
                    starter,
                    c,
                    Action::Use(Use::Model(starter.into())),
                )
                .h(30.)
                .help("Put this in the prompt")
                .child(Icon::Edit.draw(14., c.muted))
                .child(
                    text(starter)
                        .font(LABEL)
                        .color(c.text)
                        .min_w(0.)
                        .shrink()
                        .truncate(),
                ),
            );
        }
        block
    }

    fn action_line(&self, item: &ActionRevision, current: bool) -> El {
        let c = self.data.colors;
        let label = match description(&item.action) {
            (_, _, []) => item.action.clone(),
            (title, _, _) => title.to_owned(),
        };
        let line = button(
            format!("action-{}", item.revision),
            label.clone(),
            c,
            Action::InspectRevision(item.action.clone()),
        )
        .h(30.)
        .grow(1.)
        .shrink()
        .min_w(0.)
        .child(Icon::Actions.draw(14., if current { c.signal } else { c.muted }))
        .child(
            text(label.clone())
                .font(LABEL)
                .color(c.text)
                .grow(1.)
                .min_w(0.)
                .shrink()
                .truncate(),
        )
        .child(text(item.status.clone()).font(CAPTION).color(c.muted));
        self.runnable(line, item, &label, current)
    }

    fn action_inputs(&self, item: &ActionRevision) -> El {
        let c = self.data.colors;
        let (_, detail, inputs) = description(&item.action);
        let block = col()
            .key(format!("action-inputs-{}", item.revision))
            .px(6.)
            .py(8.)
            .gap(8.)
            .child(text(detail).font(CAPTION).color(c.muted).wrap());
        if inputs.is_empty() || !matches!(item.status.as_str(), "active" | "optimized") {
            return block;
        }
        block.child(self.action_fields(item, inputs))
    }
}
