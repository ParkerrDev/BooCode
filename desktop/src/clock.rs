//! Clock times in the format chosen in Settings, General.
use crate::settings::Hours;
use std::sync::atomic::{AtomicI64, AtomicU8, Ordering};

static CHOICE: AtomicU8 = AtomicU8::new(0);
/// Whether the desktop's language writes a 24-hour clock.
static SYSTEM: AtomicU8 = AtomicU8::new(1);

/// Seconds between this computer's clock and UTC.
static OFFSET: AtomicI64 = AtomicI64::new(0);

pub fn choose(hours: Hours) {
    let value = match hours {
        Hours::System => 0,
        Hours::Twelve => 1,
        Hours::TwentyFour => 2,
    };
    CHOICE.store(value, Ordering::Relaxed);
}

/// Remember what the desktop reports. The view reads it on every frame.
pub fn follow(full: bool) {
    SYSTEM.store(u8::from(full), Ordering::Relaxed);
}

/// Remember this computer's zone. The store reads it with the sidebar.
pub fn place(offset: i64) {
    OFFSET.store(offset, Ordering::Relaxed);
}

/// A moment on this computer's clock, with the date unless it is today.
pub fn moment(at: i64) -> String {
    let now = crate::threads::clock::unix();
    crate::threads::clock::stamp(now, at, OFFSET.load(Ordering::Relaxed))
}

pub fn offset() -> i64 {
    OFFSET.load(Ordering::Relaxed)
}

/// A whole hour, as "3 PM" or "15:00".
pub fn hour(hour: u8) -> String {
    let long = write(full(), hour, 0, None);
    if full() {
        long
    } else {
        long.replace(":00", "")
    }
}

pub fn full() -> bool {
    match CHOICE.load(Ordering::Relaxed) {
        1 => false,
        2 => true,
        _ => SYSTEM.load(Ordering::Relaxed) != 0,
    }
}

pub fn write(full: bool, hour: u8, minute: u8, second: Option<u8>) -> String {
    let rest = second.map_or_else(|| format!("{minute:02}"), |s| format!("{minute:02}:{s:02}"));
    if full {
        return format!("{hour:02}:{rest}");
    }
    let half = if hour < 12 { "AM" } else { "PM" };
    let hour = match hour % 12 {
        0 => 12,
        other => other,
    };
    format!("{hour}:{rest} {half}")
}

/// With seconds, for records where order within a minute matters.
pub fn exact(hour: u8, minute: u8, second: u8) -> String {
    write(full(), hour, minute, Some(second))
}

#[cfg(test)]
mod tests {
    use super::write;

    #[test]
    fn noon_and_midnight_read_correctly_in_both_formats() {
        assert_eq!(write(true, 0, 5, None), "00:05");
        assert_eq!(write(false, 0, 5, None), "12:05 AM");
        assert_eq!(write(false, 12, 0, None), "12:00 PM");
        assert_eq!(write(false, 23, 59, Some(7)), "11:59:07 PM");
    }
}
