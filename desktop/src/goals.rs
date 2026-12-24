//! A thread's goal: the strip over the prompt, and sending the thread on.
use crate::{
    Action, Studio,
    controls::{CAPTION, Icon, LABEL, button, small},
    layout::Pane,
    settings::switch,
    worker::{Change, Submission},
};
use omarchycode::goal::{GO_ON, Goal, Rules, State, asked};
use rune::{El, Tx, col, row, text};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// How long to leave a goal alone after its turn could not be claimed.
const LATER: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug)]
pub enum Input {
    /// What may stop a thread's goal, or the next one's.
    Rules(Option<i64>, Rules),
    Pause(i64),
    Resume(i64),
    End(i64),
}

impl Input {
    pub fn apply(self, store: &omarchycode::Store) -> omarchycode::Result<()> {
        match self {
            Self::Rules(thread, rules) => store.set_goal_rules(thread, rules),
            Self::Pause(id) => store.pause_goal(id),
            Self::Resume(id) => store.resume_goal(id),
            Self::End(id) => store.end_goal(id),
        }
    }
}

fn unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_secs()).ok())
        .unwrap_or_default()
}

/// `42s`, `12m`, `3h 5m`.
fn lasted(seconds: i64) -> String {
    let seconds = seconds.max(0);
    let (hours, minutes) = (seconds / 3600, seconds % 3600 / 60);
    match (hours, minutes) {
        (0, 0) => format!("{seconds}s"),
        (0, _) => format!("{minutes}m"),
        (_, 0) => format!("{hours}h"),
        _ => format!("{hours}h {minutes}m"),
    }
}

fn turns(count: u32) -> String {
    match count {
        1 => "1 turn".into(),
        _ => format!("{count} turns"),
    }
}

impl Studio {
    /// Starts the next turn of every goal that is due.
    pub fn drive_goals(&mut self, tx: &mut Tx) -> bool {
        if self.worker.is_none()
            || self.pending.quit
            || self.jobs.len() >= 16
            || self.data.goals.is_empty()
        {
            return false;
        }
        let now = unix();
        let mut due = Vec::new();
        let mut waiting = false;
        for goal in self.data.goals.values() {
            let idle = goal.state == State::Active && !self.jobs.contains_key(&goal.thread);
            if !idle
                || self
                    .thread(goal.thread)
                    .is_none_or(|t| t.status == "running")
            {
                continue;
            }
            waiting = true;
            if goal.due <= now {
                due.push(goal.thread);
            }
        }
        if waiting {
            tx.wake_after(Duration::from_secs(1));
        }
        if self.goals_wait.is_some_and(|until| until > Instant::now()) {
            return waiting;
        }
        for id in due.into_iter().take(16) {
            self.next_goal_turn(id);
        }
        waiting
    }

    fn next_goal_turn(&mut self, id: i64) {
        let (Some(store), Some(worker)) = (&self.store, &self.worker) else {
            return;
        };
        let started = || -> omarchycode::Result<Option<crate::worker::Job>> {
            let Some(goal) = store.goal(id)?.filter(|g| g.state == State::Active) else {
                return Ok(None);
            };
            let provider = store.thread_by_id(id)?.provider;
            let target = store.delivery_target(id, &provider)?;
            if !store.claim_goal(id)? {
                return Ok(None);
            }
            let mut job = worker.run(id, Submission::plain(goal.next_prompt(), target))?;
            job.dispatch();
            Ok(Some(job))
        };
        match started() {
            Ok(Some(job)) => {
                self.jobs.insert(id, job);
                self.find.invalidate(id);
            }
            Ok(None) => self.goals_wait = Instant::now().checked_add(LATER),
            Err(error) => {
                self.note = Some(format!("The goal waits. {error}"));
                self.goals_wait = Instant::now().checked_add(LATER.saturating_mul(15));
            }
        }
    }

    /// Reads how a goal stands after a turn, and tells about it once it is
    /// over. None is a thread without one: its turn is told about as always.
    pub fn goal_after_turn(&mut self, id: i64) -> Option<State> {
        let goal = self.store.as_ref()?.goal(id).ok()??;
        // One that was over before this turn has nothing to say about it.
        if self
            .data
            .goals
            .get(&id)
            .is_some_and(|old| old.state != State::Active)
        {
            return None;
        }
        let state = goal.state;
        let (kind, body) = match state {
            State::Active => (None, String::new()),
            State::Reached => (
                Some(omarchycode::notices::Kind::Finished),
                format!("Goal reached after {}.", turns(goal.turns)),
            ),
            State::Paused | State::Blocked => (
                Some(omarchycode::notices::Kind::Failed),
                format!("The goal stands still. {}", goal.note),
            ),
        };
        self.data.goals.insert(id, goal);
        if let Some(kind) = kind {
            let title = self.thread_title(id);
            self.announce(kind, id);
            self.post_thread(kind, id, title, body);
        }
        Some(state)
    }

    pub fn goal_input(&mut self, input: Input) {
        self.write(Change::Goal(input));
    }

    /// What a pane's thread works toward, or would once its draft is sent.
    pub fn goal_strip(&self, pane: &Pane, card: El) -> El {
        let goal = pane.target.thread.and_then(|id| self.data.goals.get(&id));
        if let Some(goal) = goal {
            return card.child(self.goal_row(pane.number, goal));
        }
        if asked(&pane.draft.text).is_none() {
            return card;
        }
        let c = self.data.colors;
        let words = "Goes on, turn after turn, until this is done";
        card.child(
            Self::strip(pane.number)
                .child(Icon::Goal.draw(15., c.signal))
                .child(
                    text(words)
                        .font(LABEL)
                        .color(c.muted)
                        .truncate()
                        .grow(1.)
                        .shrink()
                        .min_w(0.),
                )
                .child(self.goal_switches(pane.target.thread, self.data.goal_rules)),
        )
    }

