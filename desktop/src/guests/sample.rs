//! Made-up threads of another computer, for renders. Nothing is asked.
use super::{Model, Offer};
use crate::{Studio, Target};
use omarchycode::{Project, Thread, away::Origin};
use omarchycode_remote::Place;

/// The number a made-up copy and its project have here.
const COPY: i64 = 9_001;

fn models() -> Vec<Model> {
    let levels = |all: &[&str]| all.iter().map(|l| (*l).to_owned()).collect::<Vec<_>>();
    let model = |(provider, id, name): (&str, &str, &str), all: &[&str]| Model {
        provider: provider.into(),
        id: id.into(),
        name: name.into(),
        levels: levels(all),
        level: "medium".into(),
        favorite: false,
    };
    let four = ["low", "medium", "high", "max"];
    vec![
        model(("Claude", "claude-opus-5-6", "Claude Opus 5.6"), &four),
        model(("Claude", "claude-sonnet-5-6", "Claude Sonnet 5.6"), &four),
        model(("Claude", "claude-haiku-5-5", "Claude Haiku 5.5"), &four),
        model(("Codex", "gpt-6.3-astra", "GPT-6.3 Astra"), &four),
    ]
}

impl Studio {
    /// The menu of a new thread, with one computer pressed and what it has.
    pub fn sample_places(&mut self) {
        let place = |id, name: &str| Place {
            id,
            name: name.into(),
            loose: name.is_empty(),
        };
        let offer = Offer {
            places: vec![
                place(1, ""),
                place(2, "Atlas"),
                place(3, "Harbor"),
                place(4, "Lighthouse"),
                place(5, "Weather station firmware for the roof"),
            ],
            providers: vec!["Claude".into(), "Codex".into()],
        };
        self.devices.computers.menu = true;
        self.devices.computers.over = Some(self.active.number);
        self.guests.offer = Some(("desk".into(), Some(Ok(offer))));
    }

    /// Opens a copy of a thread on the desk. A blank one has no messages.
    pub fn sample_guest(&mut self, messages: Vec<omarchycode::Message>, tx: &mut rune::Tx) {
        let title = if messages.is_empty() {
            "New thread"
        } else {
            "Sketch the lamp housing"
        };
        let origin = Origin {
            device: "desk".into(),
            thread: 4,
        };
        self.data.copies.threads.insert(COPY, origin);
        self.data.copies.projects = vec![Project {
            id: COPY,
            name: "Lighthouse".into(),
            roots: Vec::new(),
        }];
        self.data.overview.threads.retain(|t| t.id != COPY);
        self.data.overview.threads.push(Thread {
            id: COPY,
            project: COPY,
            parent: None,
            title: title.into(),
            provider: "Claude".into(),
            status: "idle".into(),
            model: Some("claude-opus-5-6".into()),
            effort: Some("high".into()),
            fast: false,
            folder: None,
            pull: None,
        });
        if let Some(mut page) = self.data.histories.values().next().cloned() {
            page.messages = messages;
            self.data.histories.insert(COPY, page);
        }
        let target = Target {
            project: COPY,
            thread: Some(COPY),
            parent: None,
        };
        self.select(target, tx);
        self.active.provider = "Claude".into();
    }

    /// A message whose computer went away before it answered.
    pub fn sample_doubt(&mut self) {
        let doubt = super::Doubt {
            after: 0,
            why: crate::devices::computers::explain("error sending request"),
        };
        let input = crate::worker::Submission::plain(
            "Also check the lid against the new hinge.".into(),
            super::nowhere(),
        );
        self.keep_doubtful(COPY, input, doubt);
    }

    pub fn sample_guest_models(&mut self) {
        self.guests.models = Some((COPY, Some(Ok(models()))));
    }

    /// Its computer went to sleep.
    pub fn sample_silence(&mut self) {
        let why = crate::devices::computers::explain("error sending request");
        self.guests.models = Some((COPY, Some(Err(why.clone()))));
        self.guests.silent.insert(COPY, why);
    }
}
