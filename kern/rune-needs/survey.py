#!/usr/bin/env python3
"""Count desktop Rust files mentioning Rune paths and matching method names.

Usage: python3 -B kern/rune-needs/survey.py [RUNE_CHECKOUT] > kern/rune-needs/usage.txt

RUNE_CHECKOUT is Rune at the desktop's pinned revision. Without it, only the
paths named after `rune::` and `rune_kit_core::` are counted.
"""
import collections
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
DESKTOP = ROOT / "desktop" / "src"
PATH = re.compile(r"\b(rune(?:_kit_core)?)::((?:[A-Za-z_]\w*::)*[A-Za-z_]\w*)")
USE = re.compile(r"use\s+(rune(?:_kit_core)?)::(\{[^;]*\}|[^;]+);", re.S)
CALL = re.compile(r"\.\s*([a-z_]\w*)\s*(?:::<[^>]*>)?\(")
DEFINED = re.compile(r"pub fn ([a-z_]\w*)")


def sources():
    return sorted(DESKTOP.rglob("*.rs"))


def paths():
    files = collections.defaultdict(set)
    for path in sources():
        text = path.read_text()
        name = path.relative_to(DESKTOP).as_posix()
        for match in USE.finditer(text):
            for word in re.findall(r"[A-Za-z_]\w*", match.group(2)):
                if word not in ("self", "super", "crate"):
                    files[f"{match.group(1)}::{word}"].add(name)
        for match in PATH.finditer(text):
            files[f"{match.group(1)}::{match.group(2)}"].add(name)
    return files


def builders(checkout):
    """Public methods defined by Rune's element modules, by name."""
    names = set()
    for folder in ("crates/rune/src/el", "crates/rune-edit/src", "crates/rune/src/runtime"):
        for path in (checkout / folder).rglob("*.rs"):
            if not path.name.endswith("_tests.rs"):
                names.update(DEFINED.findall(path.read_text(errors="replace")))
    files = collections.defaultdict(set)
    for path in sources():
        name = path.relative_to(DESKTOP).as_posix()
        for match in CALL.finditer(path.read_text()):
            if match.group(1) in names:
                files[match.group(1)].add(name)
    return files


def is_sample(name):
    return name == "samples.rs" or name.startswith("samples/")


def report(title, files):
    print(f"# {title} (all files, outside samples, samples, name)")
    for key, where in sorted(files.items(), key=lambda kv: (-len(kv[1]), kv[0])):
        samples = sum(map(is_sample, where))
        print(f"{len(where):4} {len(where)-samples:4} {samples:4} {key}")


def main():
    files = sources()
    samples = sum(is_sample(path.relative_to(DESKTOP).as_posix()) for path in files)
    print("# Desktop Rust files (all, outside samples, samples)")
    print(f"{len(files):4} {len(files)-samples:4} {samples:4}")
    print()
    report("Rune paths", paths())
    if len(sys.argv) > 1:
        print()
        report("Rune builder and runtime methods", builders(pathlib.Path(sys.argv[1])))


if __name__ == "__main__":
    main()
