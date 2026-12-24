//! How far this thread's agents go: the shield in the composer, the questions
//! about commands that run as root, and the password they need once.
use crate::{
    Action, Studio,
    controls::{CAPTION, CODE, Icon, LABEL, TITLE, button, primary, spinning},
    layout::Pane,
    settings::rows::outline,
    worker::{Change, Event},
};
use omarchycode::{
    Permission, Reach,
    access::{self, Wants},
};
use rune::{Align, El, SecretInput, Side, Tx, col, el, row, text};

const WIDTH: f32 = 332.;
/// The levels, from the least to the most.
const LEVELS: [Reach; 3] = [Reach::Project, Reach::Computer, Reach::Sudo];

/// A question of a running thread: the thread and its ticket.
type Asked = (i64, String);

#[derive(Default)]
pub struct State {
    value: SecretInput,
    /// `sudo` is checking what was typed.
    saving: bool,
    problem: Option<String>,
}

#[derive(Clone)]
pub enum Input {
    /// This thread's level.
    Choose(Reach),
    /// Allow a command, and every later one in its thread.
    Always(i64, String),
    Show,
    /// Keep the typed password, and allow what waits for it.
    Save(Option<Asked>),
    Forget,
}

/// The password was checked and kept, or why not.
pub struct Reply {
    asked: Option<Asked>,
    done: Result<(), String>,
}

pub fn name(reach: Reach) -> &'static str {
    match reach {
        Reach::Project => "Project only",
        Reach::Computer => "Full access",
        Reach::Sudo => "Sudo access",
    }
}

pub fn about(reach: Reach) -> &'static str {
    match reach {
        Reach::Project => "Only the project's files.",
        Reach::Computer => "Asks before each sudo command.",
        Reach::Sudo => "Runs sudo without asking.",
    }
}

fn mark(reach: Reach) -> Icon {
    match reach {
        Reach::Project => Icon::Folder,
        Reach::Computer => Icon::Shield,
        Reach::Sudo => Icon::Key,
    }
}

impl Studio {
    /// The level of the thread a pane shows.
    fn pane_reach(&self, pane: &Pane) -> Reach {
        pane.target
            .thread
            .and_then(|id| self.data.histories.get(&id))
            .map_or(self.data.reach, |h| h.reach)
    }

    /// The button in the composer. Sudo access stands out, since it asks nothing.
    pub fn access_trigger(&self, pane: &Pane) -> El {
        let c = self.data.colors;
        let reach = self.pane_reach(pane);
        let ink = if reach == Reach::Sudo {
            c.signal
        } else {
            c.muted
        };
        let n = pane.number;
        let show = crate::layout::PaneAction::Show(crate::Panel::Access);
        button(
            format!("pane-{n}/access"),
            format!("Access: {}", name(reach)),
            c,
            Action::InPane(n, show),
        )
        .px(0.)
        .w(28.)
        .h(28.)
        .center()
        .help(format!("{}: {}", name(reach), about(reach)))
        .child(mark(reach).draw(16., ink))
    }

    pub fn access_panel(&self, width: f32) -> El {
        let c = self.data.colors;
        let now = self.pane_reach(&self.active);
        let mut card = c
            .popover(col().key("access-panel").w((width - 22.).min(WIDTH)))
            .modal_tx(true, |s: &mut Self, tx| s.dismiss(tx))
            .padding(6.)
            .gap(2.);
        for reach in LEVELS {
            card = card.child(self.level_row(reach, reach == now));
        }
        if now == Reach::Sudo && !self.data.password {
            card = card.child(
                col()
                    .px(9.)
                    .py(8.)
                    .gap(8.)
                    .child(
                        text("BooCode needs your password once. Agents never see it.")
                            .font(LABEL)
                            .color(c.muted)
                            .wrap(),
                    )
                    .child(self.sudo_form(None)),
            );
        }
        self.attach(
            card.child(self.default_line(now)),
            format!("pane-{}/access", self.active.number),
            (Side::Top, Align::Center, 6.),
        )
    }

    fn level_row(&self, reach: Reach, on: bool) -> El {
        let c = self.data.colors;
        let word = format!("{reach:?}").to_ascii_lowercase();
        let row = button(
            format!("access-{word}"),
            name(reach),
            c,
            Action::Access(Input::Choose(reach)),
        )
        .h(50.)
        .gap(11.)
        .child(mark(reach).draw(16., if on { c.text } else { c.muted }))
        .child(
            col()
                .grow(1.)
                .shrink()
                .min_w(0.)
                .gap(3.)
                .child(text(name(reach)).font(TITLE).color(c.text))
                .child(text(about(reach)).font(CAPTION).color(c.muted).truncate()),
        );
        if on {
            row.fill(c.text.alpha(0.07))
                .child(Icon::Check.draw(14., c.text))
        } else {
            row
        }
    }

    /// The level new threads get, one press away from this one.
    fn default_line(&self, now: Reach) -> El {
        let c = self.data.colors;
        let line = el().mt(4.).h(1.).mx(3.).fill(c.line);
        let foot = if now == self.data.reach {
            row().h(32.).px(9.).center_y().child(
                text(format!("New threads start with {}", lower(now)))
                    .font(LABEL)
                    .color(c.muted),
            )
        } else {
            let title = format!("Start new threads with {}", lower(now));
            button("access-default", title.clone(), c, Action::Reach(now))
                .child(text(title).font(LABEL).color(c.text))
        };
        col().gap(2.).child(line).child(foot)
    }

