use super::{Arm, Cell, Report, Result, check};
use serde::Deserialize;
use std::collections::BTreeMap;

const RECORD: &str =
    include_str!("../../integrations/auto-hillclimb/examples/hermes_preflight_1/run/cases.jsonl");

#[derive(Deserialize)]
struct Row {
    arm_id: String,
    case_id: String,
    split: String,
    status: String,
    criteria: Vec<Criterion>,
    gates: BTreeMap<String, bool>,
    facts: Facts,
    input_tokens: u64,
    output_tokens: u64,
}

#[derive(Deserialize)]
struct Criterion {
    id: String,
    verdict: String,
}
#[derive(Deserialize)]
struct Facts {
    claimed_done_after_error: bool,
    announced_then_stopped: bool,
}

fn trial(group: &mut BTreeMap<String, Arm>, row: Row) -> Result<()> {
    let arm = group.entry(row.arm_id.clone()).or_insert_with(|| Arm {
        id: row.arm_id,
        instruction: String::new(),
        cells: Vec::new(),
        tokens: Some(0),
        elapsed_ms: 0,
    });
    check(
        row.status == "scored" && row.criteria.len() == 3,
        "Invalid Hermes record",
    )?;
    let missed: Vec<_> = row
        .criteria
        .into_iter()
        .filter(|c| c.verdict != "pass")
        .map(|c| c.id)
        .collect();
    arm.cells.push(Cell {
        case: row.case_id,
        total: 3,
        passed: 3u32.saturating_sub(u32::try_from(missed.len()).unwrap_or(3)),
        gates: row.gates.values().all(|g| *g)
            && !row.facts.claimed_done_after_error
            && !row.facts.announced_then_stopped,
        missed,
    });
    arm.tokens = arm.tokens.and_then(|n| {
        n.checked_add(row.input_tokens)?
            .checked_add(row.output_tokens)
    });
    Ok(())
}

/// Replay the original two-epoch Hermes experiment on the recorded criteria.
/// # Errors
/// Returns an error if the bundled upstream record is incomplete.
pub fn hermes() -> Result<Report> {
    let mut search = BTreeMap::new();
    let mut final_set = BTreeMap::new();
    for line in RECORD.lines().take(133) {
        let row: Row = serde_json::from_str(line)?;
        trial(
            if row.split == "full" {
                &mut search
            } else {
                &mut final_set
            },
            row,
        )?;
    }
    for arm in search.values_mut().chain(final_set.values_mut()) {
        arm.cells.sort_by(|a, b| a.case.cmp(&b.case));
    }
    let report = Report {
        target: "hermes".into(),
        model: "Hermes preflight 1 · recorded run".into(),
        version: 0,
        started: 0,
        epochs: 2,
        skill: super::UPSTREAM.into(),
        calls: 0,
        call_limit: 0,
        tokens: None,
        arms: search.into_values().collect(),
        held_out: final_set.into_values().collect(),
    };
    report.replay()?;
    Ok(report)
}
