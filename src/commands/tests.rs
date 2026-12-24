use super::{Signal, TAG};
use crate::Store;
use std::{process::Stdio, time::Duration};

#[test]
fn a_command_is_found_paused_and_stopped_and_its_agent_goes_on() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    let id = store.thread(1, "Codex", None)?;
    // The agent runs a command through a shell, as they all do, and waits.
    let mut agent = std::process::Command::new("perl")
        .args(["-e", "system('sh','-c','sleep 60; true'); sleep 60"])
        .env(TAG, store.work_folder(id)?)
        .stdout(Stdio::null())
        .spawn()?;
    let find = || -> crate::Result<_> {
        for _ in 0..40 {
            if let Some(one) = store.commands(Duration::ZERO)?.into_iter().next() {
                return Ok(Some(one));
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        Ok(None)
    };
    let found = find()?.ok_or_else(|| anyhow::anyhow!("no command"))?;
    assert_eq!((found.thread, found.name.as_str()), (id, "sleep"));
    assert!(found.left_behind && !found.paused);
    store.signal_command(found.id, Signal::Pause)?;
    assert!(find()?.is_some_and(|c| c.paused));
    store.signal_command(found.id, Signal::Stop)?;
    assert_eq!(store.commands(Duration::ZERO)?.len(), 0);
    assert!(agent.try_wait()?.is_none());
    assert!(store.signal_command(found.id, Signal::Stop).is_err());
    agent.kill()?;
    agent.wait()?;
    Ok(())
}
