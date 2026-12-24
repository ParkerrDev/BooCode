use super::*;
use crate::ladder::Strategy;

const NOW: i64 = 1_800_000_000;
const DAY: i64 = 86_400;

fn weekly(left: f64, days: i64) -> Window {
    Window {
        label: "Weekly".into(),
        left,
        resets_at: NOW.checked_add(days.saturating_mul(DAY)),
        minutes: Some(10_080),
    }
}

fn account(name: &str, score: Option<f64>, windows: Vec<Window>) -> Candidate {
    Candidate {
        account: name.into(),
        pool: name.into(),
        model: Some(format!("{name}-model")),
        effort: None,
        label: name.into(),
        same_model: false,
        score,
        time: None,
        local: false,
        windows,
        access: Access::Ready,
        limit: None,
    }
}

fn names(order: &Order) -> Vec<&str> {
    order
        .entries
        .iter()
        .map(|e| e.candidate.account.as_str())
        .collect()
}

#[test]
fn more_capable_models_come_first_when_both_have_room() {
    let order = rank(
        vec![
            account("Small", Some(40.), vec![weekly(100., 6)]),
            account("Big", Some(62.), vec![weekly(35., 3)]),
        ],
        None,
        Strategy::Balanced,
        NOW,
    );
    assert_eq!(names(&order), ["Big", "Small"]);
    assert!(order.note.is_none());
    let reason = order.entries.first().map(|e| e.reason.as_str());
    assert_eq!(
        reason,
        Some("Index 62.0. 35% of Weekly left, resets in 3d 0h.")
    );
}

#[test]
fn equally_capable_accounts_sort_by_usage_left_for_the_time_until_reset() {
    // 40% with one day to go outlasts 60% with six days to go.
    let order = rank(
        vec![
            account("Long", Some(60.), vec![weekly(60., 6)]),
            account("Short", Some(58.5), vec![weekly(40., 1)]),
            account("Unread", Some(61.), vec![]),
        ],
        None,
        Strategy::Balanced,
        NOW,
    );
    assert_eq!(names(&order), ["Short", "Unread", "Long"]);
}

#[test]
fn the_threads_own_model_wins_among_equals_only() {
    let mut same = account("Same", Some(59.), vec![weekly(30., 5)]);
    same.same_model = true;
    let near = account("Near", Some(61.), vec![weekly(90., 5)]);
    let order = rank(
        vec![near.clone(), same.clone()],
        None,
        Strategy::Balanced,
        NOW,
    );
    assert_eq!(names(&order), ["Same", "Near"]);
    same.score = Some(50.);
    assert_eq!(
        names(&rank(vec![same, near], None, Strategy::Balanced, NOW)),
        ["Near", "Same"]
    );
}

#[test]
fn capability_groups_do_not_depend_on_the_input_order() {
    // 60, 58 and 56: the last is within reach of the middle but not the top.
    let rows = [
        account("A", Some(60.), vec![weekly(20., 6)]),
        account("B", Some(58.), vec![weekly(60., 6)]),
        account("C", Some(56.), vec![weekly(100., 6)]),
    ];
    for turn in 0..3 {
        let mut turned = rows.to_vec();
        turned.rotate_left(turn);
        assert_eq!(
            names(&rank(turned, None, Strategy::Balanced, NOW)),
            ["B", "A", "C"]
        );
    }
}

#[test]
fn an_account_nearly_out_waits_behind_ones_with_room() {
    let order = rank(
        vec![
            account("Best", Some(65.), vec![weekly(4., 5)]),
            account("Okay", Some(45.), vec![weekly(50., 5)]),
        ],
        None,
        Strategy::Balanced,
        NOW,
    );
    assert_eq!(names(&order), ["Okay", "Best"]);
    assert!(
        order
            .entries
            .last()
            .is_some_and(|e| e.block.is_none() && e.reason.contains("Nearly out"))
    );
    // Unless the window starts over within half an hour.
    let mut soon = weekly(4., 0);
    soon.resets_at = Some(NOW + 600);
    let order = rank(
        vec![
            account("Best", Some(65.), vec![soon]),
            account("Okay", Some(45.), vec![weekly(50., 5)]),
        ],
        None,
        Strategy::Balanced,
        NOW,
    );
    assert_eq!(names(&order), ["Best", "Okay"]);
}

