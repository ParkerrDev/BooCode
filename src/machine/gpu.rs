//! Graphics chips. NVIDIA's own tool reports on its cards, and only when they
//! are awake. AMD's driver keeps the numbers in files. Intel's counts the
//! time each program spent, which is read for the programs of this user.
use super::{Gpu, GpuKind, gigabytes, read::text, tidy};
use std::{
    collections::BTreeMap,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};

const FEW: usize = 8;
const MAX_PROGRAMS: usize = 32_768;
const MAX_FILES: usize = 1024;
/// An AMD chip with less memory of its own is part of the processor.
const SHARED: u64 = 4_294_967_296;

struct Card {
    /// Its place on the bus, such as `0000:00:02.0`.
    slot: String,
    driver: String,
    dir: PathBuf,
}

pub(super) struct Cards(Vec<Card>);

/// Nanoseconds of work by card, by program and by part of the chip.
pub(super) type Sample = BTreeMap<(String, String), BTreeMap<String, u64>>;

fn value(path: &Path) -> Option<u64> {
    text(path)?.trim().parse().ok()
}

/// What the maker calls a chip, from the list every distribution ships.
pub(super) fn called(list: &str, vendor: &str, device: &str) -> Option<String> {
    let mut inside = false;
    for line in list.lines().take(60_000) {
        if line.starts_with('#') || line.is_empty() || line.starts_with("\t\t") {
            continue;
        }
        if let Some(rest) = line.strip_prefix('\t') {
            if inside && let Some(name) = rest.strip_prefix(device) {
                return Some(name.trim().to_owned());
            }
        } else if inside {
            return None;
        } else {
            inside = line.starts_with(vendor);
        }
    }
    None
}

/// The marketing name in `AD106M [GeForce RTX 4070 Max-Q]`.
fn plain(name: &str) -> String {
    name.split_once('[')
        .and_then(|(_, rest)| rest.split_once(']'))
        .map_or(name, |(inner, _)| inner)
        .to_owned()
}

