use super::{Cpu, Disk, Machine, Memory, Program, gigabytes, gpu, number, percent, tidy};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    time::{Duration, Instant},
};

/// Long enough for a steady number, short enough to wait for.
const MOMENT: Duration = Duration::from_millis(500);
const MAX_PROGRAMS: usize = 32_768;
const PAGE: u64 = 4096;
/// The kernel counts processor time in hundredths of a second.
const TICKS: f64 = 100.;

pub(super) fn text(path: &Path) -> Option<String> {
    use std::io::Read;
    let mut out = String::new();
    std::fs::File::open(path)
        .ok()?
        .take(262_144)
        .read_to_string(&mut out)
        .ok()?;
    Some(out)
}

/// Busy and total processor time since the computer started.
pub(super) fn busy(stat: &str) -> Option<(u64, u64)> {
    let values: Vec<u64> = stat
        .lines()
        .next()?
        .strip_prefix("cpu ")?
        .split_whitespace()
        .take(8)
        .filter_map(|v| v.parse().ok())
        .collect();
    let total = values.iter().fold(0u64, |sum, v| sum.saturating_add(*v));
    let idle = values.get(3)?.saturating_add(*values.get(4)?);
    Some((total.saturating_sub(idle), total))
}

pub(super) fn memory(info: &str) -> Memory {
    let field = |name: &str| {
        info.lines()
            .find_map(|l| l.strip_prefix(name)?.strip_prefix(':'))
            .and_then(|v| v.split_whitespace().next()?.parse::<u64>().ok())
            .unwrap_or(0)
            .saturating_mul(1024)
    };
    let (total, available) = (field("MemTotal"), field("MemAvailable"));
    let (swap, free) = (field("SwapTotal"), field("SwapFree"));
    Memory {
        total_gb: gigabytes(total),
        used_gb: gigabytes(total.saturating_sub(available)),
        available_gb: gigabytes(available),
        swap_total_gb: gigabytes(swap),
        swap_used_gb: gigabytes(swap.saturating_sub(free)),
    }
}

/// A program's name, processor time and pages of memory from its `stat` line.
pub(super) fn program(stat: &str) -> Option<(String, u64, u64)> {
    let (head, tail) = stat.rsplit_once(')')?;
    let name = head.split_once('(')?.1.to_owned();
    let fields: Vec<&str> = tail.split_whitespace().take(22).collect();
    let value = |at: usize| fields.get(at)?.parse::<u64>().ok();
    let spent = value(11)?.saturating_add(value(12)?);
    Some((name, spent, value(21)?))
}

fn programs() -> BTreeMap<i32, (String, u64, u64)> {
    std::fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .take(MAX_PROGRAMS)
        .filter_map(|entry| {
            let pid: i32 = entry.ok()?.file_name().to_str()?.parse().ok()?;
            Some((
                pid,
                program(&text(Path::new(&format!("/proc/{pid}/stat")))?)?,
            ))
        })
        .collect()
}

/// The busiest programs, then those that hold the most memory.
fn busiest(
    before: &BTreeMap<i32, (String, u64, u64)>,
    after: BTreeMap<i32, (String, u64, u64)>,
    seconds: f64,
    most: usize,
) -> Vec<Program> {
    let mut all: Vec<Program> = after
        .into_iter()
        .map(|(pid, (name, spent, pages))| {
            let earlier = before.get(&pid).map_or(spent, |(_, spent, _)| *spent);
            let used = number(spent.saturating_sub(earlier)) / TICKS / seconds.max(0.001);
            Program {
                pid,
                name,
                cpu_percent: tidy(100. * used),
                memory_gb: gigabytes(pages.saturating_mul(PAGE)),
            }
        })
        .collect();
    all.sort_by(|a, b| b.cpu_percent.total_cmp(&a.cpu_percent));
    let mut out: Vec<Program> = all
        .iter()
        .take(most)
        .filter(|p| p.cpu_percent > 0.)
        .cloned()
        .collect();
    let listed: BTreeSet<i32> = out.iter().map(|p| p.pid).collect();
    all.sort_by(|a, b| b.memory_gb.total_cmp(&a.memory_gb));
    out.extend(
        all.into_iter()
            .take(most)
            .filter(|p| !listed.contains(&p.pid) && p.memory_gb > 0.),
    );
    out
}

