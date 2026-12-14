use super::{Result, Store, Value, Write, bail, io, json};
use omarchycode::experiments;
use std::sync::atomic::AtomicBool;
pub fn execute(store: &Store, args: &[String]) -> Result<Value> {
    let inputs: Vec<_> = args.iter().map(String::as_str).collect();
    Ok(match inputs.as_slice() {
        [] | ["list"] => json!(store.experiments()?),
        ["hermes"] | ["replay", "hermes"] => {
            let report = experiments::hermes()?;
            json!({"decision":report.replay()?,"report":report})
        }
        ["license"] => json!({"copyright":experiments::LICENSE,"source":experiments::UPSTREAM}),
        ["show" | "replay", id] => json!(store.experiment(id.parse()?)?),
        ["run"] | ["run", _] => {
            let epochs = inputs.get(1).copied().unwrap_or("1").parse()?;
            let mut progress = io::stderr();
            json!(
                store.run_experiment(epochs, &AtomicBool::new(false), |step| {
                    let _sent = writeln!(progress, "{} / {}   {}", step.calls, step.cap, step.step);
                })?
            )
        }
        ["apply", id, key, "--approve"] => json!(store.approve_experiment(id.parse()?, key)?),
        ["undo", id, "--approve"] => json!(store.undo_experiment(id.parse()?)?),
        _ => bail!(
            "Use experiments list, run [1..3], replay ID|hermes, apply ID DIGEST --approve or undo VERSION --approve"
        ),
    })
}
