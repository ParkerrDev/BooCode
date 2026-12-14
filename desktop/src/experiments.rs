use crate::{
    Action, Panel, Studio,
    controls::{BODY, CAPTION, Icon, LABEL, TITLE, button, named, scroll, small},
};
use omarchycode::{
    Store,
    experiments::{self, Arm, History, Progress, Record},
};
use rune::{El, Tx, col, el, row, text};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

#[derive(Clone)]
pub enum Input {
    Open,
    Rounds(u8),
    Run,
    Start(u8),
    Cancel,
    Replay(i64),
    Apply(i64, String),
    Undo(i64),
    Back,
}

#[derive(Default)]
pub struct State {
    pub open: bool,
    rounds: u8,
    busy: bool,
    cancel: Option<Arc<AtomicBool>>,
    progress: Option<Progress>,
    error: Option<String>,
    history: History,
    review: Option<Record>,
}

pub enum Reply {
    Progress(Progress),
    Ready(Box<History>, Option<Box<Record>>),
    Error(String),
}

pub fn execute(
    store: &Store,
    input: Input,
    stop: &AtomicBool,
    progress: impl FnMut(Progress),
) -> omarchycode::Result<Reply> {
    let review = match input {
        Input::Start(n) => Some(store.run_experiment(n, stop, progress)?),
        Input::Replay(0) => {
            let report = experiments::hermes()?;
            Some(Record {
                id: 0,
                digest: String::new(),
                decision: report.replay()?,
                report,
            })
        }
        Input::Replay(id) => Some(store.experiment(id)?),
        Input::Apply(id, digest) => {
            store.approve_experiment(id, &digest)?;
            None
        }
        Input::Undo(id) => {
            store.undo_experiment(id)?;
            None
        }
        _ => None,
    };
    Ok(Reply::Ready(
        Box::new(store.experiments()?),
        review.map(Box::new),
    ))
}

impl State {
    pub fn receive(&mut self, reply: Reply) {
        match reply {
            Reply::Progress(p) => {
                self.progress = Some(p);
                return;
            }
            Reply::Ready(history, review) => {
                self.history = *history;
                self.review = review.map(|v| *v);
            }
            Reply::Error(e) => self.error = Some(e),
        }
        self.progress = None;
        self.cancel = None;
        self.busy = false;
    }

    fn stop(&self) {
        if let Some(flag) = &self.cancel {
            flag.store(true, Ordering::Release);
        }
    }
}

impl Studio {
    pub fn experiment_input(&mut self, op: Input, tx: &mut Tx) {
        if self.panel != Some(Panel::Actions) {
            return;
        }
        let state = &mut self.experiments;
        if matches!(op, Input::Open) {
            state.open = true;
            tx.focus("close-experiments", false);
            if state.review.is_some() {
                return;
            }
        } else if !state.open {
            return;
        }
        if matches!(op, Input::Cancel) {
            return state.stop();
        }
        if state.busy {
            return;
        }
        state.error = None;
        let flag = Arc::new(AtomicBool::new(false));
        let job = match op {
            Input::Start(_) => return,
            Input::Rounds(n) => {
                state.rounds = n.clamp(1, 3);
                return;
            }
            Input::Run => {
                state.cancel = Some(flag.clone());
                Input::Start(state.rounds.max(1))
            }
            Input::Back => {
                state.review = None;
                return;
            }
            Input::Apply(id, ref digest)
                if !state.review.as_ref().is_some_and(|r| {
                    r.id == id && r.digest == *digest && r.decision.winner.is_some() && id > 0
                }) =>
            {
                return;
            }
            Input::Undo(id) if state.history.active.id != id => return,
            _ => op,
        };
        let Some(worker) = &self.worker else {
            if matches!(job, Input::Replay(0))
                && let Some(store) = &self.store
            {
                state.receive(
                    execute(store, job, &flag, |_| {})
                        .unwrap_or_else(|e| Reply::Error(e.to_string())),
                );
            }
            return;
        };
        state.busy = true;
        if let Err(e) = worker.experiment(job, flag) {
            state.receive(Reply::Error(e.to_string()));
        }
    }

    pub fn experiment_button(&self) -> El {
        let c = self.data.colors;
        let label = if self.experiments.cancel.is_some() {
            "Running…"
        } else {
            "Experiments"
        };
        named(
            "experiments",
            label,
            Icon::Flask,
            c,
            Action::Experiment(Input::Open),
        )
        .help("Improve the thread organizer with Auto Hillclimb")
        .h(30.)
    }

