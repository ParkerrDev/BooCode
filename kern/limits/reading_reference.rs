// Offline projection of one app-server result before cache expiry checks.
use anyhow::{Context, Result, ensure};
use omarchycode::{UsageAccount, UsageWindow};
use serde_json::{Value, json};
use std::{fmt::Write, io::Read, io::Write as _};

include!("reader.rs");

fn invalid(message: &'static str) -> anyhow::Error {
    anyhow::anyhow!(message)
}

fn check(ok: bool, message: &'static str) -> Result<()> {
    ensure!(ok, "{message}");
    Ok(())
}

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let name = args.next().context("name")?;
    let enabled = args.next().context("visibility")? == "1";
    ensure!(args.next().is_none(), "unexpected arguments");
    let mut raw = Vec::new();
    std::io::stdin().take(4_194_305).read_to_end(&mut raw)?;
    ensure!(raw.len() <= 4_194_304, "oversized result");
    let data = reading(&serde_json::from_slice(&raw)?)?;
    let credits = data
        .pointer("/resetCredits/available")
        .and_then(Value::as_u64);
    ensure!(
        credits.is_none_or(|n| i64::try_from(n).is_ok()),
        "credit count"
    );
    let account = UsageAccount {
        name,
        enabled,
        signed_in: true,
        status: "Current".into(),
        plan: field(&data, "tierLabel").map(plan),
        windows: windows(&data),
        credits,
        credit_expires: data
            .pointer("/resetCredits/nextExpiresAt")
            .and_then(Value::as_str)
            .map(str::to_owned),
    };
    let mut output = String::from(
        "table limit_accounts {\n  kind name enabled signed_in plan status credits expires\n",
    );
    let mut windows =
        String::from("}\ntable limit_windows {\n  owner label used minutes reset credit\n");
    row(&mut output, &mut windows, 1, &account)?;
    writeln!(std::io::stdout().lock(), "{output}{windows}}}")?;
    Ok(())
}
