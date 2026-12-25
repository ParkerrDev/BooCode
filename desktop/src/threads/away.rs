//! Which computer a thread belongs to. With one computer nothing is said. Once
//! another is paired, every row names its own, and the other computer's latest
//! threads are listed too.
use super::{Input, cards::Face, clock, rows::Tone};
use crate::{
    Action, Studio,
    controls::{CAPTION, Icon, LABEL, button, turning},
    identity::{self, monogram},
};
use omarchycode::away::{Guest, Origin};
use omarchycode_remote::{Away, Elsewhere};
use rune::{El, Tx, row, text};

/// A list older than this no longer says what runs, in Unix seconds.
const CURRENT: i64 = 15 * 60;

impl Studio {
    /// The name given to a computer here, or else what it calls itself.
    fn device_name<'a>(&'a self, from: &'a Elsewhere) -> &'a str {
        match self.devices.computers.get(&from.device) {
            Some(known) => &known.name,
            None if from.name.is_empty() => "Another computer",
            None => &from.name,
        }
    }

    /// A computer's whole name, which gives way to nothing.
    pub fn device_mark(&self, name: &str) -> El {
        let c = self.data.colors;
        row()
            .center_y()
            .gap(4.)
            .shrink_by(0.)
            .help(format!("On {name}"))
            .child(Icon::Laptop.draw(12., c.muted))
            .child(text(name.to_owned()).font(CAPTION).color(c.muted))
    }

    /// This computer, on a row of its own thread.
    pub fn own_device(&self) -> El {
        self.device_mark(crate::devices::here())
    }

    /// Every other computer's threads under its name, beside the projects.
    pub fn away_rows(&self, mut list: El) -> El {
        let c = self.data.colors;
        for (at, from) in self.data.elsewhere.iter().enumerate().take(32) {
            if from.threads.is_empty() {
                continue;
            }
            let open = !self.threads.folded.contains(&from.device);
            let name = self.device_name(from).to_owned();
            let count = from.threads.len().to_string();
            list = list.child(
                button(
                    format!("device-{}", from.device),
                    format!("Threads on {name}, {count}"),
                    c,
                    Action::Thread(Input::Device(at)),
                )
                .expanded(open)
                .gap(6.)
                .child(turning(open, 15., c.text))
                .child(Icon::Devices.draw(13., c.muted))
                .child(
                    text(name)
                        .font(CAPTION)
                        .color(c.muted)
                        .grow(1.)
                        .min_w(0.)
                        .shrink()
                        .truncate(),
                )
                .child(text(count).font(CAPTION).color(c.muted)),
            );
            if open {
                for (n, t) in from.threads.iter().enumerate().take(64) {
                    list = list.child(self.away_row(from, t, (at, n)));
                }
            }
        }
        list
    }

    /// The same threads one by one, each with its time, for one list of all.
    pub(super) fn away_cards(&self) -> impl Iterator<Item = (Option<i64>, El)> {
        let lists = self.data.elsewhere.iter().enumerate().take(32);
        lists.flat_map(move |(at, from)| {
            let threads = from.threads.iter().enumerate().take(64);
            threads.map(move |(n, t)| (t.active, self.away_row(from, t, (at, n))))
        })
    }

    fn away_row(&self, from: &Elsewhere, t: &Away, at: (usize, usize)) -> El {
        let c = self.data.colors;
        let name = self.device_name(from);
        let current = self.now().saturating_sub(from.at) < CURRENT;
        let copy = self.copy_of(&from.device, t.id);
        let open = copy.is_some() && copy == self.active.target.thread;
        // An open copy knows more than the list does.
        let busy = copy.is_some_and(|id| self.jobs.contains_key(&id));
        let state = match t.status.as_str() {
            _ if busy => Some(("Working", Tone::Info.ink(c))),
            "running" if current => Some(("Working", Tone::Info.ink(c))),
            "failed" => Some(("Failed", c.error)),
            _ => None,
        };
        let when = t.active.map(|at| clock::age(self.now(), at));
        let (words, ink) = state.map_or_else(
            || (when.unwrap_or_default(), c.muted),
            |(words, ink)| (words.to_owned(), ink),
        );
        let project = (!t.loose).then(|| (monogram(&t.project, 14., c), t.project.clone()));
        let face = Face {
            project,
            branch: t.branch.as_deref().filter(|_| !t.loose),
            title: text(t.title.clone())
                .font(LABEL)
                .color(c.text)
                .truncate()
                .min_w(0.)
                .shrink()
                .grow(1.),
            slot: text(words).font(CAPTION).color(ink),
            provider: self.provider_mark(&t.provider, 13.),
            draft: copy.and_then(|id| self.waiting_draft(id)),
            device: self.device_mark(name),
            marks: copy
                .and_then(|id| self.popout_mark(id))
                .into_iter()
                .collect(),
        };
        let row = button(
            format!("away-{}-{}", from.device, t.id),
            format!("{}, on {name}", t.title),
            c,
            Action::Thread(Input::Away(at.0, at.1)),
        )
        .help(format!("{}\nOn {name}", t.title));
        let tone = (!t.loose).then(|| identity::tone(&t.project, c));
        self.card(self.card_face(row, self.shape(true), face), tone, open)
    }

    /// Opens it here. It keeps running where its files are.
    pub(super) fn away_pressed(&mut self, at: usize, thread: usize, tx: &mut Tx) {
        let Some(from) = self.data.elsewhere.get(at) else {
            return;
        };
        let Some(t) = from.threads.get(thread) else {
            return;
        };
        let origin = Origin {
            device: from.device.clone(),
            thread: t.id,
        };
        let guest = Guest {
            title: t.title.clone(),
            project: t.project.clone(),
            provider: t.provider.clone(),
            loose: t.loose,
        };
        self.open_guest(&origin, &guest, tx);
    }

    pub(super) fn fold_device(&mut self, at: usize) {
        let Some(device) = self.data.elsewhere.get(at).map(|e| e.device.clone()) else {
            return;
        };
        if !self.threads.folded.remove(&device) && self.threads.folded.len() < 64 {
            self.threads.folded.insert(device);
        }
    }

    /// A made-up computer for the render check.
    pub fn away_sample(&mut self) {
        let now = self.now();
        let away = |id: i64, (project, title): (&str, &str), status: &str, minutes: i64| Away {
            id,
            title: title.into(),
            project: project.into(),
            provider: "Claude".into(),
            status: status.into(),
            active: Some(now.saturating_sub(minutes.saturating_mul(60))),
            loose: project.is_empty(),
            branch: (!project.is_empty()).then(|| "master".into()),
        };
        self.data.elsewhere = vec![Elsewhere {
            device: "laptop".into(),
            name: "studio-macbook-pro".into(),
            at: now,
            threads: vec![
                away(4, ("Lighthouse", "Sketch the lamp housing"), "running", 0),
                away(3, ("", "Plan the long weekend"), "idle", 42),
            ],
        }];
    }
}