    pub fn experiment_panel(&self, width: f32, height: f32) -> El {
        let c = self.data.colors;
        let state = &self.experiments;
        let w = (width - 24.).min(478.);
        let h = (height - 80.).min(if state.review.is_some() {
            450.
        } else if state.history.runs.is_empty() {
            318.
        } else {
            412.
        });
        let mut head = row()
            .center_y()
            .gap(8.)
            .child(Icon::Flask.draw(17., c.muted))
            .child(text("Auto Hillclimb").color(c.text).font(TITLE).grow(1.));
        if state.review.is_some() {
            head = head.child(
                named(
                    "experiment-back",
                    "Experiments",
                    Icon::Back,
                    c,
                    Action::Experiment(Input::Back),
                )
                .h(28.)
                .disabled(state.busy),
            );
        }
        head = head.child(small(
            "close-experiments",
            "Close",
            Icon::X,
            c,
            Action::Dismiss,
        ));
        let mut list = scroll("experiments-list").gap(10.);
        if let Some(msg) = &state.error {
            list = list.child(text(msg.clone()).font(LABEL).color(c.error).wrap());
        }
        let content = if let Some(record) = &state.review {
            self.experiment_review(list, record)
        } else if state.cancel.is_some() {
            self.experiment_progress(list)
        } else {
            self.experiment_start(list)
        };
        col()
            .key("experiment-panel")
            .w(w)
            .h(h)
            .pin(Some((width - w) / 2.), Some((height - h) / 2.), None, None)
            .fill(c.rail.mix(c.text, 0.01))
            .border(1., c.line)
            .radius(14.)
            .padding(16.)
            .gap(12.)
            .modal_tx(true, |s: &mut Self, tx| s.dismiss(tx))
            .child(head)
            .child(content)
    }

    fn experiment_progress(&self, list: El) -> El {
        let c = self.data.colors;
        let state = &self.experiments;
        let progress = state.progress.as_ref().map_or_else(
            || "Connecting to local model…".into(),
            |p| format!("{} of {} requests  ·  {}", p.calls, p.cap, p.step),
        );
        let stopping = state
            .cancel
            .as_ref()
            .is_some_and(|v| v.load(Ordering::Acquire));
        list.child(
            text("Testing organizer instructions")
                .font(TITLE)
                .color(c.text),
        )
        .child(text(progress).font(BODY).color(c.muted).wrap())
        .child(
            named(
                "cancel-experiment",
                if stopping {
                    "Stopping…"
                } else {
                    "Cancel experiment"
                },
                Icon::X,
                c,
                Action::Experiment(Input::Cancel),
            )
            .disabled(stopping),
        )
    }

    fn experiment_controls(&self, rounds: u8) -> El {
        let c = self.data.colors;
        let state = &self.experiments;
        let mut bar = row()
            .center_y()
            .gap(3.)
            .child(text("Rounds").color(c.muted).font(LABEL).pr(6.));
        for n in 1..=3 {
            let mut btn = button(
                format!("rounds-{n}"),
                format!("{n} rounds"),
                c,
                Action::Experiment(Input::Rounds(n)),
            )
            .w(28.)
            .h(28.)
            .px(0.)
            .center()
            .child(text(n.to_string()).font(LABEL).color(c.text));
            if rounds == n {
                btn = btn.fill(c.text.alpha(0.12));
            }
            bar = bar.child(btn.disabled(state.busy));
        }
        bar = bar.child(el().grow(1.)).child(
            named(
                "run-experiment",
                "Run locally",
                Icon::Play,
                c,
                Action::Experiment(Input::Run),
            )
            .h(30.)
            .fill(c.tint)
            .disabled(state.busy),
        );
        bar
    }

    fn experiment_start(&self, mut list: El) -> El {
        let c = self.data.colors;
        let state = &self.experiments;
        let rounds = state.rounds.max(1);
        let bar = self.experiment_controls(rounds);
        let max = experiments::call_limit(rounds);
        list=list.child(text("Organize threads").font(TITLE).color(c.text))
            .child(text(format!("Compare naming rules on sample conversations. Up to {max} requests to the local model on port 8082. Review changes before applying them.")).font(BODY).color(c.muted).wrap())
            .child(bar).child(el().h(1.).fill(c.line));
        let active = &state.history.active;
        if active.run.is_some() {
            list = list
                .child(
                    text(format!("Active guidance · revision {}", active.id))
                        .font(CAPTION)
                        .color(c.muted),
                )
                .child(
                    text(active.instructions.clone())
                        .font(BODY)
                        .color(c.text)
                        .wrap(),
                );
            if active.restored_from.is_none() {
                list = list.child(
                    named(
                        "undo-experiment",
                        "Undo guidance",
                        Icon::Back,
                        c,
                        Action::Experiment(Input::Undo(active.id)),
                    )
                    .disabled(state.busy),
                );
            }
        }
        list = list.child(
            named(
                "hermes-replay",
                "Replay Hermes sample offline",
                Icon::History,
                c,
                Action::Experiment(Input::Replay(0)),
            )
            .disabled(state.busy),
        );
        self.experiment_history(list)
    }