fn celsius() -> Option<f64> {
    for entry in std::fs::read_dir("/sys/class/hwmon").ok()?.take(64) {
        let dir = entry.ok()?.path();
        let name = text(&dir.join("name")).unwrap_or_default();
        if matches!(name.trim(), "coretemp" | "k10temp" | "zenpower") {
            let value: f64 = text(&dir.join("temp1_input"))?.trim().parse().ok()?;
            return Some(tidy(value / 1000.));
        }
    }
    None
}

fn cpu(before: Option<(u64, u64)>, after: Option<(u64, u64)>) -> Cpu {
    let info = text(Path::new("/proc/cpuinfo")).unwrap_or_default();
    let name = info
        .lines()
        .find_map(|l| l.strip_prefix("model name")?.split_once(':'))
        .map_or_else(|| "Processor".into(), |(_, name)| name.trim().to_owned());
    let used = before
        .zip(after)
        .and_then(|(a, b)| percent(b.0.saturating_sub(a.0), b.1.saturating_sub(a.1)));
    Cpu {
        name,
        threads: std::thread::available_parallelism().map_or(1, usize::from),
        used_percent: used,
        load: text(Path::new("/proc/loadavg"))
            .unwrap_or_default()
            .split_whitespace()
            .take(3)
            .filter_map(|v| v.parse().ok())
            .collect(),
        celsius: celsius(),
    }
}

/// Real disks, each once, at the first place it is mounted.
pub(super) fn mounts(table: &str) -> Vec<String> {
    let mut seen = BTreeSet::new();
    table
        .lines()
        .take(1024)
        .filter_map(|line| {
            let mut parts = line.split(' ');
            let (device, place) = (parts.next()?, parts.next()?);
            let real = device.starts_with("/dev/") && !device.starts_with("/dev/loop");
            (real && seen.insert(device.to_owned())).then(|| place.replace("\\040", " "))
        })
        .take(32)
        .collect()
}

fn disk(place: String) -> Option<Disk> {
    let stat = rustix::fs::statvfs(place.as_str()).ok()?;
    let size = |blocks: u64| blocks.saturating_mul(stat.f_frsize);
    let (total, free) = (size(stat.f_blocks), size(stat.f_bavail));
    let used = total.saturating_sub(size(stat.f_bfree));
    Some(Disk {
        mounted_at: place,
        total_gb: gigabytes(total),
        free_gb: gigabytes(free),
        used_percent: percent(used, used.saturating_add(free))?,
    })
}

pub(super) fn machine(most: usize) -> Machine {
    let stat = || busy(&text(Path::new("/proc/stat"))?);
    let cards = gpu::Cards::find();
    let started = Instant::now();
    let before = (stat(), programs(), cards.sample());
    std::thread::sleep(MOMENT);
    let after = (stat(), programs(), cards.sample());
    let elapsed = started.elapsed();
    Machine {
        uptime_seconds: text(Path::new("/proc/uptime"))
            .and_then(|t| t.split('.').next()?.parse().ok())
            .unwrap_or(0),
        cpu: cpu(before.0, after.0),
        memory: memory(&text(Path::new("/proc/meminfo")).unwrap_or_default()),
        gpus: cards.report(&before.2, &after.2, elapsed),
        disks: mounts(&text(Path::new("/proc/self/mounts")).unwrap_or_default())
            .into_iter()
            .filter_map(disk)
            .collect(),
        programs: busiest(&before.1, after.1, elapsed.as_secs_f64(), most.min(50)),
    }
}

pub(super) fn strain() -> Option<super::Strain> {
    let load: f64 = text(Path::new("/proc/loadavg"))?
        .split_whitespace()
        .next()?
        .parse()
        .ok()?;
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    let memory = memory(&text(Path::new("/proc/meminfo"))?);
    Some(super::Strain {
        load: tidy(load / number(u64::try_from(threads).unwrap_or(1)) * 10.) / 10.,
        free_gb: memory.available_gb,
        total_gb: memory.total_gb,
    })
}