    /// The hidden field for the `sudo` password and what went wrong with it.
    pub fn sudo_form(&self, asked: Option<Asked>) -> El {
        let c = self.data.colors;
        let submit = Action::Access(Input::Save(asked));
        let send = if self.access.saving {
            row().w(58.).h(32.).center().child(spinning(15., c.muted))
        } else {
            primary("sudo-password-save", "Save", c, submit.clone())
        };
        let field = self.hidden_field(
            ("sudo-password", "Your sudo password"),
            &self.access.value,
            |s| &mut s.access.value,
            (Action::Access(Input::Show), submit),
        );
        col()
            .gap(6.)
            .child(row().w_full().center_y().gap(8.).child(field).child(send))
            .children(self.access.problem.as_ref().map(|why| {
                text(why.clone())
                    .font(LABEL)
                    .color(c.error)
                    .wrap()
                    .key("sudo-password-problem")
            }))
    }

    /// What an agent asks the person, and the answers there are.
    pub fn decisions(&self, id: i64, request: &Permission) -> El {
        let c = self.data.colors;
        let head = match request.wants {
            Wants::Tool => None,
            Wants::Sudo => Some("Run this as root?"),
            Wants::Password => Some("This needs your sudo password, once"),
        };
        col()
            .max_w(self.column_width())
            .w_full()
            .padding(14.)
            .gap(10.)
            .radius(c.round(10.))
            .border(1., c.line)
            .fill(c.surface)
            .children(head.map(|title| {
                row()
                    .center_y()
                    .gap(8.)
                    .child(Icon::Key.draw(15., c.signal))
                    .child(text(title).font(TITLE).color(c.text))
            }))
            .child(
                text(request.what.clone())
                    .font(CODE)
                    .color(c.text)
                    .wrap_anywhere(),
            )
            .children(self.password_question(id, request))
            .child(self.answers(id, request))
    }

    /// One field at a time: the first thread that waits for the password.
    fn password_question(&self, id: i64, request: &Permission) -> Option<El> {
        if request.wants != Wants::Password {
            return None;
        }
        let c = self.data.colors;
        let first = self.jobs.iter().find(|(_, job)| {
            let asked = job.permission.as_ref();
            asked.is_some_and(|p| p.wants == Wants::Password)
        });
        if first.is_some_and(|(other, _)| *other != id) {
            let line = "Another thread is asking for it too. Answer that one first.";
            return Some(text(line).font(LABEL).color(c.muted).wrap());
        }
        let note =
            "It stays in your login keyring. Agents never see it, and you are not asked again.";
        Some(
            col()
                .max_w(440.)
                .gap(8.)
                .child(text(note).font(LABEL).color(c.muted).wrap())
                .child(self.sudo_form(Some((id, request.ticket.clone())))),
        )
    }

    fn answers(&self, id: i64, request: &Permission) -> El {
        let c = self.data.colors;
        let decide = |allow| Action::Decide(id, request.ticket.clone(), allow);
        let deny = outline(format!("decision-{id}-false"), "Deny", c, decide(false));
        let line = row().gap(8.).flex_wrap().child(deny);
        if request.wants == Wants::Password {
            return line;
        }
        let allow = format!("decision-{id}-true");
        let line = line.child(primary(allow, "Allow once", c, decide(true)).h(30.));
        if request.wants == Wants::Tool {
            return line;
        }
        let always = Action::Access(Input::Always(id, request.ticket.clone()));
        let key = format!("decision-{id}-always");
        let title = "Sudo access for this thread";
        line.child(outline(key, title, c, always).help(about(Reach::Sudo)))
    }

    /// The saved password in Settings.
    pub fn sudo_setting(&self) -> El {
        let c = self.data.colors;
        if self.data.password {
            let forget = Action::Access(Input::Forget);
            return outline("sudo-password-forget", "Forget", c, forget);
        }
        el().w(300.).child(self.sudo_form(None))
    }

    pub fn access_input(&mut self, input: Input) {
        match input {
            Input::Choose(reach) => {
                let target = self.active.target;
                let provider = self.active.provider.clone();
                self.write(Change::Level(target, provider, reach));
            }
            Input::Always(id, ticket) => self.write(Change::Trust(id, ticket)),
            Input::Show => {
                self.access.value.toggle_visibility();
            }
            Input::Save(asked) => self.save_sudo(asked),
            Input::Forget => self.forget_sudo(),
        }
    }

    /// `sudo` takes a moment to check a password, so the window does not wait.
    fn save_sudo(&mut self, asked: Option<Asked>) {
        if self.access.saving {
            return;
        }
        let Some(worker) = &self.worker else { return };
        let typed = crate::keep::copied(&self.access.value);
        let task = worker.task(move |_| {
            let done = access::save_password(&typed).map_err(|e| e.to_string());
            Event::Root(Reply { asked, done })
        });
        self.access.saving = task.is_ok();
        self.access.problem = task.err().map(|e| e.to_string());
    }

    fn forget_sudo(&mut self) {
        let Some(worker) = &self.worker else { return };
        let task = worker.task(|_| {
            access::forget_password();
            Event::Root(Reply {
                asked: None,
                done: Ok(()),
            })
        });
        self.note = task.err().map(|e| e.to_string());
    }

    pub fn access_reply(&mut self, reply: Reply, tx: &mut Tx) {
        self.access.saving = false;
        match reply.done {
            Ok(()) => {
                self.access = State::default();
                if let Some((id, ticket)) = reply.asked {
                    self.act(Action::Decide(id, ticket, true), tx);
                }
                self.refresh();
            }
            Err(why) => self.access.problem = Some(why),
        }
    }
}

fn lower(reach: Reach) -> String {
    name(reach).to_lowercase()
}

#[cfg(test)]
#[path = "access/tests.rs"]
mod tests;
