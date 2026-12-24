//! Times as the desktop's list writes them.
use std::time::{SystemTime, UNIX_EPOCH};

pub fn unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_secs()).ok())
        .unwrap_or_default()
}

/// What the time of a card says, so it can be said again later.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum When {
    #[default]
    Never,
    /// Since the last word in it, in Unix seconds.
    Last(i64),
    /// A turn that began then.
    Working(i64),
    /// Asleep until then, or until somebody wakes it.
    Wakes(Option<i64>),
}

impl When {
    pub fn words(self, now: i64) -> String {
        match self {
            Self::Never => String::new(),
            Self::Last(at) => age(now, at),
            Self::Working(at) => working(now, at),
            Self::Wakes(at) => wakes(now, at),
        }
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_read_as_in_the_desktop() {
        let now = 1_000_000;
        assert_eq!(age(now, now - 59), "now");
        assert_eq!(age(now, now - 7_300), "2h");
        assert_eq!(working(now, now - 12), "12s");
        assert_eq!(working(now, now - 3_900), "1h 5m");
        assert_eq!(wakes(now, None), "∞");
        assert_eq!(When::Wakes(Some(now + 120)).words(now), "2m");
        assert_eq!(When::Never.words(now), "");
    }
}
