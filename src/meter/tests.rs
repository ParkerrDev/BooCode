use super::*;
use std::time::Duration;

fn tokens(uncached: u64, cached: u64, output: u64) -> Tokens {
    Tokens {
        uncached,
        cached,
        output,
        ..Tokens::default()
    }
}

/// Two requests with a compaction between them, 11 seconds in all.
fn measured() -> (Meters, Instant) {
    let start = Instant::now();
    let at = |ms| {
        start
            .checked_add(Duration::from_millis(ms))
            .unwrap_or(start)
    };
    let mut meters = Meters::new(start);
    for (ms, event) in [
        (0, Meter::Began(Some("sonnet".into()))),
        (900, Meter::Wrote),
        (1_400, Meter::Wrote),
        (
            2_900,
            Meter::Ended {
                tokens: tokens(1_000, 20_000, 100),
                timed: true,
            },
        ),
        (5_000, Meter::Returned),
        (5_100, Meter::Compacting),
        (
            9_100,
            Meter::Compacted(Compacted {
                cause: Some("auto".into()),
                ..Compacted::default()
            }),
        ),
        (9_600, Meter::Wrote),
        (
            10_600,
            Meter::Ended {
                tokens: tokens(4_000, 0, 50),
                timed: true,
            },
        ),
        (10_700, Meter::Window(200_000)),
    ] {
        meters.observe(&event, at(ms));
    }
    (meters, at(11_000))
}

#[test]
fn a_turn_keeps_its_requests_and_compaction_with_the_reply() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path().join("app"))?;
    let thread = store.thread(1, "Claude", None)?;
    let (meters, end) = measured();
    let reply = store.write(|db| {
        db.execute(
            "INSERT INTO messages(thread,role,body) VALUES(?,'assistant','Done')",
            [thread],
        )?;
        let reply = db.last_insert_rowid();
        meters.save(db, thread, reply, end)?;
        Ok(reply)
    })?;
    let seen = store.thread_metrics(thread)?;
    let kept = seen.replies.get(&reply).copied().unwrap_or_default();
    assert_eq!((kept.elapsed_ms, kept.first_ms), (11_000, Some(900)));
    assert_eq!((kept.writing_ms, kept.written), (Some(3_000), Some(150)));
    assert_eq!((kept.context, kept.window), (Some(4_050), Some(200_000)));
    assert_eq!(kept.tokens, None, "no usage report was saved");
    let times: Vec<_> = seen
        .requests
        .iter()
        .map(|r| (r.elapsed_ms, r.first_ms, r.writing_ms))
        .collect();
    assert_eq!(
        times,
        [
            (Some(2_900), Some(900), Some(2_000)),
            (Some(1_500), Some(500), Some(1_000)),
        ]
    );
    let facts = seen.compactions.first().map(|c| c.facts.clone());
    assert_eq!(
        facts,
        Some(Compacted {
            cause: Some("auto".into()),
            elapsed_ms: Some(4_000),
            before: Some(21_100),
            after: Some(4_000),
        })
    );
    assert_eq!(speed(150, 3_000), Some(50));
    assert_eq!(speed(10, 0), None);
    Ok(())
}

#[test]
fn a_step_that_includes_tools_has_no_speed() {
    let start = Instant::now();
    let mut meters = Meters::new(start);
    meters.observe(&Meter::Wrote, start);
    meters.observe(
        &Meter::Ended {
            tokens: tokens(10, 0, 5),
            timed: false,
        },
        start + Duration::from_secs(9),
    );
    let request = meters.requests.first().cloned().unwrap_or_default();
    assert_eq!(
        (request.elapsed_ms, request.first_ms, request.writing_ms),
        (None, None, None)
    );
}