    fn strip(n: u8) -> El {
        row()
            .key(format!("pane-{n}/goal"))
            .w_full()
            .min_h(30.)
            .px(4.)
            .gap(8.)
            .center_y()
    }

    fn goal_row(&self, n: u8, goal: &Goal) -> El {
        let c = self.data.colors;
        let id = goal.thread;
        let over = goal.state != State::Active;
        let ink = match goal.state {
            State::Active | State::Reached => c.signal,
            State::Paused => c.muted,
            State::Blocked => c.error,
        };
        let mut help = goal.wanted.clone();
        if !goal.note.is_empty() {
            help.push_str("\n\n");
            help.push_str(&goal.note);
        }
        let named = col()
            .key(format!("pane-{n}/goal-text"))
            .grow(1.)
            .shrink()
            .min_w(0.)
            .gap(1.)
            .help(help)
            .child(
                text(goal.wanted.lines().next().unwrap_or_default().to_owned())
                    .font(LABEL)
                    .color(c.text)
                    .truncate(),
            )
            .child(
                text(self.goal_standing(goal))
                    .font(CAPTION)
                    .color(c.muted)
                    .truncate(),
            );
        let mark = if goal.state == State::Reached {
            Icon::Check
        } else {
            Icon::Goal
        };
        let mut strip = Self::strip(n)
            .min_h(38.)
            .child(mark.draw(15., ink))
            .child(named);
        if goal.state != State::Reached {
            strip = strip.child(self.goal_switches(Some(id), goal.rules));
        }
        let act = |input| Action::Goal(input);
        if goal.state == State::Active && goal.rules.can_pause {
            let key = format!("goal-pause-{id}");
            strip = strip.child(small(key, "Pause", Icon::Pause, c, act(Input::Pause(id))));
        }
        if matches!(goal.state, State::Paused | State::Blocked) {
            let key = format!("goal-resume-{id}");
            strip = strip.child(small(key, "Go on", Icon::Play, c, act(Input::Resume(id))));
        }
        let words = if over { "Put away" } else { "End the goal" };
        let key = format!("goal-end-{id}");
        strip.child(small(key, words, Icon::X, c, act(Input::End(id))))
    }

    /// Where a goal stands, in a few words.
    fn goal_standing(&self, goal: &Goal) -> String {
        let now = unix();
        let so_far = lasted(goal.ended.unwrap_or(now).saturating_sub(goal.begun));
        let done = turns(goal.turns);
        match goal.state {
            State::Active if self.jobs.contains_key(&goal.thread) => {
                format!("Turn {} · {so_far}", goal.turns.saturating_add(1))
            }
            State::Active if goal.due > now => {
                let left = lasted(goal.due.saturating_sub(now));
                format!("Goes on in {left} · {done}")
            }
            State::Active => format!("{done} · {so_far}"),
            State::Paused if goal.note.is_empty() => format!("Paused · {done}"),
            State::Paused => format!("Paused · {}", goal.note),
            State::Blocked => format!("Gave up · {}", goal.note),
            State::Reached => format!("Reached · {done} · {so_far}"),
        }
    }

    /// The two things that may stop a goal before it is reached.
    fn goal_switches(&self, thread: Option<i64>, rules: Rules) -> El {
        let c = self.data.colors;
        let id = thread.unwrap_or_default();
        let option = |key: &str, label: &'static str, on: bool, help: &'static str, next: Rules| {
            button(
                format!("goal-{key}-{id}"),
                format!("{label}, {}", if on { "on" } else { "off" }),
                c,
                Action::Goal(Input::Rules(thread, next)),
            )
            .role("switch")
            .h(26.)
            .px(5.)
            .gap(5.)
            .help(help)
            .child(
                text(label)
                    .font(CAPTION)
                    .color(if on { c.text } else { c.muted }),
            )
            .child(row().w(27.).h(16.).center().child(switch(c, on).scale(0.8)))
        };
        row()
            .center_y()
            .gap(6.)
            .child(option(
                "pausing",
                "Can pause",
                rules.can_pause,
                "Off: errors, limits, stops and restarts do not hold it up",
                Rules {
                    can_pause: !rules.can_pause,
                    ..rules
                },
            ))
            .child(option(
                "giving-up",
                "Can give up",
                rules.can_give_up,
                "Off: the agent keeps trying, even when it thinks this cannot be done",
                Rules {
                    can_give_up: !rules.can_give_up,
                    ..rules
                },
            ))
    }

    /// The message that sends a thread on, as a mark in its conversation.
    pub fn goal_mark(&self, message: &omarchycode::Message) -> Option<El> {
        if message.role != "user" || message.body != GO_ON {
            return None;
        }
        let c = self.data.colors;
        Some(
            row()
                .key(format!("message-{}", message.id))
                .max_w(self.column_width())
                .w_full()
                .h(26.)
                .gap(7.)
                .center_y()
                .child(Icon::Goal.draw(14., c.signal))
                .child(text("Sent on toward the goal").font(LABEL).color(c.muted)),
        )
    }
}

#[cfg(test)]
#[path = "goals/tests.rs"]
pub(crate) mod tests;
