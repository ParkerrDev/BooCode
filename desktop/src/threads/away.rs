//! Which computer a thread belongs to. With one computer nothing is said. Once
//! another is paired, every row names its own, and the other computer's latest
//! threads are listed too.
use super::{Input, clock, rows::Tone};
use crate::{
    Action, Studio,
    controls::{CAPTION, Icon, LABEL, button, turning},
};
use omarchycode_remote::{Away, Elsewhere};
use rune::{El, col, el, row, text};

/// A list older than this no longer says what runs, in Unix seconds.
const CURRENT: i64 = 15 * 60;

impl Studio {
    /// Whether there is another computer to tell this one from.
    fn several_devices(&self) -> bool {
        !self.data.elsewhere.is_empty() || !self.devices.computers.list.is_empty()
    }

    /// The name given to a computer here, or else what it calls itself.
    fn device_name<'a>(&'a self, from: &'a Elsewhere) -> &'a str {
        match self.devices.computers.get(&from.device) {
            Some(known) => &known.name,
            None if from.name.is_empty() => "Another computer",
            None => &from.name,
        }
    }

    fn device_mark(&self, name: &str) -> El {
        let c = self.data.colors;
        row()
            .center_y()
            .gap(3.)
            .max_w(96.)
            .shrink_by(0.)
            .help(format!("On {name}"))
            .child(Icon::Devices.draw(12., c.muted))
            .child(
                text(name.to_owned())
                    .font(CAPTION)
                    .color(c.muted)
                    .min_w(0.)
                    .shrink()
                    .truncate(),
            )
    }

    /// This computer, on a row of its own thread.
    pub(super) fn own_device(&self) -> Option<El> {
        self.several_devices()
            .then(|| self.device_mark(crate::devices::here()))
    }

    /// Every other computer's threads under its name.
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
                .child(turning(open, 12., c.muted))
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

    fn away_row(&self, from: &Elsewhere, t: &Away, at: (usize, usize)) -> El {
        let c = self.data.colors;
        let name = self.device_name(from);
        let current = self.now().saturating_sub(from.at) < CURRENT;
        let state = match t.status.as_str() {
            "running" if current => Some(("Working", Tone::Info.ink(c))),
            "failed" => Some(("Failed", c.error)),
            _ => None,
        };
        let when = t.active.map(|at| clock::age(self.now(), at));
        let (words, ink) = state.map_or_else(
            || (when.unwrap_or_default(), c.muted),
            |(words, ink)| (words.to_owned(), ink),
        );
        let title = text(t.title.clone())
            .font(LABEL)
            .color(c.text)
            .truncate()
            .min_w(0.)
            .shrink()
            .grow(1.);
        let place = text(t.project.clone())
            .font(CAPTION)
            .color(c.muted)
            .truncate()
            .min_w(0.)
            .shrink();
        let line = |h| row().h(h).center_y().gap(6.);
        button(
            format!("away-{}-{}", from.device, t.id),
            format!("{}, on {name}", t.title),
            c,
            Action::Thread(Input::Away(at.0, at.1)),
        )
        .h(54.)
        .radius(f32::from(self.options.shown().row_corner))
        .help(format!("{}\n{} on {name}", t.title, t.project))
        .child(
            col()
                .grow(1.)
                .min_w(0.)
                .shrink()
                .gap(3.)
                .child(
                    line(20.)
                        .child(title)
                        .child(text(words).font(CAPTION).color(ink)),
                )
                .child(
                    line(16.)
                        .child(place)
                        .child(el().grow(1.))
                        .child(self.device_mark(name))
                        .child(self.provider_mark(&t.provider, 13.)),
                ),
        )
    }

    /// A thread runs where its files are, so it is continued there.
    pub(super) fn away_pressed(&mut self, at: usize, thread: usize) {
        let Some(from) = self.data.elsewhere.get(at) else {
            return;
        };
        if let Some(t) = from.threads.get(thread) {
            let name = self.device_name(from);
            self.note = Some(format!(
                "“{}” is on {name}. Open BooCode there to continue it.",
                t.title
            ));
        }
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
        let away = |id: i64, title: &str, status: &str, minutes: i64| Away {
            id,
            title: title.into(),
            project: "Lighthouse".into(),
            provider: "Claude".into(),
            status: status.into(),
            active: Some(now.saturating_sub(minutes.saturating_mul(60))),
        };
        self.data.elsewhere = vec![Elsewhere {
            device: "laptop".into(),
            name: "laptop".into(),
            at: now,
            threads: vec![
                away(4, "Sketch the lamp housing", "running", 0),
                away(3, "Check the parts list", "idle", 42),
            ],
        }];
    }
}
