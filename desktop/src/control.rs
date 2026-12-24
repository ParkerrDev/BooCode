//! The window's side of `BooCode`'s own MCP server: it opens what an agent
//! was asked to show, and holds the switch that lets agents in at all.
use crate::{Action, Panel, Studio, Target, layout::SLOTS, settings::Page};
use omarchycode::mcp::Show;
use rune::{El, Tx};

pub const ABOUT: &str = "Agents do in BooCode what you can: organize threads, add providers, \
build presets, change settings, start other agents and read this computer's state. Just ask.";

/// The place a page's name stands for. `usage` and `scores` are the words a
/// person says, not the window's.
fn place(name: &str) -> Option<(Panel, Option<Page>)> {
    let page = |page| Some((Panel::Settings, Some(page)));
    match name {
        "scores" => Some((Panel::Models, None)),
        "pull_requests" => Some((Panel::Pulls, None)),
        "issues" => Some((Panel::Issues, None)),
        "tasks" => Some((Panel::Tasks, None)),
        "prompts" => Some((Panel::Catalog, None)),
        "actions" => Some((Panel::Actions, None)),
        "file_history" => Some((Panel::Changes, None)),
        "presets" => Some((Panel::Presets, None)),
        "fallback" => Some((Panel::Fallback, None)),
        "storage" => Some((Panel::Storage, None)),
        "agent_chat" => Some((Panel::Talk, None)),
        "typed" => Some((Panel::Typed, None)),
        "market" => Some((Panel::Market, None)),
        "extensions" => page(Page::Extensions),
        "thread_access" => Some((Panel::Access, None)),
        "settings" => Some((Panel::Settings, None)),
        "settings:providers" => page(Page::Providers),
        "settings:models" => page(Page::Models),
        "settings:general" => page(Page::General),
        "settings:appearance" => page(Page::Appearance),
        "settings:chat" => page(Page::Chat),
        "usage" | "settings:usage" => page(Page::Usage),
        "settings:voice" => page(Page::Voice),
        "settings:shortcuts" => page(Page::Shortcuts),
        "settings:devices" => page(Page::Devices),
        "settings:access" => page(Page::Access),
        "settings:passwords" => page(Page::Passwords),
        "settings:two_factor" => page(Page::TwoFactor),
        "settings:skills" => page(Page::Skills),
        "settings:diagnostics" => page(Page::Diagnostics),
        _ => None,
    }
}

impl Studio {
    /// Opens what an agent was asked to show. A form being filled in stays,
    /// and so does every unsent draft.
    pub fn follow_agents(&mut self, tx: &mut Tx) {
        let Some(show) = self
            .store
            .as_ref()
            .and_then(omarchycode::Store::asked_to_show)
        else {
            return;
        };
        self.show_asked(&show, tx);
    }

    fn show_asked(&mut self, show: &Show, tx: &mut Tx) {
        if self.form_open() {
            self.note = Some("An agent has something to show you. Finish this first.".into());
            return;
        }
        if !show.threads.is_empty() {
            self.panel = None;
            self.show_beside(&show.threads);
        }
        match show.page.as_deref() {
            Some("new_thread") => {
                self.panel = None;
                self.launch_draft(String::new());
                self.focus_editor(tx);
            }
            Some("activity") => {
                self.panel = None;
                let open = self.activity_action(true);
                self.act(open, tx);
            }
            Some(name) => {
                if let Some((panel, page)) = place(name) {
                    if let Some(page) = page {
                        self.section = page;
                    }
                    self.show(panel, tx);
                }
            }
            None => (),
        }
    }

    /// Puts threads on screen next to each other. The pane that is in use
    /// keeps the keyboard, and a pane with a draft keeps its thread.
    fn show_beside(&mut self, threads: &[i64]) {
        let mut left = false;
        for id in threads.iter().copied().take(SLOTS.len()) {
            let Some(thread) = self.thread(id).cloned() else {
                continue;
            };
            if self.panes().any(|p| p.target.thread == Some(id)) {
                continue;
            }
            let target = Target {
                project: thread.project,
                thread: Some(id),
                parent: None,
            };
            left |= !self.place_thread(target, thread.provider, threads);
        }
        self.expanded = false;
        self.track_threads();
        self.persist();
        self.refresh();
        if left {
            self.note = Some("The other panes hold unsent drafts, so not everything fit.".into());
        }
    }

    /// A thread that was moved elsewhere is in its new project here too.
    pub fn sync_projects(&mut self) {
        for number in SLOTS {
            let id = self.pane(number).and_then(|p| p.target.thread);
            let project = id.and_then(|id| self.thread(id)).map(|t| t.project);
            if let (Some(project), Some(pane)) = (project, self.pane_mut(number)) {
                pane.target.project = project;
            }
        }
        let threads = &self.data.overview.threads;
        for pane in self.drafts.iter_mut().take(256) {
            let id = pane.target.thread;
            if let Some(thread) = threads.iter().find(|t| Some(t.id) == id) {
                pane.target.project = thread.project;
            }
        }
    }

    pub fn control_choice(&self) -> El {
        let now = self.data.control;
        let choice =
            |on: bool, key: &str, label| (key.to_owned(), label, on == now, Action::Control(on));
        self.ways(
            "Agents manage BooCode",
            [
                choice(true, "control-on", "Allowed"),
                choice(false, "control-off", "Off"),
            ],
        )
    }
}

#[cfg(test)]
mod tests;
