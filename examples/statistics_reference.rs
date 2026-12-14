//! Seed a private fixture or render the public Rust statistics query on that fixture.
use anyhow::{Context, Result, bail, ensure};
use omarchycode::{
    FirstRequest, Store,
    statistics::{ModelUsage, Range, Statistics, Tokens},
};
use std::{env, fs, io::Write, path::Path};

const NOW: i64 = 1_710_072_900;

fn measured(name: &str, input: u64, cost: Option<f64>) -> ModelUsage {
    ModelUsage {
        model: (!name.is_empty()).then(|| name.to_owned()),
        tokens: Some(Tokens {
            uncached: input,
            ..Tokens::default()
        }),
        cost_usd: cost,
    }
}

fn seed(store: &Store) -> Result<()> {
    let a = store.thread(1, "Claude", None)?;
    let b = store.thread(1, "Codex", None)?;
    let first = |tokens, lean| Some(FirstRequest { tokens, lean });
    let mut mixed = measured("quoted\n\"π\\", 13, Some(0.012_345_6));
    mixed.tokens = Some(Tokens {
        uncached: 13,
        cached: 31,
        cache_write: 17,
        output: 24,
        reasoning: 8,
    });
    let unknown = ModelUsage {
        model: Some("metadata only".into()),
        tokens: None,
        cost_usd: Some(0.75),
    };
    let rows = [
        mixed,
        measured("zero", 0, Some(0.)),
        measured("second", 4, None),
        measured("second", 999, Some(9.)),
        unknown,
    ];
    store.record_reply((a, "synthetic"), ("claude", NOW), &rows, first(13, false))?;
    store.record_reply((a, "a"), ("claude", NOW), &[], first(0, false))?;
    store.record_reply(
        (b, "b"),
        ("codex", NOW),
        &[measured("", 0, None)],
        first(9, true),
    )?;
    store.record_reply(
        (b, "c"),
        ("claude", NOW),
        &[measured("zero", 1, None)],
        None,
    )?;
    store.record_reply((a, "d"), ("retired \"π\"", NOW), &[], first(42, true))?;
    store.record_reply((b, "e"), ("zero", NOW), &[measured("", 0, Some(0.))], None)?;
    store.record_reply((a, "future"), ("future", NOW.saturating_add(1)), &[], None)?;
    boundaries(store, b)?;
    limits(store, a)?;
    store.set_enabled("Claude", false)?;
    ensure!(!store.profiles()?.iter().any(|p| p.name == "Claude"));
    Ok(())
}

fn boundaries(store: &Store, thread: i64) -> Result<()> {
    // UTC period starts, Pacific clock changes, then a pair of equal totals.
    for at in [
        1_709_989_200_i64,
        1_709_510_400,
        1_707_523_200,
        1_702_339_200,
        1_710_064_800,
        1_730_624_400,
        1_730_626_200,
        1_730_622_600,
    ] {
        for when in [at.saturating_sub(1), at] {
            let row = measured("edge", 7, None);
            store.record_reply((thread, "edge"), ("codex", when), &[row], None)?;
        }
    }
    let first = Some(FirstRequest {
        tokens: u64::MAX,
        lean: true,
    });
    for (name, price) in [("z", 0.125), ("a", 0.25)] {
        let rows = [
            measured("tie-a", 5, Some(price)),
            measured("tie-b", 5, None),
        ];
        store.record_reply((thread, "tie"), (name, NOW), &rows, first)?;
    }
    let mut invalid = measured("large", 1_000_000_000_001, Some(0.000_001));
    store.record_reply(
        (thread, "invalid"),
        ("cost only", NOW),
        &[invalid.clone()],
        None,
    )?;
    invalid.tokens = None;
    invalid.cost_usd = None;
    store.record_reply((thread, "absent"), ("unknown", NOW), &[invalid], None)?;
    Ok(())
}

