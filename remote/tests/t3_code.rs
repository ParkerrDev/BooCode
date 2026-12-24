//! One step of BooCode against a real T3 Code. `t3/both_ways.py` calls it for
//! every step, in a home of its own: see there. Alone it does nothing.
use anyhow::{Context, Result, bail};
use omarchycode::Store;
use omarchycode_remote::{Round, both_ways, last_round, link_t3, t3_link, unlink_t3};
use serde_json::{Value, json};
use std::{
    env, fs,
    path::Path,
    sync::atomic::AtomicBool,
    time::{Duration, Instant},
};

/// Runs a whole turn. The agent repeats the last line it is told.
fn say(store: &Store, home: &Path, thread: &str, prompt: &str) -> Result<i64> {
    let thread = if thread == "new" {
        let root = home.join("proj").to_string_lossy().into_owned();
        let known = store.snapshot()?.projects;
        let known = known.iter().find(|p| p.roots.contains(&root)).map(|p| p.id);
        let project = known.map_or_else(|| store.project("proj", &[root]), Ok)?;
        store.thread(project, "Claude", None)?
    } else {
        thread.parse()?
    };
    store.run(thread, prompt, &AtomicBool::new(false), |_| {})?;
    Ok(thread)
}

fn threads(store: &Store) -> Result<Value> {
    let mut all = serde_json::Map::new();
    for thread in store.snapshot()?.threads {
        let bodies = store.messages(thread.id)?.into_iter().map(|m| m.body);
        all.insert(thread.id.to_string(), bodies.collect());
    }
    Ok(all.into())
}

fn told(round: &Round) -> Value {
    json!({"brought": round.brought, "sent": round.sent, "more": round.more,
        "later": round.later.map(|left| left.as_secs()),
        "link": format!("{:?}", round.link), "problem": round.problem})
}

#[test]
#[ignore = "needs the T3 Code that t3/both_ways.py starts"]
fn step() -> Result<()> {
    let home = env::var("T3_BOX").context("Run t3/both_ways.py")?;
    let home = Path::new(&home);
    let step: Vec<String> = serde_json::from_str(&env::var("T3_STEP")?)?;
    let step: Vec<&str> = step.iter().map(String::as_str).collect();
    let store = Store::at(home.join("boocode"))?;
    let answer = match step.as_slice() {
        ["follow"] => {
            store.follow(true, &[])?;
            Value::Null
        }
        ["link", code] => json!(link_t3(&store, home, code).err().map(|e| e.to_string())),
        ["unlink"] => json!(unlink_t3(&store, home).err().map(|e| e.to_string())),
        ["say", thread, prompt] => json!(say(&store, home, thread, prompt)?),
        ["round"] => told(&both_ways(&store, home, false)?),
        ["now"] => told(&both_ways(&store, home, true)?),
        ["close"] => {
            let began = Instant::now();
            let round = last_round(&store, home.into(), Duration::from_secs(1));
            let took = began.elapsed().as_millis();
            json!({"round": round.as_ref().map(told), "took": took})
        }
        ["show"] => json!({"threads": threads(&store)?, "link": format!("{:?}", t3_link(&store))}),
        _ => bail!("Unknown step"),
    };
    fs::write(home.join("told.json"), answer.to_string())?;
    Ok(())
}
