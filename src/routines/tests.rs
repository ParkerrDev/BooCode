use super::*;

#[test]
fn times_are_read_and_come_due_once() -> Result<()> {
    assert_eq!(When::read("every 15 minutes")?, When::Every(900));
    assert_eq!(When::read("Every hour")?, When::Every(3_600));
    assert_eq!(When::read("mon,wed 18:30")?, When::At(0b1010, 1_110));
    for wrong in [
        "",
        "soon",
        "daily",
        "daily 25:00",
        "every 0 hours",
        "foo 9:00",
        "every x days",
    ] {
        assert!(When::read(wrong).is_err(), "{wrong}");
    }
    // Wednesday, 23 December 2026, 10:00 UTC, seen from an hour east.
    let now = 1_798_020_000;
    let nine = now - 2 * 3_600;
    let daily = When::read("daily 09:00")?;
    assert!(daily.due(nine - 1, now, 3_600));
    assert!(!daily.due(nine, now, 3_600));
    assert_eq!(daily.next(nine, now, 3_600), nine + DAY);
    // Too late: it waits for its next time.
    assert!(!daily.due(nine - 1, nine + LATE + 1, 3_600));
    let monday = When::read("mon 09:00")?;
    assert!(!monday.due(0, now, 3_600));
    assert_eq!(monday.next(0, now, 3_600), nine + 5 * DAY);
    assert!(When::Every(60).due(now - 60, now, 0) && !When::Every(60).due(now - 59, now, 0));
    Ok(())
}

#[test]
fn a_routine_is_taken_by_one_window_and_notes_what_it_said() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    let id = store.add_routine(&NewRoutine {
        title: "Say hi".into(),
        when: "every minute".into(),
        project: None,
        job: Job::Run("echo hi; echo there".into()),
    })?;
    let lost = NewRoutine {
        title: "No project".into(),
        when: "daily 9:00".into(),
        project: None,
        job: Job::Prompt("Look".into()),
    };
    assert!(store.add_routine(&lost).is_err());
    assert_eq!(store.due_routines()?.len(), 0);
    store.change("UPDATE routine_runs SET at=at-61", [])?;
    let due = store.due_routines()?;
    assert_eq!(due.len(), 1);
    assert_eq!(store.due_routines()?.len(), 0);
    for routine in &due {
        store.run_routine(routine)?;
    }
    let said = |store: &Store| -> Result<Option<String>> {
        Ok(store
            .routines()?
            .into_iter()
            .find_map(|r| r.last)
            .map(|l| l.1))
    };
    assert_eq!(said(&store)?.as_deref(), Some("hi"));
    store.set_routine(id, false)?;
    store.change("UPDATE routine_runs SET at=at-61", [])?;
    assert_eq!(store.due_routines()?.len(), 0);
    store.remove_routine(id)?;
    assert_eq!(store.routines()?.len(), 0);
    Ok(())
}
