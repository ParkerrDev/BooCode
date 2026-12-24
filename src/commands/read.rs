use super::{Command, Signal, TAG};
use crate::{Result, machine, rpc::invalid};
use rustix::process::{Pid, kill_process};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Read,
    path::Path,
    time::Duration,
};

const MOST: usize = 32_768;
/// The kernel counts in hundredths of a second.
const TICKS: u64 = 100;
/// Programs an agent runs its commands through.
const SHELLS: [&str; 10] = [
    "bash",
    "sh",
    "zsh",
    "dash",
    "fish",
    "imp",
    "codex-linux-san",
    "bwrap",
    "nu",
    "ksh",
];
/// Programs that only start another one.
const WRAPPERS: [&str; 9] = [
    "env",
    "timeout",
    "nice",
    "ionice",
    "flock",
    "stdbuf",
    "systemd-run",
    "setsid",
    "xargs",
];

#[derive(Clone, Debug)]
struct Process {
    parent: i32,
    name: String,
    paused: bool,
    spent: u64,
    began: u64,
    pages: u64,
    thread: i64,
}

fn read(path: &str, most: u64) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(most)
        .read_to_end(&mut out)
        .ok()?;
    Some(out)
}

/// The thread a process works for, from its environment.
fn thread(pid: i32, home: &str) -> Option<i64> {
    let all = read(&format!("/proc/{pid}/environ"), 1_048_576)?;
    let tag = all.split(|b| *b == 0).find_map(|v| {
        std::str::from_utf8(v)
            .ok()?
            .strip_prefix(TAG)?
            .strip_prefix('=')
    })?;
    tag.strip_prefix(home)?.strip_prefix('/')?.parse().ok()
}

fn process(pid: i32, home: &str) -> Option<Process> {
    let thread = thread(pid, home)?;
    let stat = String::from_utf8(read(&format!("/proc/{pid}/stat"), 8192)?).ok()?;
    let (head, tail) = stat.rsplit_once(')')?;
    let fields: Vec<&str> = tail.split_whitespace().take(22).collect();
    let value = |at: usize| fields.get(at)?.parse::<u64>().ok();
    // A zombie takes nothing and cannot be stopped.
    let state = *fields.first()?;
    (state != "Z").then_some(Process {
        parent: fields.get(1)?.parse().ok()?,
        name: head.split_once('(')?.1.to_owned(),
        paused: state == "T",
        spent: value(11)?.saturating_add(value(12)?),
        began: value(19)?,
        pages: value(21)?,
        thread,
    })
}

type All = BTreeMap<i32, Process>;

fn processes(home: &Path) -> All {
    let Some(home) = home.to_str() else {
        return All::new();
    };
    std::fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .take(MOST)
        .filter_map(|entry| {
            let pid: i32 = entry.ok()?.file_name().to_str()?.parse().ok()?;
            Some((pid, process(pid, home)?))
        })
        .collect()
}

/// A process and all it started.
fn family(all: &All, root: i32) -> Vec<i32> {
    let mut found = vec![root];
    let mut at = 0_usize;
    while let Some(parent) = found.get(at).copied().filter(|_| at < MOST) {
        found.extend(
            all.iter()
                .filter(|(_, p)| p.parent == parent)
                .map(|(pid, _)| *pid),
        );
        at = at.saturating_add(1);
    }
    found
}

/// Whether the app itself started this process.
fn ours(pid: i32) -> bool {
    std::fs::read_link(format!("/proc/{pid}/exe"))
        .ok()
        .and_then(|p| Some(p.file_name()?.to_str()?.starts_with("omarchycode")))
        .unwrap_or(false)
}

/// The first process of each command: what an agent started through a shell,
/// and what outlived its agent.
fn roots(all: &All) -> Vec<i32> {
    let top = |pid: &i32| all.get(pid).is_some_and(|p| !all.contains_key(&p.parent));
    let agents: BTreeSet<i32> = all
        .iter()
        .filter(|(pid, p)| top(pid) && ours(p.parent))
        .map(|(pid, _)| *pid)
        .collect();
    let shell = |p: &Process| SHELLS.contains(&p.name.as_str());
    let mut found: Vec<i32> = all.keys().copied().filter(top).collect();
    found.retain(|pid| !agents.contains(pid));
    for (pid, p) in all {
        // Between the agent and its command stand only programs of its own.
        let direct = |of: i32| {
            let mut at = of;
            for _ in 0..8 {
                match all.get(&at) {
                    _ if agents.contains(&at) => return true,
                    Some(p) if !shell(p) => at = p.parent,
                    _ => return false,
                }
            }
            false
        };
        if shell(p) && direct(p.parent) {
            found.push(*pid);
        }
    }
    found
}

fn plain(word: &str) -> bool {
    word.len() <= 24
        && word.starts_with(|c: char| c.is_ascii_lowercase())
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '_' | '-'))
}