#[test]
fn accounts_that_cannot_run_are_never_picked() {
    let mut out = account("Out", Some(70.), vec![weekly(100., 5)]);
    out.access = Access::SignedOut;
    let mut off = account("Off", Some(70.), vec![]);
    off.access = Access::Disabled;
    let mut refused = account("Refused", Some(70.), vec![weekly(80., 5)]);
    refused.limit = Some(Limit {
        at: NOW - 60,
        until: Some(NOW + 3_600),
    });
    let mut odd = account("Odd", Some(70.), vec![]);
    odd.access = Access::Unchecked;
    let spent = account("Spent", Some(70.), vec![weekly(0., 2), weekly(50., 1)]);
    let fine = account("Fine", Some(30.), vec![weekly(50., 5)]);
    let order = rank(
        vec![out, off, refused, odd, spent, fine],
        None,
        Strategy::Balanced,
        NOW,
    );
    let usable: Vec<_> = order
        .usable("Current")
        .map(|e| e.candidate.account.as_str())
        .collect();
    assert_eq!(usable, ["Fine"]);
    assert_eq!(names(&order).first(), Some(&"Fine"));
    assert_eq!(
        order.get("Refused").map(|e| e.reason.as_str()),
        Some("Out of usage, resets in 1h 0m.")
    );
    assert_eq!(
        order.get("Spent").and_then(|e| e.block),
        Some(Block::Spent(Some(NOW + 2 * DAY)))
    );
    assert_eq!(order.usable("Fine").count(), 0);
}

#[test]
fn a_window_that_started_over_no_longer_counts() {
    let mut old = weekly(0., 0);
    old.resets_at = Some(NOW - 5);
    let back = account("Back", None, vec![old]);
    assert_eq!(back.block(NOW), None);
    assert!(back.reason(None, NOW).contains("Usage unknown"));
}

#[test]
fn without_scores_the_users_account_order_decides_and_the_note_says_so() {
    let order = rank(
        vec![
            account("First", None, vec![weekly(30., 6)]),
            account("Second", None, vec![weekly(3., 6)]),
            account("Third", None, vec![weekly(90., 6)]),
        ],
        None,
        Strategy::Balanced,
        NOW,
    );
    assert_eq!(names(&order), ["First", "Third", "Second"]);
    assert!(
        order
            .note
            .as_deref()
            .is_some_and(|n| n.starts_with("No intelligence scores"))
    );
    let mixed = rank(
        vec![
            account("Unknown", None, vec![weekly(100., 6)]),
            account("Known", Some(20.), vec![weekly(50., 6)]),
        ],
        None,
        Strategy::Balanced,
        NOW,
    );
    assert_eq!(names(&mixed), ["Known", "Unknown"]);
    assert!(mixed.note.is_some());
}

#[test]
fn a_manual_order_is_kept_but_still_skips_what_cannot_run() {
    let mut own = account("Own", None, vec![]);
    own.access = Access::Unchecked;
    let spent = account("Spent", Some(70.), vec![weekly(0., 2)]);
    let rest = account("Rest", Some(60.), vec![weekly(50., 2)]);
    let mine = ["Spent".to_owned(), "Own".to_owned()];
    let order = rank(vec![rest, own, spent], Some(&mine), Strategy::Balanced, NOW);
    assert_eq!(names(&order), ["Spent", "Own", "Rest"]);
    let usable: Vec<_> = order
        .usable("")
        .map(|e| e.candidate.account.as_str())
        .collect();
    assert_eq!(usable, ["Own", "Rest"]);
    assert!(order.note.is_none());
}

