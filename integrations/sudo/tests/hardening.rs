//! Process hardening, checked against the kernel.
//!
//! These change the whole process, so they have a test program to themselves
//! rather than sharing one with the unit tests.

use boocode_sudo::harden;
use nix::sys::resource::{getrlimit, Resource};

/// The two calls the posture rests on, made for real: afterwards the kernel
/// reports this process as not dumpable and its core limit as zero.
#[cfg(target_os = "linux")]
#[test]
fn hardening_takes_and_the_kernel_says_so() {
    use std::os::unix::fs::MetadataExt as _;

    assert!(harden::is_dumpable(), "a fresh process starts dumpable");

    let gaps = harden::harden_process();
    assert!(gaps.is_empty(), "{gaps:?}");

    assert!(!harden::is_dumpable());
    assert_eq!(getrlimit(Resource::RLIMIT_CORE).unwrap(), (0, 0));

    // What not dumpable buys: the files a same-uid reader would use to get
    // at this process's memory now belong to root.
    let mem = std::fs::metadata(format!("/proc/{}/mem", std::process::id())).unwrap();
    assert_eq!(mem.uid(), 0, "/proc/<pid>/mem is still ours to read");
}

/// On macOS there is no dumpable flag to clear: what is left is the core
/// limit, which the kernel reports as zero afterwards.
#[cfg(not(target_os = "linux"))]
#[test]
fn hardening_takes_and_the_kernel_says_so() {
    let gaps = harden::harden_process();
    assert!(gaps.is_empty(), "{gaps:?}");
    assert_eq!(getrlimit(Resource::RLIMIT_CORE).unwrap(), (0, 0));
}
