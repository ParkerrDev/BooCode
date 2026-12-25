//! The pages of Settings that are plain rows: General, Chat, Projects,
//! Source control, Maintenance.
use super::{
    Calls, Chat, Display, Hours, Leave, Page, Projects, Studio,
    prefs::{self, Input, Prefs},
    rows::{Choice, Line, choices, heading, jump, outline, section, toggle},
};
use crate::theme::Colors;
use crate::{
    Action, Panel,
    controls::{BODY, Icon, TITLE, small},
};
use omarchycode::tasks::Rules;
use rune::{El, col, row, text};

const COMMAND: &str = if cfg!(target_os = "macos") {
    "Cmd"
} else {
    "Ctrl"
};

const HOURS: [(Hours, &str); 3] = [
    (Hours::System, "System"),
    (Hours::Twelve, "12-hour"),
    (Hours::TwentyFour, "24-hour"),
];
const LEAVE: [(Leave, &str); 2] = [(Leave::Direct, "Direct"), (Leave::Twice, "Double press")];
const PROJECTS: [(Projects, &str); 3] = [
    (Projects::Oldest, "Oldest first"),
    (Projects::Newest, "Newest first"),
    (Projects::Recent, "Latest thread"),
];
const GROUPING: [(bool, &str); 2] = [(false, "By project"), (true, "Recent")];
const CALLS: [(Calls, &str); 4] = [
    (Calls::All, "All"),
    (Calls::Failed, "Failed only"),
    (Calls::None, "None"),
    (Calls::Zen, "Zen"),
];

/// How a pane decides between sending and starting a new line.
#[derive(Clone, Copy, PartialEq)]
enum Send {
    Enter,
    Several,
    Command,
}

