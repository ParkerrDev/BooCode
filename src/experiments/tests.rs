use super::{
    Arm, Cell, Report, hermes, storage,
    suite::{Case, FINAL, SEARCH},
};
use crate::Store;
use anyhow::{Context, Result};
use std::sync::atomic::AtomicBool;

const RULE: &str = "Keep ticket numbers in titles.";

fn arm(id: &str, note: &str, passed: u32, cases: &[Case]) -> Arm {
    Arm {
        id: id.into(),
        instruction: note.into(),
        cells: cases
            .iter()
            .take(3)
            .map(|q| Cell {
                case: q.0.into(),
                passed,
                total: 12,
                gates: true,
                missed: vec![],
            })
            .collect(),
        tokens: Some(250),
        elapsed_ms: 7,
    }
}

fn example() -> Report {
    Report {
        target: "organize-threads".into(),
        model: "test".into(),
        skill: storage::skill(),
        version: 0,
        started: 1,
        epochs: 1,
        calls: 20,
        call_limit: 20,
        tokens: Some(1800),
        arms: vec![
            arm("base", "", 8, &SEARCH),
            arm("base-repeat", "", 8, &SEARCH),
            arm("e1-control", "", 8, &SEARCH),
            arm("e1-a1", RULE, 10, &SEARCH),
            arm("e1-a2", "Group by subject.", 9, &SEARCH),
        ],
        held_out: vec![arm("base", "", 8, &FINAL), arm("e1-a1", RULE, 9, &FINAL)],
    }
}

#[test]
fn replay_matches_the_upstream_recording() -> Result<()> {
    let report = hermes()?;
    let verdict = report.replay()?;
    assert_eq!(
        verdict.development,
        [Some("e1-a3".into()), Some("e2-a3".into())]
    );
    assert_eq!(verdict.noise, 0);
    assert_eq!(verdict.winner.as_deref(), Some("e2-a3"));
    let [original, selected] = report.held_out.as_slice() else {
        anyhow::bail!("expected one final comparison")
    };
    assert_eq!(
        (original.score(), selected.score(), selected.possible()),
        (12, 15, 18)
    );
    Ok(())
}

#[test]
fn controls_noise_cost_and_invalid_candidates_influence_ranking() -> Result<()> {
    let mut run = example();
    let candidate = run.arms.last_mut().context("second proposal")?;
    *candidate = arm("e1-a2", "Group by subject.", 10, &SEARCH);
    candidate.tokens = Some(70);
    assert_eq!(super::race::select(&run)?.winner.as_deref(), Some("e1-a2"));
    run.arms
        .last_mut()
        .and_then(|a| a.cells.first_mut())
        .context("gate")?
        .gates = false;
    assert_eq!(run.replay()?.winner.as_deref(), Some("e1-a1"));
    *run.arms.get_mut(1).context("repeat")? = arm("base-repeat", "", 6, &SEARCH);
    run.held_out.clear();
    run.calls = 16;
    assert_eq!(run.replay()?.winner, None);
    run.arms.retain(|a| a.id != "e1-control");
    assert!(run.replay().is_err());
    Ok(())
}

#[test]
fn require_independent_confirmation_for_approval() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    let mut run = example();
    *run.held_out.last_mut().context("candidate")? = arm("e1-a1", RULE, 8, &FINAL);
    let record = store.save_experiment(&run)?;
    assert!(record.decision.winner.is_none());
    assert!(store.approve_experiment(record.id, &record.digest).is_err());
    for a in &mut run.held_out {
        a.cells.first_mut().context("case")?.case = SEARCH.first().context("train")?.0.into();
    }
    assert!(run.replay().is_err());
    assert_eq!(store.experiments()?.active.id, 0);
    Ok(())
}

#[test]
fn approval_undo_and_tamper_checks_survive_restart() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    let run = store.save_experiment(&example())?;
    assert_eq!(store.experiments()?.active.instructions, "");
    assert!(store.approve_experiment(run.id, "wrong").is_err());
    let rev = store.approve_experiment(run.id, &run.digest)?;
    let reopened = Store::at(dir.path())?;
    assert_eq!(reopened.experiments()?.active.instructions, RULE);
    assert!(reopened.approve_experiment(run.id, &run.digest).is_err());
    assert!(reopened.undo_experiment(0).is_err());
    assert_eq!(reopened.undo_experiment(rev.id)?.instructions, "");
    assert!(reopened.undo_experiment(rev.id).is_err());
    assert!(reopened.approve_experiment(run.id, &run.digest).is_err());
    reopened
        .writer()?
        .execute("UPDATE experiment_runs SET report='{}'", [])?;
    assert!(reopened.experiment(run.id).is_err());
    Ok(())
}

#[test]
fn invalid_budgets_and_cancellation_stop_before_inference() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    for (epochs, cancel) in [(0, false), (4, false), (1, true)] {
        let mut started = false;
        assert!(
            store
                .run_experiment(epochs, &AtomicBool::new(cancel), |_| started = true)
                .is_err()
        );
        assert!(!started);
    }
    assert!(store.experiments()?.runs.is_empty());
    Ok(())
}
