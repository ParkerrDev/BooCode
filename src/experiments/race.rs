use super::{Arm, Decision, Report, Result, check, invalid};

fn aligned(a: &Arm, b: &Arm) -> Result<()> {
    let first = a.cells.first().ok_or_else(|| invalid("Empty benchmark"))?;
    check(
        (1..=128).contains(&a.cells.len())
            && a.cells.len() == b.cells.len()
            && (1..=100).contains(&first.total),
        "Inconsistent benchmark length",
    )?;
    let mut ids = std::collections::BTreeSet::new();
    for (x, y) in a.cells.iter().zip(&b.cells) {
        check(
            x.case == y.case
                && !x.case.is_empty()
                && ids.insert(&x.case)
                && x.total == first.total
                && x.total == y.total
                && x.passed <= x.total
                && y.passed <= y.total,
            "Incompatible benchmark trials",
        )?;
    }
    Ok(())
}

fn disagreement(a: &Arm, b: &Arm) -> Result<u32> {
    aligned(a, b)?;
    Ok(a.cells.iter().zip(&b.cells).fold(0u32, |n, (x, y)| {
        n.saturating_add(x.passed.abs_diff(y.passed))
    }))
}

fn eligible(candidate: &Arm, current: &Arm, noise: u32) -> bool {
    let lead = candidate.score().saturating_sub(current.score());
    lead > noise
        && lead.saturating_mul(100) >= current.possible().saturating_mul(2)
        && candidate.cells.iter().all(|c| c.gates)
}

pub(super) fn select(run: &Report) -> Result<Decision> {
    let width = if run.target == "hermes" { 3u8 } else { 2 };
    check(
        (1..=3).contains(&run.epochs)
            && run.arms.len()
                == 2usize.saturating_add(
                    usize::from(run.epochs).saturating_mul(usize::from(width).saturating_add(1)),
                ),
        "Incomplete experiment",
    )?;
    let find = |id: &str| run.arm(id).ok_or_else(|| invalid("Missing benchmark row"));
    let mut current = find("base")?;
    let noise = disagreement(current, find("base-repeat")?)?;
    let mut development = Vec::new();
    for epoch in 1..=run.epochs {
        aligned(current, find(&format!("e{epoch}-control"))?)?;
        let mut best = None;
        for index in 1..=width {
            let candidate = find(&format!("e{epoch}-a{index}"))?;
            aligned(current, candidate)?;
            if eligible(candidate, current, noise)
                && best.is_none_or(|other: &Arm| {
                    candidate.score() > other.score()
                        || (candidate.score() == other.score()
                            && (candidate.tokens.unwrap_or(u64::MAX), &candidate.id)
                                < (other.tokens.unwrap_or(u64::MAX), &other.id))
                })
            {
                best = Some(candidate);
            }
        }
        development.push(best.map(|a| a.id.clone()));
        if let Some(next) = best {
            current = next;
        }
    }
    Ok(Decision {
        noise,
        development,
        winner: (current.id != "base").then(|| current.id.clone()),
        reason: "No change beat both the measured variation and the minimum gain.".into(),
    })
}

pub(super) fn replay(run: &Report) -> Result<Decision> {
    let mut outcome = select(run)?;
    let Some(winner) = outcome.winner.as_deref() else {
        check(run.held_out.is_empty(), "Unexpected final comparison")?;
        return Ok(outcome);
    };
    let [base, finalist] = run.held_out.as_slice() else {
        return Err(invalid("Missing held-out results"));
    };
    let original = run.arm("base").ok_or_else(|| invalid("Missing baseline"))?;
    let candidate = run
        .arm(winner)
        .ok_or_else(|| invalid("Missing candidate"))?;
    check(
        base.id == "base"
            && finalist.id == winner
            && candidate.instruction == finalist.instruction
            && original.instruction == base.instruction
            && !original
                .cells
                .iter()
                .any(|row| base.cells.iter().any(|c| c.case == row.case)),
        "Invalid held-out comparison",
    )?;
    aligned(base, finalist)?;
    if finalist.score() > base.score() && finalist.cells.iter().all(|c| c.gates) {
        outcome.reason = "Confirmed on previously unseen tasks.".into();
    } else {
        outcome.winner = None;
        outcome.reason = "The improvement did not hold up on unseen tasks.".into();
    }
    Ok(outcome)
}