fn list() -> String {
    use std::io::Read;
    let mut out = Vec::new();
    for path in ["/usr/share/hwdata/pci.ids", "/usr/share/misc/pci.ids"] {
        if let Ok(file) = std::fs::File::open(path)
            && file.take(8_388_608).read_to_end(&mut out).is_ok()
        {
            break;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The numbers of one open graphics file: which card and program, and how
/// long each part of the chip worked for it.
pub(super) fn client(info: &str) -> Option<((String, String), BTreeMap<String, u64>)> {
    let field = |name: &str| {
        info.lines()
            .find_map(|l| l.strip_prefix(name)?.strip_prefix(':'))
            .map(str::trim)
    };
    let key = (
        field("drm-pdev")?.to_owned(),
        field("drm-client-id")?.to_owned(),
    );
    let mut parts = BTreeMap::new();
    for line in info.lines().take(128) {
        let Some((name, spent)) = line
            .strip_prefix("drm-engine-")
            .and_then(|l| l.split_once(':'))
        else {
            continue;
        };
        let Some(spent) = spent.trim().strip_suffix(" ns") else {
            continue;
        };
        let several = field(&format!("drm-engine-capacity-{name}"))
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(1);
        let spent = spent.parse::<u64>().unwrap_or(0);
        parts.insert(name.to_owned(), spent.checked_div(several).unwrap_or(spent));
    }
    Some((key, parts))
}

/// The busiest part of a card between two samples, in percent.
pub(super) fn share(slot: &str, before: &Sample, after: &Sample, time: Duration) -> Option<f64> {
    let mut parts: BTreeMap<&str, u64> = BTreeMap::new();
    for (key, now) in after.iter().filter(|((card, _), _)| card == slot) {
        for (part, spent) in now {
            let earlier = before.get(key).and_then(|p| p.get(part)).unwrap_or(spent);
            let sum = parts.entry(part).or_default();
            *sum = sum.saturating_add(spent.saturating_sub(*earlier));
        }
    }
    let most = Duration::from_nanos(*parts.values().max()?);
    Some(tidy(
        (100. * most.as_secs_f64() / time.as_secs_f64().max(0.001)).min(100.),
    ))
}

/// One line of `nvidia-smi`: name, use, memory, temperature and power.
pub(super) fn nvidia(line: &str) -> Option<Gpu> {
    let mut parts = line.split(',').map(str::trim);
    let name = parts.next()?.to_owned();
    let mut next = || parts.next()?.parse::<f64>().ok();
    let used_percent = next();
    let memory = |v: Option<f64>| v.map(|v| tidy(v * 1.048_576 / 1000.));
    Some(Gpu {
        name,
        kind: GpuKind::Discrete,
        asleep: false,
        used_percent,
        memory_used_gb: memory(next()),
        memory_total_gb: memory(next()),
        celsius: next(),
        watts: next().map(tidy),
    })
}

fn ask_nvidia(slot: &str) -> Option<Gpu> {
    let out = Command::new("timeout")
        .args(["4", "nvidia-smi", "-i", slot])
        .args([
            "--query-gpu=name,utilization.gpu,memory.used,memory.total,temperature.gpu,power.draw",
            "--format=csv,noheader,nounits",
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    nvidia(String::from_utf8_lossy(&out.stdout).lines().next()?)
}

impl Card {
    fn at(dir: &Path) -> Option<Self> {
        let dir = dir.join("device").canonicalize().ok()?;
        let driver = dir.join("driver").canonicalize().ok()?;
        Some(Self {
            slot: dir.file_name()?.to_str()?.to_owned(),
            driver: driver.file_name()?.to_str()?.to_owned(),
            dir,
        })
    }

    fn name(&self, list: &str) -> String {
        let id = |file: &str| {
            text(&self.dir.join(file))
                .map_or_default(|v| v.trim().trim_start_matches("0x").to_owned())
        };
        called(list, &id("vendor"), &id("device"))
            .map_or_else(|| format!("Graphics ({})", self.driver), |n| plain(&n))
    }

    fn kind(&self) -> GpuKind {
        let own = value(&self.dir.join("mem_info_vram_total"));
        let part = match self.driver.as_str() {
            "i915" | "xe" => self.slot.starts_with("0000:00:"),
            "amdgpu" => own.is_none_or(|bytes| bytes <= SHARED),
            _ => false,
        };
        if part {
            GpuKind::Integrated
        } else {
            GpuKind::Discrete
        }
    }

    /// AMD's driver keeps its sensors in a folder of the card.
    fn sensor(&self, name: &str, unit: f64) -> Option<f64> {
        let mut dirs = std::fs::read_dir(self.dir.join("hwmon")).ok()?.take(4);
        dirs.find_map(|dir| {
            let raw: f64 = text(&dir.ok()?.path().join(name))?.trim().parse().ok()?;
            Some(tidy(raw / unit))
        })
    }

    fn report(&self, names: &str, used: Option<f64>) -> Gpu {
        let state = text(&self.dir.join("power/runtime_status")).unwrap_or_default();
        let asleep = state.trim() == "suspended";
        if self.driver == "nvidia"
            && !asleep
            && let Some(gpu) = ask_nvidia(&self.slot)
        {
            return gpu;
        }
        let mut gpu = Gpu {
            name: self.name(names),
            kind: self.kind(),
            asleep,
            used_percent: None,
            memory_used_gb: None,
            memory_total_gb: None,
            celsius: None,
            watts: None,
        };
        if !asleep {
            let own = |file: &str| value(&self.dir.join(file));
            let busy = own("gpu_busy_percent").and_then(|v| u32::try_from(v).ok());
            gpu.used_percent = busy.map(f64::from).or(used);
            gpu.memory_used_gb = own("mem_info_vram_used").map(gigabytes);
            gpu.memory_total_gb = own("mem_info_vram_total").map(gigabytes);
            gpu.celsius = self.sensor("temp1_input", 1000.);
            gpu.watts = self.sensor("power1_average", 1e6);
        }
        gpu
    }
}

impl Cards {
    pub(super) fn find() -> Self {
        let mut cards: Vec<Card> = std::fs::read_dir("/sys/class/drm")
            .into_iter()
            .flatten()
            .take(256)
            .filter_map(|entry| {
                let entry = entry.ok()?;
                let name = entry.file_name();
                let number = name.to_str()?.strip_prefix("card")?;
                number.parse::<u16>().ok()?;
                Card::at(&entry.path())
            })
            .take(FEW)
            .collect();
        cards.sort_by(|a, b| a.slot.cmp(&b.slot));
        Self(cards)
    }

    /// Only for chips whose driver counts by program. The files of other
    /// users cannot be read, so their share is missing.
    pub(super) fn sample(&self) -> Sample {
        let mut out = Sample::new();
        if !self.0.iter().any(|c| matches!(&*c.driver, "i915" | "xe")) {
            return out;
        }
        let me = rustix::process::getuid().as_raw();
        for entry in std::fs::read_dir("/proc")
            .into_iter()
            .flatten()
            .take(MAX_PROGRAMS)
        {
            let Ok(entry) = entry else { continue };
            let dir = entry.path();
            if !dir.metadata().is_ok_and(|m| m.uid() == me) {
                continue;
            }
            let files = std::fs::read_dir(dir.join("fd")).into_iter().flatten();
            for file in files.take(MAX_FILES).flatten() {
                let open = std::fs::read_link(file.path());
                if !open.is_ok_and(|p| p.starts_with("/dev/dri")) {
                    continue;
                }
                let info = text(&dir.join("fdinfo").join(file.file_name()));
                if let Some((key, parts)) = info.as_deref().and_then(client) {
                    out.insert(key, parts);
                }
            }
        }
        out
    }

    pub(super) fn report(&self, before: &Sample, after: &Sample, time: Duration) -> Vec<Gpu> {
        let names = list();
        self.0
            .iter()
            .map(|card| card.report(&names, share(&card.slot, before, after, time)))
            .collect()
    }
}
