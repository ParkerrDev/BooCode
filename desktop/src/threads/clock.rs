//! Times as T3 Code's sidebar writes them.
use std::time::{SystemTime, UNIX_EPOCH};

pub fn unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_secs()).ok())
        .unwrap_or_default()
}

fn whole(seconds: i64, unit: i64) -> i64 {
    seconds.checked_div(unit).unwrap_or_default()
}

/// "now", "5m", "3h" or "2d" since a moment.
pub fn age(now: i64, at: i64) -> String {
    match now.saturating_sub(at) {
        ..60 => "now".into(),
        s @ 60..3_600 => format!("{}m", whole(s, 60)),
        s @ 3_600..86_400 => format!("{}h", whole(s, 3_600)),
        s => format!("{}d", whole(s, 86_400)),
    }
}

/// "12s", "4m" or "1h 5m" of work so far.
pub fn working(now: i64, started: i64) -> String {
    let seconds = now.saturating_sub(started).max(0);
    let minutes = whole(seconds, 60);
    match minutes {
        0 => format!("{seconds}s"),
        1..60 => format!("{minutes}m"),
        _ => format!(
            "{}h {}m",
            whole(minutes, 60),
            minutes.checked_rem(60).unwrap_or_default()
        ),
    }
}

/// How long until a snoozed thread wakes. "∞" sleeps until woken by hand.
pub fn wakes(now: i64, wake: Option<i64>) -> String {
    let Some(at) = wake else { return "∞".into() };
    let minutes = whole(at, 60).saturating_sub(whole(now, 60)).max(1);
    let up = |unit: i64| whole(minutes.saturating_add(unit).saturating_sub(1), unit);
    match minutes {
        ..60 => format!("{minutes}m"),
        60..1_440 => format!("{}h", up(60)),
        _ => format!("{}d", up(1_440)),
    }
}

/// "3:42 PM", with the date in front unless it is today, in the chosen format.
pub fn stamp(now: i64, at: i64, offset: i64) -> String {
    written(crate::clock::full(), now, at, offset)
}

fn written(full: bool, now: i64, at: i64, offset: i64) -> String {
    let local = at.saturating_add(offset);
    let day = local.div_euclid(86_400);
    let today = now.saturating_add(offset).div_euclid(86_400);
    let minutes = whole(local.rem_euclid(86_400), 60);
    let (hour, minute) = (whole(minutes, 60), minutes.rem_euclid(60));
    let part = |n: i64| u8::try_from(n).unwrap_or_default();
    let clock = crate::clock::write(full, part(hour), part(minute), None);
    if day == today {
        return clock;
    }
    date(day).map_or(clock.clone(), |d| format!("{d}, {clock}"))
}

/// "Today", "Yesterday" or "Dec 21" for a moment.
pub fn day(now: i64, at: i64, offset: i64) -> String {
    let number = |at: i64| at.saturating_add(offset).div_euclid(86_400);
    match number(now).saturating_sub(number(at)) {
        ..=0 => "Today".into(),
        1 => "Yesterday".into(),
        _ => date(number(at)).unwrap_or_default(),
    }
}

/// "Dec 23" for a day number.
fn date(day: i64) -> Option<String> {
    let start = time::Date::from_calendar_date(1970, time::Month::January, 1).ok()?;
    let date = start.checked_add(time::Duration::days(day))?;
    let month = date.month().to_string();
    Some(format!("{} {}", month.get(..3)?, date.day()))
}

#[cfg(test)]
mod tests {
    use super::{age, wakes, working, written};

    // Wednesday 23 December 2026, 14:00 UTC.
    const NOW: i64 = 1_798_034_400;

    #[test]
    fn sidebar_times_read_like_t3() {
        assert_eq!(age(NOW, NOW + 5), "now");
        assert_eq!(age(NOW, NOW - 125), "2m");
        assert_eq!(age(NOW, NOW - 3 * 3_600), "3h");
        assert_eq!(age(NOW, NOW - 50 * 3_600), "2d");
        assert_eq!(working(NOW, NOW - 12), "12s");
        assert_eq!(working(NOW, NOW - 250), "4m");
        assert_eq!(working(NOW, NOW - 3_900), "1h 5m");
        assert_eq!(wakes(NOW, None), "∞");
        assert_eq!(wakes(NOW, Some(NOW + 3_600)), "1h");
        assert_eq!(wakes(NOW, Some(NOW + 3 * 86_400)), "3d");
    }

    #[test]
    fn message_times_use_the_local_clock() {
        assert_eq!(written(false, NOW, NOW, 0), "2:00 PM");
        assert_eq!(written(false, NOW, NOW, -5 * 3_600), "9:00 AM");
        assert_eq!(written(false, NOW, NOW - 86_400, 0), "Dec 22, 2:00 PM");
    }
}
