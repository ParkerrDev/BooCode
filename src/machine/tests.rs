use super::{
    GpuKind,
    gpu::{called, client, nvidia, share},
    read::{busy, memory, mounts, program},
};
use std::{collections::BTreeMap, time::Duration};

#[test]
fn the_kernels_tables_are_read_as_people_say_them() {
    assert_eq!(busy("cpu  10 0 5 80 5 0 0 0 9 9\ncpu0 1"), Some((15, 100)));
    let m = memory("MemTotal: 64000000 kB\nMemFree: 1 kB\nMemAvailable: 48000000 kB\n");
    assert!((m.total_gb - 65.5).abs() < 0.01 && (m.used_gb - 16.4).abs() < 0.01);
    let line = "7 (a (b) c) S 1 1 1 0 -1 0 0 0 0 0 30 12 0 0 20 0 1 0 5 900 250 1";
    assert_eq!(program(line), Some(("a (b) c".into(), 42, 250)));
    let table = "/dev/a / ext4 rw 0 0\n/dev/a /home ext4 rw 0 0\nproc /proc proc rw 0 0\n\
                 /dev/loop1 /snap x rw 0 0\n/dev/b /my\\040disk ext4 rw 0 0";
    assert_eq!(mounts(table), ["/", "/my disk"]);
}

#[test]
fn a_shared_chip_reports_its_busiest_part() {
    let info = |spent: u64| {
        format!(
            "pos:\t0\ndrm-driver:\ti915\ndrm-client-id:\t14\ndrm-pdev:\t0000:00:02.0\n\
             drm-engine-render:\t{spent} ns\ndrm-engine-video:\t{spent} ns\n\
             drm-engine-capacity-video:\t2\n"
        )
    };
    let sample = |spent| client(&info(spent)).into_iter().collect::<BTreeMap<_, _>>();
    let (before, after) = (sample(0), sample(250_000_000));
    let time = Duration::from_secs(1);
    assert_eq!(share("0000:00:02.0", &before, &after, time), Some(25.));
    assert_eq!(share("0000:01:00.0", &before, &after, time), None);
    assert_eq!(client("pos:\t0\n"), None);
}

#[test]
fn chips_are_called_what_people_call_them() {
    let list =
        "# list\n8086  Intel\n\t0001  Old\n10de  NVIDIA\n\t28e0  AD107M [GeForce X]\n\t\t1 2  Y\n";
    assert_eq!(
        called(list, "10de", "28e0").as_deref(),
        Some("AD107M [GeForce X]")
    );
    assert_eq!(called(list, "8086", "28e0"), None);
    let card = nvidia("GeForce X, 42, 1024, 8192, 51, 33.46");
    assert!(card.is_some_and(|c| {
        c.kind == GpuKind::Discrete
            && c.used_percent == Some(42.)
            && c.memory_used_gb == Some(1.1)
            && c.watts == Some(33.5)
    }));
}

#[test]
fn this_computer_can_be_read() -> crate::Result<()> {
    let m = super::machine(5)?;
    assert!(m.memory.total_gb > 0. && m.cpu.threads > 0 && m.uptime_seconds > 0);
    assert!(!m.programs.is_empty() && m.programs.len() <= 10);
    Ok(())
}
