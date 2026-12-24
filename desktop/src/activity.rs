//! What the computer and its agents do right now: how hard it works, who
//! works on what, and every command an agent runs, with a way to stop it.
use crate::{
    Action, Panel, Studio,
    controls::{CAPTION, Icon, LABEL, TITLE, button, scroll, small, tool},
    expert::Shown,
    frame::Frame,
    settings::Display,
    theme::Colors,
    threads::clock::working,
};
use num_traits::ToPrimitive;
use omarchycode::{
    Target,
    around::Peer,
    commands::{Command, Signal},
    leftovers::Room,
    machine::Machine,
};
use rune::{Color, El, Tx, col, el, row, text};
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

const EVERY: Duration = Duration::from_secs(2);
/// Readings the small charts show.
const KEPT: usize = 48;
const PROGRAMS: usize = 6;

#[derive(Clone, Copy)]
pub enum Input {
    Signal((i32, u64), Signal),
    Programs,
}

struct Seen {
    /// Nothing where the system does not say.
    machine: Option<Machine>,
    peers: Vec<Peer>,
    /// Commands whose turn is over.
    left: Vec<Command>,
    room: Option<Room>,
}

#[derive(Default)]
pub struct State {
    seen: Option<Seen>,
    cpu: VecDeque<f32>,
    memory: VecDeque<f32>,
    next: Option<Instant>,
    asking: bool,
    programs: bool,
}

fn part(value: f64, whole: f64) -> f32 {
    if whole <= 0. {
        return 0.;
    }
    (value / whole).to_f32().unwrap_or_default().clamp(0., 1.)
}

fn keep(all: &mut VecDeque<f32>, value: f32) {
    if all.len() >= KEPT {
        all.pop_front();
    }
    all.push_back(value);
}

fn read(store: &omarchycode::Store) -> omarchycode::Result<Seen> {
    let moment = Duration::from_millis(300);
    let mut left = store.commands(Duration::ZERO)?;
    left.retain(|c| c.left_behind);
    Ok(Seen {
        machine: omarchycode::machine::machine(PROGRAMS).ok(),
        peers: store.peers(None, moment)?,
        left,
        room: store.room().ok(),
    })
}

/// The last readings as bars, the newest at the right.
pub fn bars(values: impl ExactSizeIterator<Item = f32>, color: Color, height: f32) -> El {
    let mut chart = row().w_full().h(height).gap(1.).justify_end();
    for value in values {
        let tall = (value.clamp(0., 1.) * height).max(1.);
        chart = chart.child(
            col()
                .h(height)
                .w(3.)
                .shrink()
                .justify_end()
                .child(el().w_full().h(tall).radius(1.).fill(color)),
        );
    }
    chart
}

/// A thin bar of which `share` is full.
pub fn meter(share: f32, ink: Color, c: Colors) -> El {
    row()
        .w_full()
        .h(4.)
        .radius(2.)
        .fill(c.text.alpha(0.1))
        .child(el().w(0.).h(4.).radius(2.).fill(ink).grow(share))
        .child(el().w(0.).grow(1. - share))
}

impl Studio {
    pub fn activity_open(&self) -> bool {
        self.display.activity.0 && !self.display.inspector && !self.extend.beside()
    }

    /// The panel on the right that is open, closed when it is pressed again.
    pub fn activity_toggle(&self) -> El {
        let c = self.data.colors;
        let open = self.activity_open();
        let working = self.jobs.len();
        let label = match working {
            0 => "Activity".to_owned(),
            1 => "Activity, 1 agent working".into(),
            n => format!("Activity, {n} agents working"),
        };
        button("activity", label.clone(), c, self.activity_action(!open))
            .checked(open)
            .w(28.)
            .h(28.)
            .px(0.)
            .center()
            .help(label)
            .fill(if open { c.tint } else { Color::TRANSPARENT })
            .child(Icon::Pulse.draw(16., c.muted))
    }

    pub fn activity_action(&self, open: bool) -> Action {
        Action::Display(Display {
            activity: Shown(open),
            lab: Shown(false),
            inspector: false,
            ..self.display
        })
    }

    pub fn activity_input(&mut self, input: Input) {
        match input {
            Input::Programs => self.activity.programs = !self.activity.programs,
            Input::Signal(id, signal) => self.ask(
                move |store| store.signal_command(id, signal),
                |s, answer, _| {
                    s.got(answer);
                    s.activity.next = None;
                },
            ),
        }
    }

    /// Reads it all again every other second while the panel is in view.
    pub fn poll_activity(&mut self, tx: &mut Tx) -> bool {
        let busy = self.poll_storage(tx);
        self.poll_market(tx);
        if !self.activity_open() || self.panel.is_some() || self.worker.is_none() {
            return busy;
        }
        tx.wake_after(EVERY);
        let now = Instant::now();
        if self.activity.asking || self.activity.next.is_some_and(|at| at > now) {
            return busy;
        }
        self.activity.asking = true;
        self.activity.next = now.checked_add(EVERY);
        self.ask(read, |s, answer, _| {
            s.activity.asking = false;
            if let Some(seen) = s.got(answer) {
                s.activity_seen(seen);
            }
        });
        busy
    }

