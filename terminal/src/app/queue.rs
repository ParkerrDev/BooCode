//! Messages that wait for the turn before them. A saved queue never goes on
//! by itself: only a turn this window saw end lets the next one go.
use anyhow::{Context, Result, ensure};
use omarchycode::{
    DeliveryTarget, MAX_FILES, local_prompt,
    seat::{Doubt, MAX_WAITING, Waiting},
    validate_body,
};
use std::collections::VecDeque;

/// Messages a person can queue. One more may come back unsent.
pub const LIMIT: usize = 8;

#[derive(Clone, Debug, Default)]
pub struct Outbox {
    items: VecDeque<Waiting>,
    /// It goes on after the turn that runs now.
    running: bool,
    /// The first one can go.
    ready: bool,
    /// The agent was stopped on purpose, to send the first one now.
    urgent: bool,
}

/// Changes a line can take back when it could not be saved.
pub type Before = VecDeque<Waiting>;

impl Outbox {
    pub fn new(items: Vec<Waiting>, running: bool) -> Self {
        let mut line = Self {
            items: items.into(),
            ..Self::default()
        };
        line.running = running && line.next().is_some();
        line
    }

    /// The next one that may go by itself. One that may have arrived waits
    /// for the person.
    pub fn next(&self) -> Option<usize> {
        self.items.iter().position(|item| item.doubt.is_none())
    }

    /// Keeps one in sight that may be on another computer already.
    pub fn doubt(&mut self, mut item: Waiting, doubt: Doubt) {
        item.doubt = Some(doubt);
        item.delivery = None;
        self.items.push_front(item);
        self.pause();
    }

    /// What may have arrived, to look for it there.
    pub fn doubtful(&self) -> Vec<(Doubt, String)> {
        let all = self.items.iter().take(MAX_WAITING);
        all.filter_map(|item| Some((item.doubt.clone()?, item.prompt.clone())))
            .collect()
    }