#[test]
fn window_names_give_their_length() {
    assert_eq!(window_minutes("Weekly"), Some(10_080));
    assert_eq!(window_minutes("5h"), Some(300));
    assert_eq!(window_minutes("7 days"), Some(10_080));
    assert_eq!(window_minutes("Credits"), None);
    assert_eq!(window_minutes("400d"), None);
    assert_eq!(window_minutes("5é"), None);
}

fn pooled(name: &str, pool: &str, score: f64, left: f64) -> Candidate {
    Candidate {
        pool: pool.into(),
        ..account(name, Some(score), vec![weekly(left, 5)])
    }
}

#[test]
fn a_pool_is_used_up_before_the_next_one() {
    let rows = vec![
        pooled("Work", "codex", 60., 0.),
        pooled("Claude", "claude", 65., 90.),
        pooled("Home", "codex", 60., 40.),
        pooled("Spare", "codex", 60., 70.),
        pooled("Grok", "grok", 50., 90.),
    ];
    let tried = |order: &Order, from: &str| -> Vec<String> {
        let list = order.usable(from).map(|e| e.candidate.account.clone());
        list.collect()
    };
    let order = rank(rows.clone(), None, Strategy::Balanced, NOW);
    assert_eq!(names(&order), ["Claude", "Spare", "Home", "Work", "Grok"]);
    assert_eq!(tried(&order, "Work"), ["Spare", "Home", "Claude", "Grok"]);
    assert_eq!(tried(&order, "Claude"), ["Spare", "Home", "Grok"]);
    // The user's own order places pools. Inside one, usage left still decides.
    let mine = ["Grok".to_owned(), "Home".to_owned(), "Claude".to_owned()];
    let order = rank(rows, Some(&mine), Strategy::Balanced, NOW);
    assert_eq!(names(&order), ["Grok", "Spare", "Home", "Work", "Claude"]);
    assert_eq!(tried(&order, "Work"), ["Spare", "Home", "Grok", "Claude"]);
}

#[test]
fn the_roomiest_account_of_a_pool_has_a_reading_and_can_run() {
    let mut out = pooled("Out", "codex", 60., 100.);
    out.access = Access::SignedOut;
    let unread = account("Unread", None, vec![]);
    let rows = [
        out,
        unread.clone(),
        pooled("Low", "codex", 60., 5.),
        pooled("Mid", "codex", 60., 30.),
        pooled("Top", "codex", 60., 80.),
    ];
    let best = roomiest(&rows, NOW).map(|c| c.account.as_str());
    assert_eq!(best, Some("Top"));
    let few = [pooled("Low", "codex", 60., 5.), unread];
    assert_eq!(
        roomiest(&few, NOW).map(|c| c.account.as_str()),
        Some("Unread")
    );
    assert!(roomiest(&[], NOW).is_none());
}

#[test]
fn a_local_model_never_goes_before_a_hosted_one_and_modes_move_the_rest() {
    let local = Candidate {
        local: true,
        ..account("Local", Some(24.), vec![])
    };
    let new = account("New", None, vec![weekly(90., 6)]);
    let quick = Candidate {
        time: Some(60.),
        ..account("Quick", Some(55.), vec![weekly(50., 3)])
    };
    let big = Candidate {
        time: Some(900.),
        ..account("Big", Some(62.), vec![weekly(50., 3)])
    };
    let all = vec![local, new, quick, big];
    let by = |strategy| {
        let order = rank(all.clone(), None, strategy, NOW);
        names(&order)
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    assert_eq!(by(Strategy::Balanced), ["Big", "Quick", "New", "Local"]);
    assert_eq!(by(Strategy::Smartest), ["Big", "Quick", "New", "Local"]);
    assert_eq!(by(Strategy::Fastest), ["Quick", "Big", "New", "Local"]);
}
