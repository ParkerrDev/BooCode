//! The bar over the conversation. On the left, whose thread this is and a
//! menu with what can be done with it. On the right three buttons: details,
//! the way to the terminal app and the side panel. Splitting and a shell in
//! this folder are lines in the menu.
use crate::{
    Action, Panel, Studio,
    controls::{CAPTION, Icon, LABEL, TITLE, button, small},
    frame::{Frame, HEIGHT},
    side::Tab,
};
use omarchycode::extensions::Place;
use rune::{Align, El, Side, Tx, el, row, text};

const DETAILS: f32 = 288.;
/// The least a conversation keeps beside the side panel.
const LEAST: f32 = 655.;

#[derive(Default)]
pub struct State {
    pub details: bool,
    /// The pane whose title menu is open.
    pub menu: Option<u8>,
}

#[derive(Debug, Clone, Copy)]
pub enum Input {
    Details,
    /// Opens or closes the side panel, as it was last.
    Side,
    Tab(Tab),
    /// The menu on a pane's title.
    Menu(u8),
}

impl Studio {
    pub fn bar_input(&mut self, input: Input, tx: &mut Tx) {
        match input {
            Input::Details => {
                let open = !self.top.details;
                self.close_menus();
                self.top.details = open;
                if open && !self.review_matches() {
                    self.inspect();
                }
            }
            Input::Side => self.toggle_side(),
            Input::Tab(tab) => self.open_side(tab),
            Input::Menu(pane) => {
                let open = self.top.menu != Some(pane);
                self.close_menus();
                self.close_thread_menus();
                self.activate(pane);
                if open {
                    self.top.menu = Some(pane);
                    self.references.menu = self.active.target.thread;
                }
            }
        }
        tx.animated();
    }

    pub fn toolbar(&self, width: f32, frame: Frame) -> El {
        let c = self.data.colors;
        let narrow = width < 900.;
        self.finding.narrow.set(narrow);
        let rail = self.sidebar && !narrow;
        let mut header = frame
            .band(row())
            .key("toolbar")
            .h(HEIGHT)
            .center_y()
            .pl(14. + if rail { 0. } else { frame.leading })
            .pr(14. + frame.trailing)
            .gap(4.);
        if !rail {
            let toggle = if narrow {
                Action::Show(Panel::Navigation)
            } else {
                Action::ToggleSidebar
            };
            header = header
                .child(small("sidebar", "Projects", Icon::Sidebar, c, toggle))
                .child(small("new-bar", "New thread", Icon::New, c, Action::New));
        }
        header = header.child(self.place_button());
        // With more panes each says it in its own title.
        let one = self.others.is_empty();
        header = header
            .children(self.device_top(&self.active).filter(|_| one))
            .children(self.branch_button());
        if self.others.is_empty() {
            header = header.child(self.title_part(rail));
        }
        let room = width - if rail { self.splits.rail() } else { 0. };
        header
            .child(el().grow(1.))
            .children(self.extension_buttons(Place::Top))
            .children((!rail).then(|| self.update_pill()))
            .children(
                self.tasks_button(&self.active)
                    .filter(|_| self.others.is_empty()),
            )
            .children(self.top_buttons(room))
    }

    fn top_buttons(&self, room: f32) -> Vec<El> {
        let c = self.data.colors;
        let act = Action::Bar;
        let lit = |on: bool| if on { c.tint } else { c.text.alpha(0.) };
        let mut buttons = vec![
            small(
                "details",
                "Thread details",
                Icon::Details,
                c,
                act(Input::Details),
            )
            .has_popup(rune::HasPopup::Dialog)
            .fill(lit(self.top.details)),
        ];
        // With more panes each has its own.
        if self.others.is_empty() {
            buttons.push(self.popout_button(self.active.number));
        }
        if self.side_fits(room) {
            let open = self.side_open();
            buttons.push(
                small("side", "Side panel", Icon::Panel, c, act(Input::Side))
                    .checked(open)
                    .fill(lit(open)),
            );
        }
        buttons
    }

    pub fn side_fits(&self, room: f32) -> bool {
        room >= LEAST + self.splits.inspector() && !self.is_away(&self.active)
    }

    /// The branch checked out where the pane in use works.
    fn active_branch(&self) -> Option<&str> {
        let target = self.active.target;
        let root = self.folder().map(str::to_owned);
        let root = root.or_else(|| self.project_root(target.project))?;
        let place = self.data.sidebar.places.get(&root)?;
        Some(&place.branch)
    }

