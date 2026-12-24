use super::*;

fn working(store: &Store, id: i64, asked: &str) -> crate::Result<()> {
    store.write(|db| {
        db.execute("UPDATE threads SET status='running' WHERE id=?", [id])?;
        db.execute(
            "INSERT INTO messages(thread,role,body) VALUES(?,'user',?)",
            params![id, asked],
        )?;
        db.execute("INSERT INTO live_turns(thread) VALUES(?)", [id])?;
        Ok(())
    })
}

#[test]
fn agents_see_each_other_and_hear_every_message_once() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    let (one, two) = (
        store.thread(1, "Codex", None)?,
        store.thread(1, "Codex", None)?,
    );
    working(&store, one, "Measure the parser")?;
    working(&store, two, "Fix the lexer")?;
    let told = store.write(|db| brief(db, two, &[]))?.unwrap_or_default();
    assert!(told.contains("1 of them in this project") && told.contains("Measure the parser"));
    assert!(told.contains("$BOOCODE_SCRATCH") && !told.contains("Fix the lexer"));
    assert_eq!(store.hear(two)?, None);

    store.quiet(one, 500, "bench")?;
    let heard = store.hear(two)?.unwrap_or_default();
    assert!(heard.contains("up to 120 min (bench)"));
    assert_eq!(store.hear(two)?, None);
    assert_eq!(store.hear(one)?, None);
    assert!(store.around(Some(two))?.contains("MEASURES"));
    store.say(Room::Project(1), Some(two), "Holding my build")?;
    store.say(Room::Project(1), None, "Good")?;
    assert_eq!(store.hear(one)?.map(|h| h.lines().count()), Some(4));
    assert_eq!(store.chat(Room::Project(1), None, 50)?.len(), 2);
    assert_eq!(store.chat(Room::Everyone, None, 50)?.len(), 1);
    assert_eq!(store.rooms()?.len(), 2);
    assert!(store.say(Room::Everyone, None, " ").is_err());

    store.write(|db| settle(db, one))?;
    assert!(!store.around(Some(two))?.contains("MEASURES"));
    store.set_switch(Switch::Aware, 0)?;
    let told = store.write(|db| brief(db, two, &[]))?.unwrap_or_default();
    assert!(!told.contains("Other agents"));
    Ok(())
}