fn limits(store: &Store, thread: i64) -> Result<()> {
    // SQLite limits in lexical order before the Rust stable ranking.
    for i in (0..=64_u32).rev() {
        let group = format!("g{i:02}");
        let rows = ["d", "a", "c", "b"].map(|s| measured(s, u64::from(i), None));
        store.record_reply((thread, "limit"), (&group, 1_600_000_000), &rows, None)?;
    }
    store.record_reply(
        (thread, "limit"),
        ("g00", 1_600_000_000),
        &[measured("extra", 1_000_000_000_000, Some(1_000_000.))],
        None,
    )?;
    Ok(())
}

fn micros(cost: Option<f64>) -> String {
    cost.map_or_else(|| "~".into(), |v| format!("{:.0}", v * 1_000_000.))
}

fn counts(t: Tokens, cost: Option<f64>) -> String {
    format!(
        "{} {} {} {} {} {} {}",
        t.uncached,
        t.cached,
        t.cache_write,
        t.output,
        t.reasoning,
        t.processed(),
        micros(cost)
    )
}

fn report(out: &mut impl Write, s: &Statistics) -> Result<()> {
    ensure!(s.periods.len() <= 90 && s.first.len() <= 2);
    ensure!(s.providers.len() <= 64 && s.models.len() <= 256);
    writeln!(
        out,
        "usage 1 {} {} {} {}",
        s.periods.len(),
        s.providers.len(),
        s.models.len(),
        s.first.len()
    )?;
    writeln!(
        out,
        "total {} {} {} {} {} ~",
        s.threads,
        s.replies,
        s.unreported(),
        s.unpriced(),
        counts(s.tokens(), s.cost_usd())
    )?;
    for f in s.first.iter().take(2) {
        writeln!(
            out,
            "first {} {} {}",
            u8::from(f.lean),
            f.replies,
            f.average
        )?;
    }
    for label in s.periods.iter().take(90) {
        writeln!(out, "period {}", serde_json::to_string(label)?)?;
    }
    groups(out, s)
}

fn groups(out: &mut impl Write, s: &Statistics) -> Result<()> {
    for p in s.providers.iter().take(64) {
        ensure!(p.series.len() == s.periods.len());
        writeln!(
            out,
            "provider {} {} {} {} {} {}",
            serde_json::to_string(&p.harness)?,
            p.threads,
            p.replies,
            p.unreported,
            p.unpriced,
            counts(p.tokens, p.cost_usd)
        )?;
        for point in p.series.iter().take(90) {
            writeln!(
                out,
                "point {} {}",
                point.tokens,
                micros(Some(point.cost_usd))
            )?;
        }
    }
    for m in s.models.iter().take(256) {
        let name = m
            .model
            .as_deref()
            .map(serde_json::to_string)
            .transpose()?
            .unwrap_or_else(|| "~".into());
        writeln!(
            out,
            "model {} {name} {} {} {}",
            serde_json::to_string(&m.harness)?,
            m.replies,
            m.unpriced,
            counts(m.tokens, m.cost_usd)
        )?;
    }
    Ok(())
}

fn main() -> Result<()> {
    let args = env::args().skip(1).take(4).collect::<Vec<_>>();
    let root = Path::new(args.first().context("fixture directory required")?);
    let marker = root.join("synthetic-statistics");
    match args.as_slice() {
        [_] => {
            fs::create_dir(root)?;
            seed(&Store::at(root)?)?;
            fs::File::create_new(marker)?;
        }
        [_, range, now] => {
            ensure!(marker.is_file() && root.join("state.db").is_file());
            let range = match range.as_str() {
                "day" => Range::Day,
                "week" => Range::Week,
                "month" => Range::Month,
                "quarter" => Range::Quarter,
                _ => bail!("unknown statistics range"),
            };
            let s = Store::at(root)?.usage_statistics(range, now.parse()?)?;
            report(&mut std::io::stdout().lock(), &s)?;
        }
        _ => bail!("usage: statistics_reference FIXTURE [RANGE NOW]"),
    }
    Ok(())
}
