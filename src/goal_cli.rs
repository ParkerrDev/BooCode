//! `boocode goal`: a thread's goal from the command line.
use anyhow::{Context, Result, bail, ensure};
use omarchycode::{
    Store,
    goal::{Goal, Rules, State},
};
use serde_json::{Value, json};
use std::time::Duration;

/// `goal THREAD [pause|resume|end|allow WHAT|forbid WHAT]`. None stands for a
/// new goal, which [`work`] sees to.
pub fn change(store: &Store, args: &[String]) -> Result<Option<Value>> {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let thread: i64 = words.first().context("Give a thread")?.parse()?;
    let rest = words.get(1..).unwrap_or_default();
    if !rest.is_empty() {
        let own = std::env::var("OMARCHYCODE_THREAD").is_ok_and(|id| id == thread.to_string());
        ensure!(
            !own || store.goal(thread)?.is_none(),
            "The agent that works toward a goal cannot change it"
        );
    }
    match rest {
        [] => (),
        ["pause"] => store.pause_goal(thread)?,
        ["resume"] => store.resume_goal(thread)?,
        ["end"] => store.end_goal(thread)?,
        [verb @ ("allow" | "forbid"), what] => {
            let mut rules: Rules = match store.goal(thread)? {
                Some(goal) => goal.rules,
                None => store.goal_rules()?,
            };
            let on = *verb == "allow";
            match *what {
                "pausing" => rules.can_pause = on,
                "giving-up" => rules.can_give_up = on,
                _ => bail!("Choose pausing or giving-up"),
            }
            store.set_goal_rules(Some(thread), rules)?;
        }
        _ => return Ok(None),
    }
    Ok(Some(json!(store.goal(thread)?)))
}

/// Run a new goal here, turn after turn, until it is over. An open window may
/// take a turn too: whoever claims it first.
pub fn work(
    store: &Store,
    args: &[String],
    mut turn: impl FnMut(i64, &str) -> Result<()>,
) -> Result<()> {
    let thread: i64 = args.first().context("Give a thread")?.parse()?;
    let words = args.get(1..).unwrap_or_default().join(" ");
    store.set_goal(thread, &words)?;
    // Not bounded: that is what a goal is. It ends when the goal does.
    while let Some(goal) = store.goal(thread)?.filter(|g| g.state == State::Active) {
        if store.claim_goal(thread)? {
            // How it went is in the goal, an error too.
            if let Err(error) = turn(thread, &goal.next_prompt()) {
                eprintln(&error);
            }
        } else {
            std::thread::sleep(Duration::from_secs(1));
        }
    }
    let last: Option<Goal> = store.goal(thread)?;
    match last.map(|g| (g.state, g.note)) {
        Some((State::Reached, _)) => Ok(()),
        Some((state, note)) => bail!("The goal is {state:?}. {note}"),
        None => bail!("The goal was ended"),
    }
}

fn eprintln(error: &anyhow::Error) {
    use std::io::Write;
    // Nowhere left to say it if this fails too.
    let _ = writeln!(std::io::stderr(), "{error}");
}