fn named<T: PartialEq>(all: &[(T, &'static str)], now: &T) -> &'static str {
    all.iter()
        .find(|(value, _)| value == now)
        .map_or("", |(_, name)| name)
}

/// A folder as people write it, with `~` for home.
fn short(folder: &str) -> String {
    let home = std::env::var("HOME").unwrap_or_default();
    match folder.strip_prefix(&home) {
        Some(rest) if !home.is_empty() && (rest.is_empty() || rest.starts_with('/')) => {
            format!("~{rest}")
        }
        _ => folder.to_owned(),
    }
}

/// A notification that is on by default.
fn notice_switch(
    (c, p): (Colors, &Prefs),
    (key, title, about): (&'static str, &'static str, &'static str),
    field: fn(&mut Prefs) -> &mut bool,
) -> El {
    let on = *field(&mut p.clone());
    let to = |value: bool| prefs::set(p, |p| *field(p) = value);
    Line::new(key, title, about)
        .reset(!on, || to(true))
        .show(c, toggle(key, title, on, c, to(!on)))
}

fn calls_detail(calls: Calls) -> &'static str {
    match calls {
        Calls::All => "Show every tool call, and how long each turn took.",
        Calls::Failed => "Show tool calls only when one failed.",
        Calls::None => "Hide tool calls. Approvals, questions and errors always show.",
        Calls::Zen => {
            "Hide tool calls, progress notes and turn times. Approvals, questions and errors always show."
        }
    }
}

impl Studio {
    pub(super) fn general_page(&self, list: El) -> El {
        let c = self.data.colors;
        list.child(section(c, "Notifications", self.notice_rows()))
            .child(section(c, "Threads and projects", self.thread_rows()))
            .child(section(c, "App", self.app_rows()))
    }

    fn notice_rows(&self) -> Vec<El> {
        let c = self.data.colors;
        let p = &self.options.now;
        let mut rows = vec![
            Line::new(
                "notify",
                "Thread notifications",
                "Show a desktop notification when a thread finishes, fails or needs you while this window is in the background.",
            )
            .reset(p.notify, || prefs::set(p, |p| p.notify = false))
            .show(
                c,
                toggle("notify", "Thread notifications", p.notify, c, prefs::set(p, |p| p.notify = !p.notify)),
            ),
        ];
        if p.notify {
            rows.push(
                Line::new(
                    "notify-needed",
                    "Only when a thread needs you",
                    "Skip finished threads. Approvals and failures still notify.",
                )
                .reset(p.notify_needed, || {
                    prefs::set(p, |p| p.notify_needed = false)
                })
                .show(
                    c,
                    toggle(
                        "notify-needed",
                        "Only when a thread needs you",
                        p.notify_needed,
                        c,
                        prefs::set(p, |p| p.notify_needed = !p.notify_needed),
                    ),
                ),
            );
        }
        rows.push(notice_switch(
            (c, p),
            (
                "notify-models",
                "New model notifications",
                "Show a desktop notification when a new leading model appears.",
            ),
            |p| &mut p.notify_models,
        ));
        rows.push(notice_switch(
            (c, p),
            (
                "notify-resets",
                "Usage reset notifications",
                "Show a desktop notification when a reset is ready or about to expire.",
            ),
            |p| &mut p.notify_resets,
        ));
        rows
    }

    fn thread_rows(&self) -> Vec<El> {
        let c = self.data.colors;
        let p = &self.options.now;
        let d = self.display;
        vec![
            Line::new(
                "grouping",
                "Project grouping",
                "Group threads by project in the sidebar, or show them all in one recent list.",
            )
            .reset(d.recent, || Action::Display(Display { recent: false, ..d }))
            .show(
                c,
                self.dropdown("grouping", "Project grouping", named(&GROUPING, &d.recent)),
            ),
            Line::new(
                "project-sort",
                "Project order",
                "How projects are ordered in the sidebar.",
            )
            .reset(p.projects != Projects::Oldest, || {
                prefs::set(p, |p| p.projects = Projects::Oldest)
            })
            .show(
                c,
                self.dropdown(
                    "project-sort",
                    "Project order",
                    named(&PROJECTS, &p.projects),
                ),
            ),
        ]
    }

    fn app_rows(&self) -> Vec<El> {
        let c = self.data.colors;
        let p = &self.options.now;
        vec![
            Line::new(
                "leave",
                "Quit shortcut",
                "Close right away, or only when the shortcut is pressed twice within two seconds.",
            )
            .reset(p.leave != Leave::Direct, || {
                prefs::set(p, |p| p.leave = Leave::Direct)
            })
            .show(
                c,
                self.dropdown("leave", "Quit shortcut", named(&LEAVE, &p.leave)),
            ),
            Line::new(
                "hours",
                "Time format",
                "System follows your desktop's clock.",
            )
            .reset(p.hours != Hours::System, || {
                prefs::set(p, |p| p.hours = Hours::System)
            })
            .show(
                c,
                self.dropdown("hours", "Time format", named(&HOURS, &p.hours)),
            ),
        ]
    }

    fn send_choice(&self) -> Send {
        if self.display.chat.command_send {
            Send::Command
        } else if self.options.now.send_multiline {
            Send::Several
        } else {
            Send::Enter
        }
    }

    fn send_name(send: Send) -> String {
        match send {
            Send::Enter => "Enter".into(),
            Send::Several => format!("{COMMAND} Enter for several lines"),
            Send::Command => format!("{COMMAND} Enter"),
        }
    }

    pub(super) fn chat_page(&self, list: El) -> El {
        let c = self.data.colors;
        list.child(section(c, "Composer", [self.send_row()]))
            .child(section(c, "Tasks", self.task_rows()))
            .child(section(c, "Conversation", self.conversation_rows()))
    }

    fn task_rows(&self) -> [El; 2] {
        let c = self.data.colors;
        let rules = self.data.task_rules;
        let set = |rules| Action::Task(crate::tasks::Input::Rules(rules));
        let row = |key: &str, title: &str, about: &str, on: bool, new| {
            Line::new(key, title, about)
                .reset(!on, || set(new))
                .show(c, toggle(key, title, on, c, set(new)))
        };
        [
            row(
                "tasks-plan",
                "Agents write a task list",
                "For work with several steps.",
                rules.plan,
                Rules {
                    plan: !rules.plan,
                    ..rules
                },
            ),
            row(
                "tasks-go-on",
                "Keep going until the list is done",
                "Tasks you add are picked up too.",
                rules.go_on,
                Rules {
                    go_on: !rules.go_on,
                    ..rules
                },
            ),
        ]
    }

    fn send_row(&self) -> El {
        let send = self.send_choice();
        let detail = match send {
            Send::Enter => "Enter sends. Shift Enter adds a line.".to_owned(),
            Send::Several => format!(
                "Enter sends a prompt of one line. Once it has several, Enter adds a line and {COMMAND} Enter sends."
            ),
            Send::Command => format!("{COMMAND} Enter sends. Enter adds a line."),
        };
        Line::new("send", "Send shortcut", &detail)
            .reset(send != Send::Enter, || Action::SendWith(false, false))
            .show(
                self.data.colors,
                self.dropdown("send-shortcut", "Send shortcut", &Self::send_name(send)),
            )
    }

    fn conversation_rows(&self) -> Vec<El> {
        let c = self.data.colors;
        let p = &self.options.now;
        let d = self.display;
        let plain = |plain| {
            Action::Display(Display {
                chat: Chat { plain, ..d.chat },
                ..d
            })
        };
        vec![
            Line::new("calls", "Tool calls in chat", calls_detail(p.calls))
                .reset(p.calls != Calls::All, || {
                    prefs::set(p, |p| p.calls = Calls::All)
                })
                .show(
                    c,
                    self.dropdown("calls", "Tool calls in chat", named(&CALLS, &p.calls)),
                ),
            Line::new(
                "open-last",
                "Open threads at your last message",
                "Start at your most recent message instead of the end of the reply.",
            )
            .reset(p.open_at_last, || prefs::set(p, |p| p.open_at_last = false))
            .show(
                c,
                toggle(
                    "open-last",
                    "Open threads at your last message",
                    p.open_at_last,
                    c,
                    prefs::set(p, |p| p.open_at_last = !p.open_at_last),
                ),
            ),
            Line::new(
                "plain",
                "Plain text replies",
                "Show the original Markdown source.",
            )
            .reset(d.chat.plain, || plain(false))
            .show(
                c,
                toggle(
                    "plain-text",
                    "Plain text replies",
                    d.chat.plain,
                    c,
                    plain(!d.chat.plain),
                ),
            ),
            self.expert_row(),
        ]
    }

    fn expert_row(&self) -> El {
        let c = self.data.colors;
        let d = self.display;
        Line::new(
            "expert",
            "Expert mode",
            "Show tokens, speed and compactions under each reply.",
        )
        .reset(d.expert.0, || self.expert_action(false))
        .show(
            c,
            toggle(
                "expert-mode",
                "Expert mode",
                d.expert.0,
                c,
                self.expert_action(!d.expert.0),
            ),
        )
    }

    fn project_tools(&self, project: &omarchycode::Project) -> El {
        let c = self.data.colors;
        let (id, fixed) = (project.id, self.scratch(project));
        let tool = |name: &str, label: &'static str, icon, action| {
            small(format!("{name}-project-{id}"), label, icon, c, action)
        };
        let rename = Action::Thread(crate::threads::Input::RenameProject(id));
        let folder = Action::Library(crate::library::Input::Project(id));
        let remove = Action::Thread(crate::threads::Input::AskProject(id));
        row()
            .gap(4.)
            .child(tool("edit", "Rename project", Icon::Edit, rename).disabled(fixed))
            .child(tool("move", "Change folder", Icon::Folder, folder).disabled(fixed))
            .child(
                tool("remove", "Remove project", Icon::Trash, remove)
                    .disabled(self.data.overview.projects.len() < 2),
            )
    }

    /// Every project with its folder, and the ways to change or remove it.
    fn project_lines(&self) -> Vec<El> {
        let c = self.data.colors;
        let all = &self.data.overview;
        let ask = |input| Action::Thread(input);
        let mut lines = Vec::new();
        let empty = self.empty_projects();
        if empty > 0 {
            lines.push(
                Line::new(
                    "empty-projects",
                    "Projects without threads",
                    "They stay folded at the end of the sidebar. Removing one leaves its folder alone.",
                )
                .show(
                    c,
                    outline(
                        "remove-empty-projects",
                        &format!("Remove {empty}…"),
                        c,
                        ask(crate::threads::Input::AskEmpty),
                    ),
                ),
            );
        }
        for p in self.ordered_projects().into_iter().take(256) {
            let count = all.threads.iter().filter(|t| t.project == p.id).count();
            let threads = match count {
                0 => "No threads".to_owned(),
                1 => "1 thread".to_owned(),
                n => format!("{n} threads"),
            };
            let folder = p.roots.first().map_or("", String::as_str);
            let detail = format!("{threads} · {}", short(folder));
            let id = p.id;
            let tools = self.project_tools(p);
            let renaming = self.threads.renaming.as_ref().filter(|e| e.project == id);
            let field = renaming.map(|edit| self.project_field(edit, TITLE));
            lines.push(
                Line::new(&format!("project-{id}"), &p.name, &detail)
                    .edit(field)
                    .show(c, tools),
            );
        }
        lines
    }

    pub(super) fn projects_page(&self, list: El) -> El {
        let c = self.data.colors;
        let p = &self.options.now;
        let folders = [
            jump(
                "project-roots",
                "Project folders",
                "Folders agents may work in for this project.",
                c,
                Action::Show(Panel::Folder),
            ),
            jump(
                "prompt-library",
                "Prompt catalog",
                "Prompts you sent and drafts you saved, ready to reuse.",
                c,
                Action::Show(Panel::Catalog),
            ),
            jump(
                "settings-import",
                "Import projects and history",
                "Bring in threads from other apps on this computer.",
                c,
                Action::Show(Panel::Import),
            ),
        ];
        let changes = [
            Line::new(
                "whitespace",
                "Hide whitespace changes",
                "Leave out edits that only change spaces when showing a diff.",
            )
            .reset(!p.hide_whitespace, || {
                prefs::set(p, |p| p.hide_whitespace = true)
            })
            .show(
                c,
                toggle(
                    "hide-whitespace",
                    "Hide whitespace changes",
                    p.hide_whitespace,
                    c,
                    prefs::set(p, |p| p.hide_whitespace = !p.hide_whitespace),
                ),
            ),
            jump(
                "workspace-changes",
                "Changes and worktrees",
                "Review the working tree or start a branch in its own folder.",
                c,
                Action::Show(Panel::Changes),
            ),
        ];
        list.child(section(c, "Projects", self.project_lines()))
            .child(section(c, "Project", folders))
            .child(section(c, "Changes", changes))
    }

    /// The GitHub sign-in, then the ways into its work.
    pub(super) fn source_page(&self) -> El {
        let c = self.data.colors;
        self.source_settings().child(section(
            c,
            "Work",
            [
                jump(
                    "source-pulls",
                    "Pull requests",
                    "Review, check and merge changes.",
                    c,
                    Action::Show(Panel::Pulls),
                ),
                jump(
                    "source-issues",
                    "Issues",
                    "Read, file and close issues.",
                    c,
                    Action::Show(Panel::Issues),
                ),
            ],
        ))
    }

    pub(super) fn maintenance_page(&self, list: El) -> El {
        let c = self.data.colors;
        let p = &self.options.now;
        let running = [
            Line::new(
                "check-updates",
                "Automatic update checks",
                "Look for a new release when BooCode starts and every four hours. Nothing is downloaded until you ask.",
            )
            .reset(!p.check_updates, || prefs::set(p, |p| p.check_updates = true))
            .show(
                c,
                toggle(
                    "check-updates",
                    "Automatic update checks",
                    p.check_updates,
                    c,
                    prefs::set(p, |p| p.check_updates = !p.check_updates),
                ),
            ),
            Line::new(
                "awake",
                "Keep awake while agents work",
                "Stop this computer from sleeping while a turn runs in this window.",
            )
            .reset(p.keep_awake, || prefs::set(p, |p| p.keep_awake = false))
            .show(
                c,
                toggle(
                    "keep-awake",
                    "Keep awake while agents work",
                    p.keep_awake,
                    c,
                    prefs::set(p, |p| p.keep_awake = !p.keep_awake),
                ),
            ),
        ];
        list.child(section(c, "Running", running))
            .child(section(c, "Support", self.support_rows()))
    }

    fn support_rows(&self) -> [El; 2] {
        let c = self.data.colors;
        let folder = self
            .store
            .as_ref()
            .map_or_else(String::new, |s| s.directory().display().to_string());
        [
            jump(
                "settings-inbox",
                "Crash reports",
                "Review what went wrong and prepare a fix.",
                c,
                Action::Show(Panel::Inbox),
            ),
            jump(
                "data-folder",
                "Workspace folder",
                &folder,
                c,
                Action::Option(Input::Reveal),
            ),
        ]
    }

    /// What the open select offers.
    pub(super) fn setting_choices(&self, key: &str) -> Vec<Choice> {
        let p = &self.options.now;
        let d = self.display;
        match key {
            "hours" => choices(key, &HOURS, p.hours, |v| prefs::set(p, |p| p.hours = v)),
            "leave" => choices(key, &LEAVE, p.leave, |v| prefs::set(p, |p| p.leave = v)),
            "project-sort" => choices(key, &PROJECTS, p.projects, |v| {
                prefs::set(p, |p| p.projects = v)
            }),
            "calls" => choices(key, &CALLS, p.calls, |v| prefs::set(p, |p| p.calls = v)),
            "grouping" => choices(key, &GROUPING, d.recent, |recent| {
                Action::Display(Display { recent, ..d })
            }),
            "routine-project" => self.routine_projects(),
            "send-shortcut" => [
                (Send::Enter, false, false),
                (Send::Several, false, true),
                (Send::Command, true, false),
            ]
            .into_iter()
            .map(|(send, command, several)| {
                Choice::new(
                    format!("send-{command}-{several}"),
                    Self::send_name(send),
                    self.send_choice() == send,
                    Action::SendWith(command, several),
                )
            })
            .collect(),
            _ => self.appearance_choices(key),
        }
    }

    /// `command` is shared with paired computers, `several` stays here.
    pub fn send_with(&mut self, command: bool, several: bool, tx: &mut rune::Tx) {
        let mut next = self.options.now.clone();
        next.send_multiline = several;
        self.option_input(Input::Set(Box::new(next)), tx);
        if self.display.chat.command_send != command {
            self.display.chat.command_send = command;
            self.change_interface();
        }
    }

    pub(super) fn about_page(&self, list: El) -> El {
        let c = self.data.colors;
        let system = format!("{} · {}", std::env::consts::OS, std::env::consts::ARCH);
        let follow = self.data.follow.active;
        let there = omarchycode::Source::T3.detected(&self.welcome.home());
        let follow = (follow || there).then(|| {
            let act = Action::Welcome(crate::welcome::Input::Follow(!follow));
            let title = "Keep in step with T3 Code";
            Line::new("follow-t3", title, "Its new threads show up here.").show(
                c,
                super::rows::toggle("follow-t3-on", title, follow, c, act),
            )
        });
        let mut list = list
            .child(section(
                c,
                "BooCode",
                [
                    self.version_row(),
                    Line::new("system", "System", &system).show(c, row()),
                    jump(
                        "welcome",
                        "Welcome page",
                        "Open the setup steps shown on first start.",
                        c,
                        Action::Show(Panel::Welcome),
                    ),
                ]
                .into_iter()
                .chain(follow)
                .chain(self.t3_link_rows()),
            ))
            .child(section(c, "Start over", self.fresh_rows()));
        if let Some(notes) = self.update.changes() {
            let mut body = col().padding(16.).gap(8.);
            for line in notes {
                body = body.child(
                    row()
                        .gap(8.)
                        .child(text("•").font(BODY).color(c.muted))
                        .child(
                            text(line.clone())
                                .font(BODY)
                                .color(c.text)
                                .shrink()
                                .min_w(0.)
                                .wrap(),
                        ),
                );
            }
            list = list.child(
                col()
                    .gap(10.)
                    .child(row().px(16.).child(heading(c, "What's changed")))
                    .child(super::rows::card(c, [body])),
            );
        }
        list
    }

    /// Settings reads what its open page shows, whether it was chosen or restored.
    pub fn read_page_data(&mut self) {
        match self.section {
            Page::Voice => self.discover_voices(),
            Page::Devices => {
                self.read_devices();
                self.check_computers();
            }
            Page::Access => self.open_access(),
            Page::Usage => self.read_statistics(),
            Page::About => {
                self.read_t3_link();
                self.read_earlier();
            }
            Page::Skills => {
                self.read_sync();
                self.read_abilities_page();
            }
            Page::Passwords => self.read_keep(),
            Page::TwoFactor => self.read_twofa(),
            Page::Source => self.read_github_account(),
            _ => (),
        }
    }
}