    fn activity_seen(&mut self, seen: Seen) {
        if let Some(m) = &seen.machine {
            let used = part(m.cpu.used_percent.unwrap_or_default(), 100.);
            keep(&mut self.activity.cpu, used);
            let memory = part(m.memory.used_gb, m.memory.total_gb);
            keep(&mut self.activity.memory, memory);
        }
        self.activity.seen = Some(seen);
    }

    pub fn activity_panel(&self, frame: Frame) -> El {
        let c = self.data.colors;
        let title = row()
            .center_y()
            .gap(8.)
            .child(Icon::Pulse.draw(16., c.muted))
            .child(text("Activity").font(TITLE).color(c.text).grow(1.))
            .child(self.talk_button("activity-chat"));
        let mut body = col().w_full().gap(10.).pb(16.);
        if let Some(seen) = &self.activity.seen {
            body = body
                .child(self.computer_card(seen))
                .child(self.agents_card(seen))
                .children(self.left_card(seen))
                .children(self.programs_card(seen));
        } else {
            body = body.child(text("Reading…").font(CAPTION).color(c.muted).px(6.));
        }
        self.side_frame("activity-panel", frame, title, body)
    }

    /// A panel right of the conversation: a title, and what scrolls below.
    pub fn side_frame(&self, key: &str, frame: Frame, title: El, body: El) -> El {
        let head = frame
            .band(row())
            .center_y()
            .px(6.)
            .pr(frame.trailing + 6.)
            .h(crate::frame::HEIGHT)
            .child(title.grow(1.));
        row().h_full().child(self.edge(true)).child(
            col()
                .key(key.to_owned())
                .w(self.splits.inspector() - 5.)
                .h_full()
                .px(8.)
                .child(head)
                .child(scroll(format!("{key}-list")).child(body)),
        )
    }

    pub fn framed(&self, title: &str) -> El {
        let c = self.data.colors;
        col()
            .w_full()
            .padding(12.)
            .gap(8.)
            .radius(c.round(12.))
            .fill(c.rail)
            .border(1., c.line.alpha(0.65))
            .children(
                (!title.is_empty()).then(|| text(title.to_owned()).font(CAPTION).color(c.muted)),
            )
    }

    fn reading(&self, name: &str, value: String, share: f32) -> El {
        let c = self.data.colors;
        // A bar turns to the warning color once there is next to nothing left.
        let ink = if share > 0.92 { c.error } else { c.accent };
        // A value with one digit more is measured anew, or it leaves the card.
        let place = format!("{name}/{}", value.len());
        col()
            .w_full()
            .gap(5.)
            .child(
                row()
                    .child(text(name.to_owned()).font(LABEL).color(c.text).grow(1.))
                    .child(text(value).key(place).font(LABEL).color(c.muted)),
            )
            .child(meter(share, ink, c))
    }

    fn computer_card(&self, seen: &Seen) -> El {
        let c = self.data.colors;
        let mut card = self.framed("Computer");
        if let Some(m) = &seen.machine {
            let used = m.cpu.used_percent.unwrap_or_default();
            let mut heat = format!("{used:.0}%");
            if let Some(t) = m.cpu.celsius {
                heat = format!("{t:.0}° · {heat}");
            }
            card = card
                .child(self.reading("Processor", heat, part(used, 100.)))
                .child(bars(
                    self.activity.cpu.iter().copied(),
                    c.text.alpha(0.28),
                    22.,
                ))
                .child(self.reading(
                    "Memory",
                    format!("{:.0} of {:.0} GB", m.memory.used_gb, m.memory.total_gb),
                    part(m.memory.used_gb, m.memory.total_gb),
                ));
            for gpu in m.gpus.iter().filter(|g| !g.asleep) {
                let Some(used) = gpu.used_percent else {
                    continue;
                };
                let own = matches!(gpu.kind, omarchycode::machine::GpuKind::Integrated);
                let name = if own && m.gpus.len() > 1 {
                    "Graphics, built in"
                } else {
                    "Graphics"
                };
                card = card.child(self.reading(name, format!("{used:.0}%"), part(used, 100.)));
            }
        }
        let Some(room) = seen.room else {
            return card;
        };
        let used = room.total.saturating_sub(room.free);
        let free = format!("{} free", crate::storage::size(room.free));
        card.child(
            button("activity-disk", "Storage", c, Action::Page(Panel::Storage))
                .w_full()
                .h(34.)
                .px(0.)
                .help("See what takes the room")
                .child(self.reading("Disk", free, crate::storage::share(used, room.total)))
                .child(Icon::Chevron.draw(14., c.muted)),
        )
    }

    fn agents_card(&self, seen: &Seen) -> El {
        let c = self.data.colors;
        let count = seen.peers.len();
        let title = match count {
            0 => "No agent works".to_owned(),
            1 => "1 agent works".into(),
            n => format!("{n} agents work"),
        };
        let mut card = self.framed(&title);
        for (i, peer) in seen.peers.iter().take(16).enumerate() {
            if i > 0 {
                card = card.child(el().h(1.).w_full().fill(c.line.alpha(0.5)));
            }
            card = card.child(self.peer_rows(peer));
        }
        card
    }