/// The program's name and what it was told to do, when that is one plain word.
fn called(pid: i32, name: &str) -> String {
    let line = read(&format!("/proc/{pid}/cmdline"), 4096).unwrap_or_default();
    let words: Vec<String> = line
        .split(|b| *b == 0)
        .take(3)
        .map(|w| String::from_utf8_lossy(w).into_owned())
        .collect();
    let file = |word: &str| {
        let name = Path::new(word).file_name()?.to_str()?;
        (!name.contains(char::is_whitespace) && name.len() <= 40).then(|| name.to_owned())
    };
    let own = words
        .first()
        .and_then(|w| file(w))
        .unwrap_or_else(|| name.to_owned());
    let Some(next) = words.get(1).filter(|w| !w.is_empty()) else {
        return own;
    };
    let script = matches!(
        own.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.'),
        "python" | "node" | "bun" | "deno" | "ruby" | "perl"
    );
    if script && next.contains(['/', '.']) && !next.starts_with('-') {
        return file(next).unwrap_or(own);
    }
    if plain(next) {
        format!("{own} {next}")
    } else {
        own
    }
}

fn named(all: &All, family: &[i32]) -> String {
    let real = family.iter().find_map(|pid| {
        let p = all.get(pid)?;
        let through = SHELLS.contains(&p.name.as_str()) || WRAPPERS.contains(&p.name.as_str());
        (!through).then(|| called(*pid, &p.name))
    });
    real.or_else(|| Some(all.get(family.first()?)?.name.clone()))
        .unwrap_or_default()
}

fn uptime() -> u64 {
    read("/proc/uptime", 64)
        .and_then(|t| String::from_utf8(t).ok()?.split('.').next()?.parse().ok())
        .unwrap_or(0)
}

pub(super) fn commands(home: &Path, running: &BTreeSet<i64>, moment: Duration) -> Vec<Command> {
    let before = if moment.is_zero() {
        All::new()
    } else {
        let before = processes(home);
        std::thread::sleep(moment);
        before
    };
    let all = processes(home);
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    let span = moment.as_secs_f64() * machine::number(TICKS);
    let whole = span * machine::number(u64::try_from(threads).unwrap_or(1));
    let up = uptime();
    let mut found: Vec<Command> = roots(&all)
        .into_iter()
        .filter_map(|root| {
            let first = all.get(&root)?;
            let family = family(&all, root);
            let members = || family.iter().filter_map(|pid| Some((pid, all.get(pid)?)));
            let used = members().fold(0_u64, |sum, (pid, p)| {
                let earlier = before
                    .get(pid)
                    .filter(|b| b.began == p.began)
                    .map_or(if moment.is_zero() { p.spent } else { 0 }, |b| b.spent);
                sum.saturating_add(p.spent.saturating_sub(earlier))
            });
            let pages = members().fold(0_u64, |sum, (_, p)| sum.saturating_add(p.pages));
            Some(Command {
                thread: first.thread,
                id: (root, first.began),
                name: named(&all, &family),
                seconds: up.saturating_sub(first.began / TICKS),
                cpu_percent: machine::tidy(100. * machine::number(used) / whole.max(1.)),
                memory_gb: machine::gigabytes(pages.saturating_mul(4096)),
                processes: family.len(),
                paused: first.paused,
                left_behind: !running.contains(&first.thread),
            })
        })
        .collect();
    found.sort_by(|a, b| {
        b.cpu_percent
            .total_cmp(&a.cpu_percent)
            .then(b.memory_gb.total_cmp(&a.memory_gb))
    });
    found
}

/// Whether anything still works for this thread.
pub(crate) fn alive(home: &Path, thread: i64) -> bool {
    processes(home).values().any(|p| p.thread == thread)
}

fn send(all: &All, family: &[i32], signal: rustix::process::Signal) {
    for pid in family {
        let same = |p: &Process| process_start(*pid).is_some_and(|began| began == p.began);
        if all.get(pid).is_some_and(same)
            && let Some(pid) = Pid::from_raw(*pid)
        {
            // It may have ended by itself in between.
            let _gone = kill_process(pid, signal);
        }
    }
}

fn process_start(pid: i32) -> Option<u64> {
    let stat = String::from_utf8(read(&format!("/proc/{pid}/stat"), 8192)?).ok()?;
    let (_, tail) = stat.rsplit_once(')')?;
    tail.split_whitespace().nth(19)?.parse().ok()
}

pub(super) fn signal(home: &Path, id: (i32, u64), signal: Signal) -> Result<()> {
    use rustix::process::Signal as Sent;
    let all = processes(home);
    let ended = || invalid("That command already ended");
    if all.get(&id.0).is_none_or(|p| p.began != id.1) || !roots(&all).contains(&id.0) {
        return Err(ended());
    }
    let group = family(&all, id.0);
    match signal {
        Signal::Pause => send(&all, &group, Sent::STOP),
        Signal::Resume => send(&all, &group, Sent::CONT),
        Signal::Stop => {
            send(&all, &group, Sent::TERM);
            // One that is paused hears it only once it goes on.
            send(&all, &group, Sent::CONT);
            for _ in 0..20 {
                std::thread::sleep(Duration::from_millis(100));
                if process_start(id.0) != Some(id.1) {
                    break;
                }
            }
            send(&all, &group, Sent::KILL);
        }
    }
    Ok(())
}
