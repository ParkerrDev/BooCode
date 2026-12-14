// Compiled in a disposable directory with the original Rust report functions.
use anyhow::{Context, Result, ensure};
use omarchycode::{Profile, UsageAccount, UsageWindow};
use serde_json::Value;
use std::{fmt::Write, fs, io::Read, io::Write as _, path::Path};

include!("reader.rs");

fn seconds(stamp: Option<&str>) -> Option<u64> {
    let value =
        time::OffsetDateTime::parse(stamp?, &time::format_description::well_known::Rfc3339).ok()?;
    Some(u64::from(u32::try_from(value.unix_timestamp()).ok()?))
}

fn optional(v: Option<u64>) -> String {
    v.map_or_else(|| "~".to_owned(), |n| n.to_string())
}

fn row(out: &mut String, windows: &mut String, owner: usize, a: &UsageAccount) -> Result<()> {
    let plan = a.plan.as_ref().map(serde_json::to_string).transpose()?;
    writeln!(
        out,
        "  0 {} {} {} {} {} {} {}",
        serde_json::to_string(&a.name)?,
        u8::from(a.enabled),
        u8::from(a.signed_in),
        plan.as_deref().unwrap_or("~"),
        serde_json::to_string(&a.status)?,
        optional(a.credits),
        optional(seconds(a.credit_expires.as_deref()))
    )?;
    for w in a.windows.iter().take(8) {
        writeln!(
            windows,
            "  {owner} {} {:.0} {} {} 0",
            serde_json::to_string(&w.label)?,
            w.used.abs(),
            optional(w.minutes),
            optional(seconds(w.resets_at.as_deref()))
        )?;
    }
    Ok(())
}

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let mut output = String::from(
        "table limit_accounts {\n  kind name enabled signed_in plan status credits expires\n",
    );
    let mut windows =
        String::from("}\ntable limit_windows {\n  owner label used minutes reset credit\n");
    for owner in 1..=32 {
        let Some(name) = args.next() else { break };
        let enabled = args.next().context("visibility")? == "1";
        let signed = args.next().context("reported sign-in")? == "1";
        let selector = args.next().context("selection")?;
        let file = args.next().context("report")?;
        let p = Profile {
            name,
            command: "codex".into(),
            args: Vec::new(),
            home: (selector != "active").then(std::path::PathBuf::new),
            usage_account: selector.strip_prefix("id:").map(str::to_owned),
            usage_file: (file != "-").then(|| file.into()),
        };
        row(
            &mut output,
            &mut windows,
            owner,
            &account(&p, enabled, signed),
        )?;
    }
    ensure!(args.next().is_none(), "too many reference inputs");
    writeln!(std::io::stdout().lock(), "{output}{windows}}}")?;
    Ok(())
}