    /// Drops what turned out to be there.
    pub fn found(&mut self, there: &[(Doubt, String)]) -> bool {
        let before = self.items.len();
        self.items.retain(|item| {
            let same = |(doubt, prompt): &(Doubt, String)| {
                item.doubt.as_ref() == Some(doubt) && item.prompt == *prompt
            };
            !there.iter().any(same)
        });
        before != self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn items(&self) -> &VecDeque<Waiting> {
        &self.items
    }

    pub fn restore(&mut self, before: Before) {
        self.items = before;
        self.pause();
    }

    pub fn running(&self) -> bool {
        self.running
    }

    pub fn urgent(&self) -> bool {
        self.urgent
    }

    pub fn valid(&self) -> bool {
        self.items.len() <= MAX_WAITING
            && self.items.iter().all(|item| {
                validate_body(&item.prompt).is_ok()
                    && !local_prompt(&item.prompt)
                    && item.files.len() <= MAX_FILES
            })
    }

    /// The queue's own messages follow the turn that one of them started.
    pub fn follow(&mut self, source: Option<&DeliveryTarget>, turn: &str) -> bool {
        for item in self.items.iter_mut().take(MAX_WAITING) {
            if let Some(target) = item.delivery.as_mut() {
                target.follow(source, turn);
            }
        }
        !self.is_empty()
    }

    pub fn pause(&mut self) {
        self.ready = false;
        self.running = false;
        self.urgent = false;
    }

    /// The first message goes as soon as nothing is in its way.
    pub fn arm(&mut self) {
        self.running = true;
        self.ready = true;
    }

    /// The turn before the queue ended.
    pub fn finished(&mut self, success: bool) {
        if self.next().is_none() || !(success || self.urgent) {
            self.pause();
        } else if self.running {
            self.arm();
        }
    }

    pub fn add(&mut self, item: Waiting, busy: bool) -> Result<()> {
        ensure!(self.items.len() < LIMIT, "Queue full. Draft kept.");
        if self.next().is_none() {
            self.running = busy;
        }
        self.items.push_back(item);
        Ok(())
    }

    /// Puts one that was not sent back in front.
    pub fn put_back(&mut self, item: Waiting) {
        self.items.push_front(item);
    }

    pub fn take(&mut self, at: usize) -> Result<Waiting> {
        self.items.remove(at).context("This message has gone")
    }

    /// Puts this one first and lets it go as soon as the agent stops.
    pub fn hurry(&mut self, at: usize) -> Result<()> {
        let mut item = self.take(at)?;
        // The person said so, whether or not it is there.
        item.doubt = None;
        self.items.push_front(item);
        self.running = true;
        self.urgent = true;
        Ok(())
    }

    /// Other words for one that waits, if it is still the same.
    pub fn reword(&mut self, at: usize, was: &str, prompt: String) -> Result<()> {
        let item = self.items.get_mut(at).filter(|item| item.prompt == was);
        item.context("This message has gone")?.prompt = prompt;
        self.pause();
        Ok(())
    }

    pub fn shift(&mut self, at: usize, earlier: bool) -> Result<()> {
        let to = if earlier {
            at.checked_sub(1)
        } else {
            at.checked_add(1)
        };
        let to = to.filter(|to| *to < self.items.len());
        let to = to.context("End of queue")?;
        self.items.swap(at.min(to), at.max(to));
        Ok(())
    }

    /// The first message, once it may go. Asking takes the permission away
    /// again, so nothing is sent twice.
    pub fn due(&mut self) -> bool {
        let ready = std::mem::take(&mut self.ready);
        if ready {
            self.pause();
        }
        ready && self.next().is_some()
    }

    /// Whether the rest goes on after the one that was just sent.
    pub fn go_on(&mut self) {
        self.running = self.next().is_some();
    }

    /// Why each one may have arrived already. Empty for the others.
    pub fn doubts(&self, computer: Option<&str>) -> Vec<String> {
        let words = |doubt| super::App::doubt_words(computer, doubt);
        let all = self.items.iter().map(|item| item.doubt.as_ref());
        all.map(|doubt| doubt.map_or_else(String::new, words))
            .collect()
    }

    /// Each message in one line, for the screen.
    pub fn lines(&self) -> Vec<String> {
        self.items
            .iter()
            .map(|item| match item.files.len() {
                0 => item.prompt.clone(),
                1 => format!("{} (1 file)", item.prompt),
                n => format!("{} ({n} files)", item.prompt),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_may_have_arrived_never_goes_by_itself() -> Result<()> {
        let mut line = queue(&["after"]);
        let unsure = Doubt {
            after: 4,
            why: "It could not be reached.".into(),
        };
        let item = queue(&["pay"]).take(0)?;
        line.doubt(item, unsure.clone());
        assert!(!line.running && line.next() == Some(1));
        // Only the one after it can be let go.
        line.arm();
        assert!(line.due());
        line.take(1)?;
        line.go_on();
        line.arm();
        assert!(!line.due() && !line.running);
        let there = [(unsure.clone(), "other".to_owned())];
        assert!(!line.found(&there));
        assert_eq!(line.doubtful(), [(unsure, "pay".to_owned())]);
        // Sent again it is a message like any other.
        line.hurry(0)?;
        assert!(line.doubtful().is_empty() && line.next() == Some(0));
        Ok(())
    }

    fn queue(prompts: &[&str]) -> Outbox {
        let item = |prompt: &&str| Waiting {
            prompt: (*prompt).to_owned(),
            ..Waiting::default()
        };
        Outbox::new(prompts.iter().map(item).collect(), false)
    }

    #[test]
    fn saved_queues_never_resume_from_a_timer() -> Result<()> {
        let mut line = queue(&["first", "second"]);
        assert!(!line.due());
        line.finished(true);
        assert!(!line.due(), "nobody let it go");
        line.running = true;
        line.finished(true);
        assert!(line.ready);
        assert!(line.shift(0, true).is_err());
        line.shift(0, false)?;
        assert!(line.shift(1, false).is_err());
        assert_eq!(line.lines(), ["second", "first"]);
        let restored = Outbox::new(line.items().iter().cloned().collect(), false);
        assert!(restored.valid() && !restored.running && !restored.ready);
        assert!(line.due() && !line.due());
        Ok(())
    }

    #[test]
    fn send_now_goes_first_even_though_the_turn_was_stopped() -> Result<()> {
        let mut line = queue(&["first", "second"]);
        line.running = true;
        line.finished(false);
        assert!(!line.running && !line.ready);
        line.hurry(1)?;
        assert_eq!(line.lines(), ["second", "first"]);
        line.finished(false);
        assert!(line.ready && line.running);
        Ok(())
    }

    #[test]
    fn reject_local_commands_corrupt_and_excess_queued_prompts() {
        for prompt in ["", "bad\0text", "/brain help", "/github status"] {
            assert!(!queue(&[prompt]).valid());
        }
        assert!(queue(&["saved"; MAX_WAITING]).valid());
        assert!(!queue(&["saved"; MAX_WAITING + 1]).valid());
        let mut line = queue(&["saved"; LIMIT]);
        assert!(line.add(Waiting::default(), true).is_err());
    }
}
