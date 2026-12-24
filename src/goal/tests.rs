use super::*;
use anyhow::Context;
use std::{os::unix::fs::PermissionsExt, path::Path, sync::atomic::AtomicBool};

/// An agent that keeps what it was asked and answers from a file.
fn agent(dir: &Path) -> anyhow::Result<(Store, i64)> {
    let program = dir.join("agent");
    let text = format!(
        "#!/bin/sh\ncat > '{0}/asked'\n[ -e '{0}/fail' ] && {{ echo 'no luck' >&2; exit 3; }}\n\
         cat '{0}/answer'\n",
        dir.display()
    );
    std::fs::write(&program, text)?;
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o700))?;
    let profiles = serde_json::json!([{"name": "Agent", "command": program, "args": []}]);
    let data = dir.join("data");
    std::fs::create_dir(&data)?;
    std::fs::write(data.join("providers.json"), profiles.to_string())?;
    let store = Store::at(&data)?;
    let id = store.thread(1, "Agent", None)?;
    Ok((store, id))
}

struct Turn<'a> {
    store: &'a Store,
    dir: &'a Path,
    id: i64,
}

impl Turn<'_> {
    /// One turn: the prompt, what the agent says, and what it was asked.
    fn run(&self, prompt: &str, answer: &str) -> anyhow::Result<(Goal, String)> {
        std::fs::write(self.dir.join("answer"), answer)?;
        let _ = self
            .store
            .run(self.id, prompt, &AtomicBool::new(false), |_| {});
        let goal = self.store.goal(self.id)?.context("no goal")?;
        Ok((goal, std::fs::read_to_string(self.dir.join("asked"))?))
    }

    fn now(&self) -> Result<i64> {
        now(&self.store.db()?)
    }
}

#[test]
fn a_goal_goes_on_until_the_agent_says_it_is_reached() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let (store, id) = agent(dir.path())?;
    let turn = Turn {
        store: &store,
        dir: dir.path(),
        id,
    };
    let (goal, asked) = turn.run("/goal Make the tests pass", "Two are left.")?;
    assert_eq!((goal.state, goal.turns), (State::Active, 1));
    assert_eq!(goal.wanted, "Make the tests pass");
    assert!(asked.contains("Make the tests pass") && asked.contains(REACHED));
    assert!(!asked.contains("/goal") && asked.contains("Giving up is not an outcome"));
    assert_eq!(store.thread_by_id(id)?.title, "Make the tests pass");
    let (goal, asked) = turn.run(GO_ON, "All green.\n\n**GOAL REACHED**\n")?;
    assert!(asked.contains(GO_ON) && asked.contains("Make the tests pass"));
    assert_eq!((goal.state, goal.turns), (State::Reached, 2));
    let last = store.messages(id)?.pop().context("reply")?;
    assert_eq!(last.body, "All green.");
    assert!(!store.claim_goal(id)?, "it is over");
    let (_, asked) = turn.run("Thanks", "Any time.\nGOAL REACHED")?;
    assert!(!asked.contains("<thread-goal>"));
    store.end_goal(id)?;
    assert!(store.goals()?.is_empty() && store.end_goal(id).is_err());
    Ok(())
}

#[test]
fn giving_up_counts_only_where_it_is_allowed_and_that_can_change_at_any_time() -> anyhow::Result<()>
{
    let dir = tempfile::tempdir()?;
    let (store, id) = agent(dir.path())?;
    let turn = Turn {
        store: &store,
        dir: dir.path(),
        id,
    };
    let (goal, _) = turn.run("/goal Prove it", "GOAL BLOCKED: it is impossible")?;
    assert_eq!(goal.state, State::Active);
    assert!(goal.due > turn.now()?, "a quick miss waits a little");
    let (goal, asked) = turn.run(GO_ON, "Still no.\nGOAL BLOCKED: no way")?;
    assert!(asked.contains("without the goal: it is impossible"));
    assert_eq!((goal.state, goal.note.as_str()), (State::Active, "no way"));
    let free = Rules {
        can_pause: true,
        can_give_up: true,
    };
    store.set_goal_rules(Some(id), free)?;
    let (goal, asked) = turn.run(GO_ON, "Three ways failed.\nGOAL BLOCKED: no way")?;
    assert!(asked.contains(BLOCKED) && !asked.contains("not an outcome"));
    assert_eq!(goal.state, State::Blocked);
    assert_eq!(store.goal_rules()?, free, "the next goal starts with these");
    store.set_goal_rules(Some(id), Rules::default())?;
    assert_eq!(store.goal(id)?.map(|g| g.state), Some(State::Active));
    assert!(store.claim_goal(id)? && !store.claim_goal(id)?);
    Ok(())
}

#[test]
fn only_a_goal_that_can_be_paused_stands_still_after_an_error_or_a_stop() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let (store, id) = agent(dir.path())?;
    let turn = Turn {
        store: &store,
        dir: dir.path(),
        id,
    };
    std::fs::write(dir.path().join("fail"), "")?;
    let mut waits = Vec::new();
    for prompt in ["/goal Go", GO_ON, GO_ON] {
        let (goal, _) = turn.run(prompt, "")?;
        assert_eq!(goal.state, State::Active);
        assert_ne!(goal.note, "");
        waits.push(goal.due.saturating_sub(turn.now()?));
    }
    assert!(waits.is_sorted_by(|a, b| a < b), "{waits:?}");
    assert!(store.pause_goal(id).is_err());
    let can_pause = Rules {
        can_pause: true,
        can_give_up: false,
    };
    store.set_goal_rules(Some(id), can_pause)?;
    let (goal, _) = turn.run(GO_ON, "")?;
    assert_eq!(goal.state, State::Paused);
    store.resume_goal(id)?;
    store.pause_goal(id)?;
    assert!(!store.claim_goal(id)?);
    store.set_goal_rules(Some(id), Rules::default())?;
    assert!(store.claim_goal(id)?, "it cannot stand still any more");
    Ok(())
}

#[test]
fn only_the_command_itself_sets_a_goal() {
    assert_eq!(asked("/goal ship it"), Some("ship it"));
    assert_eq!(asked(" /goal\nship\nit "), Some("ship\nit"));
    assert_eq!(asked("/goal"), Some(""));
    assert_eq!(asked("/goals ship it"), None);
    assert_eq!(asked("a /goal"), None);
    assert_eq!(heard("GOAL REACHED").1, Said::Reached);
    assert_eq!(heard("Say GOAL REACHED").1, Said::Nothing);
    assert_eq!(heard("GOAL REACHED\nor not").1, Said::Nothing);
    assert_eq!([0, 1, 2, 3, 40].map(|n| pause(n, 5)), [0, 5, 10, 20, 900]);
}
