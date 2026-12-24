//! What this computer is doing right now: processor, both kinds of graphics
//! chip, memory, disks and the busiest programs. Everything is read from the
//! kernel without root, and nothing is woken up to be measured.
#[cfg(target_os = "linux")]
mod gpu;
#[cfg(target_os = "linux")]
mod read;
#[cfg(all(test, target_os = "linux"))]
mod tests;

use crate::Result;
use serde::Serialize;

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Machine {
    pub uptime_seconds: u64,
    pub cpu: Cpu,
    pub memory: Memory,
    pub gpus: Vec<Gpu>,
    pub disks: Vec<Disk>,
    /// The programs that used the most processor time, then the most memory.
    pub programs: Vec<Program>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Cpu {
    pub name: String,
    pub threads: usize,
    pub used_percent: Option<f64>,
    /// Average number of waiting programs over 1, 5 and 15 minutes.
    pub load: Vec<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub celsius: Option<f64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Memory {
    pub total_gb: f64,
    pub used_gb: f64,
    /// What programs can still take, with caches given back.
    pub available_gb: f64,
    pub swap_total_gb: f64,
    pub swap_used_gb: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "only Linux reads it")
)]
pub enum GpuKind {
    /// Part of the processor.
    Integrated,
    /// A chip of its own.
    Discrete,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Gpu {
    pub name: String,
    pub kind: GpuKind,
    /// Powered down. It is left asleep, so nothing else is known about it.
    pub asleep: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub used_percent: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory_used_gb: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory_total_gb: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub celsius: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub watts: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Disk {
    pub mounted_at: String,
    pub total_gb: f64,
    pub free_gb: f64,
    pub used_percent: f64,
}

/// A program by its name only: what it was started with can hold secrets.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Program {
    pub pid: i32,
    pub name: String,
    /// Of one processor thread, so a busy program can pass 100.
    pub cpu_percent: f64,
    pub memory_gb: f64,
}

/// Measure for a moment, then report. `programs` limits each of the two lists.
/// # Errors
/// Reports a system that this cannot be read on.
#[cfg(target_os = "linux")]
pub fn machine(programs: usize) -> Result<Machine> {
    Ok(read::machine(programs))
}

/// # Errors
/// Always: only Linux is supported.
#[cfg(not(target_os = "linux"))]
pub fn machine(_: usize) -> Result<Machine> {
    Err(crate::Error::Invalid(
        "The computer's state can only be read on Linux so far".into(),
    ))
}

/// One decimal is all these numbers are good for.
pub(crate) fn tidy(value: f64) -> f64 {
    (value * 10.).round() / 10.
}

#[expect(clippy::cast_precision_loss, reason = "sizes are shown to one decimal")]
pub(crate) fn number(value: u64) -> f64 {
    value as f64
}

pub(crate) fn gigabytes(bytes: u64) -> f64 {
    tidy(number(bytes) / 1e9)
}

#[cfg(target_os = "linux")]
fn percent(part: u64, whole: u64) -> Option<f64> {
    (whole > 0).then(|| tidy(100. * number(part) / number(whole)))
}

/// How hard the computer works, read at once and without measuring.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Strain {
    /// Programs that want the processor, for each of its threads. 1 is full.
    pub load: f64,
    pub free_gb: f64,
    pub total_gb: f64,
}

impl Strain {
    #[must_use]
    pub fn heavy(&self) -> bool {
        self.load > 0.8 || (self.total_gb > 0. && self.free_gb < self.total_gb / 10.)
    }
}

/// None where the system does not say.
#[must_use]
pub fn strain() -> Option<Strain> {
    #[cfg(target_os = "linux")]
    return read::strain();
    #[cfg(not(target_os = "linux"))]
    None
}
