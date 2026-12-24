"""Build a private, deterministic probe of the Rust collector and Codex reader."""
import subprocess

from reference import HERE, ROOT, dependencies


def portion(text, start, end):
    assert text.count(start) == text.count(end) == 1, (start, end)
    return text[text.index(start):text.index(end)]


def build(work):
    usage = (ROOT / "src/accounts/usage.rs").read_text()
    codex = (ROOT / "src/accounts/usage/codex.rs").read_text()
    # These routines are private. Keep the Rust validation, selection, freshness,
    # expiration and account projection, replacing only the two ambient inputs.
    reader = portion(usage, "type Report<T>", "pub(super) fn usage_file")
    reader += portion(usage, "struct Reading {", "impl Profile {").replace("pub(super) ", "")
    reader += portion(usage, "fn subscription(", "pub(super) fn summary(")
    clock = portion(reader, "    use std::time::{SystemTime", '    if data.get("offline")')
    reader = reader.replace(clock, "    let now = 1_893_456_000_u64;\n")
    reader += portion(codex, "fn plan(", "fn account(")
    reader += "fn account(profile: &Profile, enabled: bool, signed_in: bool) -> UsageAccount {\n"
    body = portion(codex, "    let mut view = UsageAccount", "impl Store {")
    assert body.count("report(path)") == 1
    # Apply the provider selector before projecting a linked account. Direct
    # single reports take the same path through subscription without a copy.
    reader += body.replace("report(path)", "selected(path, profile)")
    (work / "reader.rs").write_text(reader)
    unit = work / "oracle.rs"
    unit.write_bytes((HERE / "report_reference.rs").read_bytes())
    exe = work / "oracle"
    subprocess.run(["rustc", "--edition=2024", "-Dwarnings", *dependencies(), unit, "-o", exe],
                   check=True, timeout=120)
    return exe
