//! T3 Code's snooze choices in this computer's own time.
const HOUR: i64 = 3600;
const DAY: i64 = 24 * HOUR;

/// One choice in the snooze menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wake {
    pub label: &'static str,
    /// Unix seconds, or `None` for a thread that sleeps until woken by hand.
    pub at: Option<i64>,
}

/// The local weekday of a Unix day number, with Monday as 0.
fn weekday(day: i64) -> i64 {
    // 1 January 1970 was a Thursday.
    day.saturating_add(3).rem_euclid(7)
}

impl Wake {
    /// The menu at a moment: soonest first, one row per minute, times that have
    /// passed left out.
    #[must_use]
    pub fn choices(now: i64, offset: i64) -> Vec<Self> {
        let local = now.saturating_add(offset);
        let today = local.div_euclid(DAY);
        let clock = |day: i64, hour: i64| {
            day.saturating_mul(DAY)
                .saturating_add(hour.saturating_mul(HOUR))
                .saturating_sub(offset)
        };
        let monday = 7_i64.saturating_sub(weekday(today));
        let mut rows = vec![
            ("In 1 hour", now.saturating_add(HOUR)),
            ("In 3 hours", now.saturating_add(3 * HOUR)),
            ("This evening", clock(today, 18)),
            ("Tomorrow", clock(today.saturating_add(1), 9)),
        ];
        if monday > 1 {
            rows.push(("Next week", clock(today.saturating_add(monday), 9)));
        }
        rows.retain(|(_, at)| *at > now);
        rows.sort_by_key(|(_, at)| at.div_euclid(60));
        rows.dedup_by_key(|(_, at)| at.div_euclid(60));
        rows.into_iter()
            .map(|(label, at)| Self {
                label,
                at: Some(at),
            })
            .chain([Self {
                label: "Indefinitely",
                at: None,
            }])
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::{Wake, weekday};

    // Wednesday 23 December 2026, 14:00 UTC.
    const NOW: i64 = 1_798_034_400;

    #[test]
    fn choices_follow_the_local_clock() {
        assert_eq!(weekday(NOW / 86_400), 2);
        let rows = Wake::choices(NOW, 0);
        let labels: Vec<_> = rows.iter().map(|w| w.label).collect();
        assert_eq!(
            labels,
            [
                "In 1 hour",
                "In 3 hours",
                "This evening",
                "Tomorrow",
                "Next week",
                "Indefinitely"
            ]
        );
        // Four hours later in the evening of a zone two hours ahead.
        let late = Wake::choices(NOW + 4 * 3600, 2 * 3600);
        assert!(late.iter().all(|w| w.label != "This evening"));
        let tomorrow = late.iter().find(|w| w.label == "Tomorrow");
        assert_eq!(tomorrow.and_then(|w| w.at), Some(NOW + 17 * 3600));
    }

    #[test]
    fn a_wake_in_the_same_minute_is_offered_once() {
        // 17:00, so "In 1 hour" and "This evening" are the same moment.
        let rows = Wake::choices(NOW + 3 * 3600, 0);
        assert!(rows.iter().all(|w| w.label != "This evening"));
        // On a Sunday, Monday is already "Tomorrow".
        let sunday = Wake::choices(NOW + 4 * 86_400, 0);
        assert!(sunday.iter().all(|w| w.label != "Next week"));
    }
}
