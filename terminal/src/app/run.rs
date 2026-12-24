//! Turns of this window. Each has a thread of its own and tells the loop what
//! it hears.
use super::{
    Event, Tx,
    live::{Live, Runs, Update},
};
use anyhow::{Result, ensure};
use omarchycode::{
    DeliveryTarget, Output, Store, local_prompt,
    seat::{Doubt, Waiting},
    skills,
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

/// What a turn of this window tells about itself.
pub enum Told {
    /// The message is saved and the agent starts.
    Started {
        source: Option<DeliveryTarget>,
        turn: String,
    },
    Update(Update),
    Done(Box<Done>),
}

pub struct Done {
    pub result: Result<(), Failure>,
    /// The message, when it never reached the store. It is given back.
    pub unsent: Option<Waiting>,
    /// The message, when it may be on another computer. It is never given back.
    pub doubtful: Option<(Waiting, Doubt)>,
    /// What a local command answered.
    pub report: Option<String>,
    /// Text for the box, from a skill.
    pub draft: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Failure {
    Stopped,
    Other(String),
}

impl Done {
    pub fn new(result: Result<(), Failure>) -> Self {
        Self {
            result,
            unsent: None,
            doubtful: None,
            report: None,
            draft: None,
        }
    }
}

fn failure(error: &omarchycode::Error) -> Failure {
    match error {
        omarchycode::Error::Stopped => Failure::Stopped,
        other => Failure::Other(other.to_string()),
    }
}

/// `/brain skill use NAME REV --consent` puts the skill in the box.
fn skill(store: &Store, id: i64, prompt: &str) -> Option<Done> {
    let words: Vec<_> = prompt.split_whitespace().take(7).collect();
    let ["/brain", "skill", "use", name, rev, "--consent"] = words.as_slice() else {
        return None;
    };
    let op = skills::Op::parse(&["use", name, rev]).ok()?;
    let mut done = Done::new(Ok(()));
    match store.project_skills(id, &op, true) {
        Ok(page) if page.draft.is_some() => done.draft = page.draft,
        Ok(page) => done.report = Some(page.notice),
        Err(error) => done.report = Some(error.to_string()),
    }
    Some(done)
}

/// Only what another window cannot hear for itself is passed on.
pub fn update(output: Output<'_>) -> Option<Update> {
    Some(match output {
        Output::Text(text) | Output::Preview(text) => Update::Text(text.to_owned()),
        Output::Progress(note) => {
            let line = note.lines().next().unwrap_or_default();
            Update::Note(line.chars().filter(|c| !c.is_control()).take(256).collect())
        }
        Output::Tool(tool) => Update::Tool(tool.clone()),
        Output::Permission(ask) => Update::Ask(ask.cloned()),
        Output::Confirmed(_)
        | Output::Plan(_)
        | Output::Context(_)
        | Output::Usage(_)
        | Output::Meter(_) => return None,
    })
}

/// Sends a message. It is on disk before this is called.
pub fn send(store: Store, tx: Tx, id: i64, input: Waiting) -> Live {
    let token = Arc::new(AtomicBool::new(false));
    let mut live = Live::new(Runs::Here(token.clone()));
    let files = input.files.iter().map(|f| f.name.clone()).collect();
    live.sent = Some((input.prompt.clone(), files));
    std::thread::spawn(move || {
        let done = work(&store, &tx, id, (input, &token));
        // Once nobody listens, the store has what was said.
        let _heard = tx.send(Event::Told(id, Told::Done(Box::new(done))));
    });
    live
}

fn work(store: &Store, tx: &Tx, id: i64, (input, token): (Waiting, &AtomicBool)) -> Done {
    if let Some(done) = skill(store, id, &input.prompt) {
        return done;
    }
    if let Some(report) = store.local_command(id, &input.prompt) {
        let mut done = Done::new(Ok(()));
        // Its lines are lines, which two spaces at the end keep.
        done.report = Some(report.replace('\n', "  \n"));
        return done;
    }
    let mut saved = false;
    let source = input.delivery.clone();
    let result = store.run_for(
        (id, input.delivery.as_ref()),
        (&input.prompt, &input.files, &input.quotes),
        token,
        (
            |turn| {
                saved = true;
                let _heard = tx.send(Event::Told(id, Told::Started { source, turn }));
            },
            |output| {
                let Some(update) = update(output) else { return };
                if tx.send(Event::Told(id, Told::Update(update))).is_err() {
                    token.store(true, Ordering::Release);
                }
            },
        ),
    );
    let mut done = Done::new(result.map_err(|e| failure(&e)));
    done.unsent = (!saved).then_some(input);
    done
}

/// Whether this can be sent at all.
pub fn check(input: &Waiting) -> Result<()> {
    ensure!(
        input.prompt.len() <= omarchycode::MAX_PROMPT_BYTES,
        "Shorten the recovered draft to 128 KiB before sending"
    );
    omarchycode::validate_body(&input.prompt)?;
    ensure!(
        !local_prompt(&input.prompt) || input.files.is_empty(),
        "Remove the attached files first. This command stays here."
    );
    Ok(())
}
