//! What agents run right now: every command an agent started, with what it
//! takes of the computer. Each agent carries the path of its scratch folder in
//! its environment and hands it on to all it starts, so a command is found
//! even after its agent ended without stopping it.
use crate::{Result, Store};
use serde::Serialize;

#[cfg(target_os = "linux")]
mod read;
#[cfg(target_os = "linux")]
pub(crate) use read::alive;
#[cfg(all(test, target_os = "linux"))]
mod tests;

/// The variable that ties a process to a thread of one workspace.
pub(crate) const TAG: &str = "BOOCODE_SCRATCH";

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Command {
    pub thread: i64,
    /// Its first process and when that began, which name it exactly.
    #[serde(skip)]
    pub id: (i32, u64),
    /// The program and what it does, such as `cargo build`. What else it was
    /// started with can hold secrets.
    pub name: String,
    pub seconds: u64,
    /// Of the whole processor.
    pub cpu_percent: f64,
    pub memory_gb: f64,
    pub processes: usize,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub paused: bool,
    /// The turn that started it is over.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub left_behind: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signal {
    Stop,
    Pause,
    Resume,
}

impl Store {
    /// The commands agents run now, the busiest first. `moment` is how long
    /// their use of the processor is measured. Without it that stays zero.
    /// # Errors
    /// Returns storage errors.
    #[cfg(target_os = "linux")]
    pub fn commands(&self, moment: std::time::Duration) -> Result<Vec<Command>> {
        let running: std::collections::BTreeSet<i64> = self
            .db()?
            .prepare("SELECT thread FROM live_turns")?
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(read::commands(&self.work_home(), &running, moment))
    }

    /// # Errors
    /// None: other systems do not say what a process belongs to.
    #[cfg(not(target_os = "linux"))]
    #[expect(clippy::unnecessary_wraps, reason = "Linux can fail here")]
    pub fn commands(&self, _: std::time::Duration) -> Result<Vec<Command>> {
        Ok(Vec::new())
    }

    /// Stops, pauses or resumes one command with everything it started, and
    /// leaves its agent alone.
    /// # Errors
    /// Reports a command that already ended.
    #[cfg(target_os = "linux")]
    pub fn signal_command(&self, id: (i32, u64), signal: Signal) -> Result<()> {
        read::signal(&self.work_home(), id, signal)
    }

    /// # Errors
    /// Always: only Linux is supported.
    #[cfg(not(target_os = "linux"))]
    pub fn signal_command(&self, _: (i32, u64), _: Signal) -> Result<()> {
        Err(crate::rpc::invalid("This works on Linux so far"))
    }
}

/// Lets everything else go first, and the kernel end an agent's build before
/// the app when memory runs out.
pub(crate) fn give_way(pid: u32) {
    let Some(pid) = i32::try_from(pid)
        .ok()
        .and_then(rustix::process::Pid::from_raw)
    else {
        return;
    };
    // Neither is needed for the agent to work.
    let _slower = rustix::process::setpriority_process(Some(pid), 5);
    #[cfg(target_os = "linux")]
    let _first = std::fs::write(
        format!("/proc/{}/oom_score_adj", pid.as_raw_nonzero()),
        "500",
    );
}