    fn experiment_history(&self, mut list: El) -> El {
        let c = self.data.colors;
        let state = &self.experiments;
        for run in state.history.runs.iter().take(32) {
            let status = if run.winner.is_some() {
                "Confirmed"
            } else {
                "No change"
            };
            list = list.child(
                button(
                    format!("replay-{}", run.id),
                    "Review experiment",
                    c,
                    Action::Experiment(Input::Replay(run.id)),
                )
                .h(42.)
                .disabled(state.busy)
                .child(
                    col()
                        .grow(1.)
                        .min_w(0.)
                        .child(
                            text(format!("#{}  ·  {}", run.id, run.model))
                                .font(LABEL)
                                .color(c.text)
                                .truncate(),
                        )
                        .child(
                            text(crate::actions::when(Some(run.started)))
                                .font(CAPTION)
                                .color(c.muted),
                        ),
                )
                .child(text(status).font(CAPTION).color(c.muted))
                .child(Icon::Chevron.draw(14., c.muted)),
            );
        }
        list
    }

    fn experiment_review(&self, mut list: El, r: &Record) -> El {
        let c = self.data.colors;
        let sample = r.id == 0;
        let run = &r.report;
        let cost = if sample {
            "Recorded • No model calls".into()
        } else {
            let tokens = run.tokens.map_or_else(
                || "Token count unavailable".into(),
                |n| format!("{n} tokens"),
            );
            format!(
                "{} requests · {tokens} · revision {}",
                run.calls, run.version
            )
        };
        list = list
            .child(text(run.model.clone()).font(TITLE).color(c.text).wrap())
            .child(text(cost).font(CAPTION).color(c.muted))
            .child(
                text(r.decision.reason.clone())
                    .font(LABEL)
                    .color(c.text)
                    .wrap(),
            );
        if let [base, last] = run.held_out.as_slice() {
            list = list.child(self.trial_line("Unseen tasks", base, last));
        }
        if let Some(base) = run.arm("base") {
            list = list.child(
                text(format!(
                    "Development · {} points of baseline variation",
                    r.decision.noise
                ))
                .font(CAPTION)
                .color(c.muted),
            );
            for arm in run.arms.iter().take(16).filter(|a| a.id.contains("-a")) {
                list = list.child(self.trial_line(&arm.id, base, arm));
            }
        }
        self.experiment_guidance(list, r)
    }

    fn experiment_guidance(&self, mut list: El, r: &Record) -> El {
        let c = self.data.colors;
        let run = &r.report;
        if r.id != 0
            && let Some(arm) = r.decision.winner.as_deref().and_then(|id| run.arm(id))
        {
            list = list
                .child(el().h(1.).fill(c.line))
                .child(
                    text("Proposed organizer guidance")
                        .font(TITLE)
                        .color(c.text),
                )
                .child(
                    text(arm.instruction.clone())
                        .font(BODY)
                        .color(c.text)
                        .wrap(),
                );
            let active = &self.experiments.history.active;
            if active.id == run.version {
                list = list.child(
                    named(
                        "apply-experiment",
                        "Apply to future organizer runs",
                        Icon::Check,
                        c,
                        Action::Experiment(Input::Apply(r.id, r.digest.clone())),
                    )
                    .disabled(self.experiments.busy)
                    .fill(c.tint),
                );
            } else {
                list = list.child(
                    text("The active revision has changed.")
                        .font(CAPTION)
                        .color(c.muted),
                );
            }
        }
        list
    }

    fn trial_line(&self, name: &str, base: &Arm, arm: &Arm) -> El {
        let c = self.data.colors;
        let scores = format!(
            "{} / {}   →   {} / {}",
            base.score(),
            base.possible(),
            arm.score(),
            arm.possible()
        );
        let valid = arm.cells.iter().all(|cell| cell.gates);
        row()
            .center_y()
            .gap(8.)
            .h(26.)
            .child(text(name.to_owned()).font(LABEL).color(c.muted).grow(1.))
            .child(
                text(if valid {
                    scores
                } else {
                    format!("{scores}  ·  Invalid")
                })
                .font(LABEL)
                .color(if valid { c.text } else { c.error }),
            )
    }
}