    fn peer_rows(&self, peer: &Peer) -> El {
        let c = self.data.colors;
        let target = Target {
            project: peer.project,
            thread: Some(peer.thread),
            parent: None,
        };
        let now = self.now();
        let head = button(
            format!("peer-{}", peer.thread),
            format!("Open {}", peer.title),
            c,
            Action::Select(target),
        )
        .w_full()
        .h(24.)
        .px(0.)
        .help(peer.project_name.clone())
        .child(self.provider_mark(&peer.provider, 15.))
        .child(
            text(peer.title.clone())
                .font(LABEL)
                .color(c.text)
                .truncate()
                .min_w(0.)
                .shrink()
                .grow(1.),
        )
        .child(
            text(working(now, now.saturating_sub(peer.seconds)))
                .font(CAPTION)
                .color(c.muted),
        );
        let mut out = col().w_full().gap(3.).child(head);
        if !peer.doing.is_empty() {
            out = out.child(
                text(peer.doing.clone())
                    .font(CAPTION)
                    .color(c.muted)
                    .max_lines(2),
            );
        }
        if let Some((until, reason)) = &peer.quiet {
            let what = if reason.is_empty() {
                "Measuring"
            } else {
                reason
            };
            let words = format!("{what}. Quiet until {}", crate::clock::moment(*until));
            out = out.child(text(words).font(CAPTION).color(c.signal).wrap());
        }
        for command in peer.commands.iter().take(12) {
            out = out.child(self.command_row(command));
        }
        out
    }

    fn command_row(&self, command: &Command) -> El {
        let c = self.data.colors;
        let key = format!("{}-{}", command.id.0, command.id.1);
        let now = self.now();
        let seconds = i64::try_from(command.seconds).unwrap_or(i64::MAX);
        let time = working(now, now.saturating_sub(seconds));
        let state = if command.paused {
            format!("Paused · {time}")
        } else {
            format!(
                "{:.0}% · {:.1} GB · {time}",
                command.cpu_percent, command.memory_gb
            )
        };
        let (label, icon, signal) = if command.paused {
            ("Resume", Icon::Play, Signal::Resume)
        } else {
            ("Pause", Icon::Pause, Signal::Pause)
        };
        let press = |signal| Action::Activity(Input::Signal(command.id, signal));
        row()
            .key(format!("command-{key}"))
            .w_full()
            .h(36.)
            .pl(8.)
            .pr(2.)
            .gap(2.)
            .center_y()
            .radius(c.soft(8.))
            .fill(c.text.alpha(0.05))
            .child(
                col()
                    .grow(1.)
                    .min_w(0.)
                    .shrink()
                    .child(
                        text(command.name.clone())
                            .font(CAPTION.mono())
                            .color(c.text)
                            .truncate(),
                    )
                    .child(text(state).font(CAPTION).color(c.muted)),
            )
            .child(tool(format!("pause-{key}"), label, icon, c, press(signal)))
            .child(tool(
                format!("stop-{key}"),
                "Stop",
                Icon::Stop,
                c,
                press(Signal::Stop),
            ))
    }

    /// What agents started and never stopped.
    fn left_card(&self, seen: &Seen) -> Option<El> {
        if seen.left.is_empty() {
            return None;
        }
        let rows = seen.left.iter().take(12).map(|c| self.command_row(c));
        Some(self.framed("Left running").children(rows))
    }

    fn programs_card(&self, seen: &Seen) -> Option<El> {
        let c = self.data.colors;
        let machine = seen.machine.as_ref()?;
        let open = self.activity.programs;
        let head = button(
            "activity-programs",
            "Busiest programs",
            c,
            Action::Activity(Input::Programs),
        )
        .w_full()
        .h(20.)
        .px(0.)
        .child(
            text("Busiest programs")
                .font(CAPTION)
                .color(c.muted)
                .grow(1.),
        )
        .child(crate::controls::turning(open, 13., c.muted));
        let card = self.framed("").child(head);
        if !open {
            return Some(card);
        }
        let rows = machine.programs.iter().take(12).map(|p| {
            row()
                .w_full()
                .child(
                    text(p.name.clone())
                        .font(LABEL)
                        .color(c.text)
                        .truncate()
                        .min_w(0.)
                        .shrink()
                        .grow(1.),
                )
                .child(
                    text(format!("{:.0}% · {:.1} GB", p.cpu_percent, p.memory_gb))
                        .font(CAPTION)
                        .color(c.muted),
                )
        });
        Some(card.children(rows))
    }

    /// Opens what agents say to each other. A dot tells of something new.
    pub fn talk_button(&self, key: &'static str) -> El {
        let c = self.data.colors;
        let open = Action::Page(Panel::Talk);
        let chat = small(key, "Agents' chat", Icon::Talk, c, open);
        if !self.talk.fresh() {
            return chat;
        }
        chat.child(
            el().w(6.)
                .h(6.)
                .radius(3.)
                .fill(c.accent)
                .pin(None, Some(4.), Some(4.), None),
        )
    }
}