    /// The project in its color, or only a mark for a chat.
    fn place_button(&self) -> El {
        let c = self.data.colors;
        let project = self.active.target.project;
        let mark = self.project_mark(project, 18.);
        let place = if self.is_away(&self.active) {
            let help = format!("On {}", self.runs_on(&self.active).0);
            button("folder", "Project", c, Action::Bar(Input::Details)).help(help)
        } else {
            button("folder", "Project folders", c, Action::Show(Panel::Folder))
                .help(self.working_folder().unwrap_or("Project folders"))
        };
        let place = place.shrink().min_w(0.).child(mark);
        if self.loose(project) {
            return place;
        }
        let words = |words: &str, ink| {
            text(words.to_owned())
                .font(LABEL)
                .color(ink)
                .truncate()
                .shrink()
                .min_w(0.)
        };
        place.child(words(
            self.project_name(project),
            self.project_tone(project),
        ))
    }

    /// The branch after the project and its computer.
    fn branch_button(&self) -> Option<El> {
        let c = self.data.colors;
        let branch = self
            .active_branch()
            .filter(|_| !self.loose(self.active.target.project))?;
        Some(
            button(
                "branch",
                format!("Branch {branch}"),
                c,
                Action::Show(Panel::Folder),
            )
            .help(format!("Branch {branch}"))
            .shrink_by(3.)
            .min_w(0.)
            .px(6.)
            .gap(4.)
            .child(Icon::Git.draw(13., c.muted))
            .child(
                text(branch.to_owned())
                    .font(LABEL)
                    .color(c.muted)
                    .truncate()
                    .shrink()
                    .min_w(0.),
            ),
        )
    }

    /// The thread's title, which opens its menu, or the field that renames it.
    fn title_part(&self, rail: bool) -> El {
        let open = self.active.target.thread;
        let renamed = open.and_then(|id| {
            let here = self.edit_field(id, true);
            here.or_else(|| self.edit_field(id, false).filter(|_| !rail))
        });
        if let Some(field) = renamed {
            return field;
        }
        let title = match open.and_then(|id| self.thread(id)) {
            Some(thread) => self.display_title(thread),
            None => "New thread",
        };
        self.title_button(self.active.number, Some(title))
    }

    /// A title that opens the thread's menu, or only the arrow that does.
    pub fn title_button(&self, pane: u8, title: Option<&str>) -> El {
        let c = self.data.colors;
        let open = self.top.menu == Some(pane);
        let label = title.map_or("Thread menu".to_owned(), |t| format!("{t}, thread menu"));
        let act = Action::Bar(Input::Menu(pane));
        button(format!("pane-{pane}/menu"), label, c, act)
            .has_popup(rune::HasPopup::Menu)
            .shrink()
            .min_w(28.)
            .h(28.)
            .px(6.)
            .gap(5.)
            .fill(if open { c.tint } else { c.text.alpha(0.) })
            .children(title.map(|title| {
                text(title.to_owned())
                    .font(TITLE)
                    .color(c.text)
                    .min_w(0.)
                    .shrink()
                    .truncate()
            }))
            .child(Icon::Down.draw(13., c.muted))
    }

    /// Where this thread works and what belongs to it, from the first button.
    pub fn details_card(&self) -> Option<El> {
        if !self.top.details || self.panel.is_some() {
            return None;
        }
        let c = self.data.colors;
        let show = |panel| Some(Action::Show(panel));
        let folder = self.working_folder();
        let name = folder.map(|f| f.rsplit('/').next().unwrap_or(f).to_owned());
        let changed = self.changed_files().map(|n| match n {
            0 => "No changes".to_owned(),
            n => format!("{n} changed"),
        });
        let card = c
            .popover(
                rune::col()
                    .key("details-card")
                    .w(DETAILS)
                    .padding(6.)
                    .gap(1.),
            )
            .role("dialog")
            .label("Thread details")
            .modal_tx(true, |s: &mut Self, _| s.top.details = false)
            .child(self.detail(
                ("computer", self.runs_on(&self.active).0),
                Icon::Devices,
                None,
                None,
            ));
        if self.is_away(&self.active) {
            let card = card.children(self.away_details());
            return Some(self.attach(card, "details", (Side::Bottom, Align::End, 6.)));
        }
        let card = card
            .child(
                self.detail(
                    ("folder", name.as_deref().unwrap_or("Choose a folder")),
                    Icon::Folder,
                    None,
                    show(Panel::Folder),
                )
                .help(folder.unwrap_or("Project folders").to_owned()),
            )
            .children(self.active_branch().map(|branch| {
                self.detail(
                    ("changes", branch),
                    Icon::Git,
                    changed,
                    show(Panel::Changes),
                )
            }))
            .child(self.detail(("github", "GitHub"), Icon::Pull, None, show(Panel::Github)))
            .children(self.thread_details());
        Some(self.attach(card, "details", (Side::Bottom, Align::End, 6.)))
    }

