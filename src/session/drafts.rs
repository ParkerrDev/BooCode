use std::{
    cell::Cell,
    time::{Duration, Instant},
};

const QUIET: Duration = Duration::from_millis(400);
const MAX_WAIT: Duration = Duration::from_secs(2);
const RETRY: Duration = Duration::from_secs(5);

/// A private session save can wait for a typing pause. Continuous typing
/// still gets a checkpoint, and a successful synchronous save supersedes it.
#[derive(Default)]
pub struct DraftSave(Cell<Option<Pending>>);

#[derive(Clone, Copy)]
enum Pending {
    Edits { first: Instant, last: Instant },
    Retry(Instant),
}

impl DraftSave {
    pub fn edited(&mut self) {
        self.record(Instant::now());
    }

    fn record(&self, now: Instant) {
        let first = match self.0.get() {
            Some(Pending::Edits { first, .. }) => first,
            _ => now,
        };
        self.0.set(Some(Pending::Edits { first, last: now }));
    }

    #[must_use]
    pub fn wait(&self) -> Option<Duration> {
        self.remaining(Instant::now())
    }

    fn remaining(&self, now: Instant) -> Option<Duration> {
        let after =
            |since, delay: Duration| delay.saturating_sub(now.saturating_duration_since(since));
        Some(match self.0.get()? {
            Pending::Edits { first, last } => after(last, QUIET).min(after(first, MAX_WAIT)),
            Pending::Retry(at) => after(at, RETRY),
        })
    }

    pub fn failed(&mut self) {
        self.0.set(Some(Pending::Retry(Instant::now())));
    }

    pub fn saved(&self) {
        self.0.set(None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::{Context, Result};

    #[test]
    fn a_typing_burst_waits_for_quiet_without_postponing_the_first_checkpoint() -> Result<()> {
        let save = DraftSave::default();
        let start = Instant::now();
        let at = |ms| {
            start
                .checked_add(Duration::from_millis(ms))
                .context("test time")
        };
        assert_eq!(save.remaining(start), None);
        save.record(start);
        assert_eq!(save.remaining(at(399)?), Some(Duration::from_millis(1)));
        assert_eq!(save.remaining(at(400)?), Some(Duration::ZERO));
        for step in 1_u64..=19 {
            let now = at(step.saturating_mul(100))?;
            save.record(now);
            assert!(save.remaining(now).is_some_and(|wait| !wait.is_zero()));
        }
        assert_eq!(save.remaining(at(2000)?), Some(Duration::ZERO));
        save.saved();
        assert_eq!(save.remaining(at(2100)?), None);
        Ok(())
    }

    #[test]
    fn a_failure_waits_to_retry_but_new_typing_can_save_sooner() -> Result<()> {
        let mut save = DraftSave::default();
        save.failed();
        let now = Instant::now();
        assert!(save.remaining(now).is_some_and(|wait| wait > QUIET));
        assert_eq!(
            save.remaining(now.checked_add(RETRY).context("test time")?),
            Some(Duration::ZERO)
        );
        save.record(now);
        assert_eq!(save.remaining(now), Some(QUIET));
        save.saved();
        assert_eq!(save.wait(), None);
        Ok(())
    }
}