    /// A thread of another computer: its project there, and why it is silent.
    fn away_details(&self) -> Vec<El> {
        let project = self.project_name(self.active.target.project);
        let mut lines = vec![self.detail(("folder", project), Icon::Folder, None, None)];
        lines.extend(self.runs_on(&self.active).1.map(|why| {
            row().px(9.).py(6.).child(
                text(why.to_owned())
                    .font(CAPTION.lh(17.))
                    .color(self.data.colors.error)
                    .min_w(0.)
                    .shrink()
                    .wrap(),
            )
        }));
        lines
    }

    /// What only a thread has: its tasks and its branches.
    fn thread_details(&self) -> Vec<El> {
        let Some(thread) = self.active.target.thread else {
            return Vec::new();
        };
        let c = self.data.colors;
        let mut rows = vec![
            row()
                .h(9.)
                .center_y()
                .px(4.)
                .child(el().h(1.).grow(1.).fill(c.line.alpha(0.6))),
        ];
        if !self.extend.hides("tasks") {
            let open = Action::Task(crate::tasks::Input::Toggle(self.active.number));
            let count = self.tasks_word(thread);
            rows.push(self.detail(("tasks", "Tasks"), Icon::Tasks, count, Some(open)));
        }
        rows.push(self.detail(
            ("tree", "Branches and history"),
            Icon::Branch,
            None,
            Some(Action::Show(Panel::Tree)),
        ));
        rows
    }

    fn detail(
        &self,
        (key, words): (&str, &str),
        icon: Icon,
        hint: Option<String>,
        action: Option<Action>,
    ) -> El {
        let c = self.data.colors;
        let line = match action {
            Some(action) => button(format!("details-{key}"), words.to_owned(), c, action),
            None => row().key(format!("details-{key}")).h(32.).px(9.).center_y(),
        };
        line.gap(10.)
            .child(icon.draw(15., c.muted))
            .child(
                text(words.to_owned())
                    .font(LABEL)
                    .color(c.text)
                    .grow(1.)
                    .min_w(0.)
                    .shrink()
                    .truncate(),
            )
            .children(hint.map(|hint| text(hint).font(CAPTION).color(c.muted)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{check::click, tests::workspace};

    #[test]
    fn three_buttons_lead_to_everything() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let mut rt = workspace(&dir, 1)?;
        for gone in [
            "reload",
            "lab",
            "activity",
            "devices-bar",
            "find-in-thread",
            "split",
            "terminal",
        ] {
            assert!(rt.find(gone).is_none(), "{gone} is still there");
        }
        click(&mut rt, "side")?;
        click(&mut rt, "activity")?;
        assert_eq!(rt.state.side_tab(), Some(Tab::Activity));
        click(&mut rt, "side")?;
        assert_eq!(rt.state.side_tab(), None);
        click(&mut rt, "side")?;
        assert_eq!(
            rt.state.side_tab(),
            Some(Tab::Activity),
            "it forgot its tab"
        );
        click(&mut rt, "details")?;
        click(&mut rt, "details-tree")?;
        assert_eq!(rt.state.panel, Some(Panel::Tree));
        assert!(!rt.state.top.details);
        click(&mut rt, "close-panel")?;
        click(&mut rt, "pane-1/menu")?;
        click(&mut rt, "thread-menu-rename")?;
        assert_eq!(rt.presented_focus_key(), Some("thread-edit"));
        assert!(rt.state.threads.editing.as_ref().is_some_and(|e| e.header));
        rt.key(rune::Key::Escape.into());
        rt.frame(0.);
        click(&mut rt, "pane-1/menu")?;
        click(&mut rt, "thread-menu-split")?;
        assert_eq!(rt.state.panes().count(), 2);
        click(&mut rt, "pane-2/menu")?;
        assert!(rt.find("thread-menu-split").is_some());
        assert!(rt.find("thread-menu-rename").is_none());
        assert!(rt.find("split").is_none(), "the split button is back");
        rt.key(rune::Key::Escape.into());
        rt.frame(0.);
        let shortcut = rune::KeyEvent {
            key: rune::Key::Command('t'),
            mods: rune::Mods::CMD,
        };
        rt.update(|s, tx| assert!(s.key(&shortcut, tx)));
        rt.frame(0.);
        assert_eq!(rt.state.panes().count(), 3, "the shortcut did not split");
        Ok(())
    }
}
