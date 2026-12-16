#!/usr/bin/env python3
"""Run the Kern provider runner on every transcript and compare its events
with the reference the Rust code produced (see src/provider/kern_reference.rs).

Usage: compare.py RUNNER [NAME...]

Set KERN_PROVIDER_SEEDS to a list of chunking seeds (default "a b c"):
every transcript runs once per seed, split into different chunks.

Each transcript runs as a fake Claude command line under the runner, with
the prompt and arguments from its .case file. The output must match the
reference byte for byte, except that a string longer than 4096 bytes is
compared by its length and FNV-1a hash, as the reference stores it.
"""
import concurrent.futures
import json
import os
import subprocess
import sys
import tempfile
import threading
import time

here = os.path.dirname(os.path.abspath(__file__))
LONG = 4096


def fnv(data):
    h = 0xCBF29CE484222325
    for b in data:
        h = ((h ^ b) * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    return h


def digest(line):
    obj = json.loads(line)
    changed = False
    for key, value in obj.items():
        if isinstance(value, str) and len(value.encode()) > LONG:
            raw = value.encode()
            obj[key] = f"@digest bytes={len(raw)} fnv1a64={fnv(raw):016x}"
            changed = True
    return json.dumps(obj, ensure_ascii=False, separators=(",", ":")).encode() if changed else line


def run(runner, name, seed):
    transcript = os.path.join(here, "transcripts", name + ".jsonl")
    case = {}
    if os.path.exists(transcript[:-6] + ".case"):
        with open(transcript[:-6] + ".case", encoding="utf-8") as f:
            case = json.load(f)
    prompt = case.get("prompt", "Say hello.").encode() * case.get("times", 1)
    env = dict(os.environ, FAKE_TRANSCRIPT=transcript, FAKE_SEED=seed)
    cmd = [runner, os.path.join(here, "fake", "claude")] + case.get("args", ["-p"])
    if "cancel" in case:
        got = cancelled(cmd, prompt, env, case["cancel"])
    else:
        got = subprocess.run(cmd, input=prompt, env=env, capture_output=True, timeout=300)
    with open(os.path.join(here, "reference", name + ".jsonl"), "rb") as f:
        want = f.read()
    lines = [digest(line) if len(line) > LONG else line for line in got.stdout.split(b"\n")]
    out = b"\n".join(lines)
    if got.returncode != 0 or got.stderr or out != want:
        return f"{name} (seed {seed}): status {got.returncode}, stderr {got.stderr[:300]!r}\n" + first_difference(want, out)
    return None


def cancelled(cmd, prompt, env, when):
    """Run with a cancel pipe: its write end closes before the run starts
    ("before") or once the fake has written everything and waits ("hung"),
    after the same pause the Rust reference allows."""
    with tempfile.TemporaryDirectory() as scratch:
        hung = os.path.join(scratch, "hung")
        r, w = os.pipe()
        env = dict(env, P3_CANCEL_FD=str(r), FAKE_HUNG=hung)
        if when == "before":
            os.close(w)

        def watch():
            for _ in range(3000):
                if os.path.exists(hung):
                    time.sleep(0.3)
                    break
                time.sleep(0.01)
            os.close(w)

        waiter = threading.Thread(target=watch) if when == "hung" else None
        if waiter:
            waiter.start()
        try:
            got = subprocess.run(cmd, input=prompt, env=env, capture_output=True, timeout=300, pass_fds=(r,))
        finally:
            os.close(r)
            if waiter:
                waiter.join()
    return got


def first_difference(want, got):
    w, g = want.split(b"\n"), got.split(b"\n")
    for i in range(max(len(w), len(g))):
        a = w[i] if i < len(w) else b"<missing>"
        b = g[i] if i < len(g) else b"<missing>"
        if a != b:
            return f"  line {i + 1}\n  want {a[:400]!r}\n  got  {b[:400]!r}"
    return "  identical lines"


def main():
    runner = sys.argv[1]
    names = sys.argv[2:] or sorted(n[:-6] for n in os.listdir(os.path.join(here, "transcripts")) if n.endswith(".jsonl"))
    seeds = os.environ.get("KERN_PROVIDER_SEEDS", "a b c").split()
    jobs = [(n, s) for s in seeds for n in names]
    with concurrent.futures.ThreadPoolExecutor(max_workers=6) as pool:
        failures = [f for f in pool.map(lambda job: run(runner, *job), jobs) if f]
    for f in failures:
        print(f)
    print(f"{len(jobs) - len(failures)} of {len(jobs)} runs ({len(names)} transcripts, "
          f"{len(seeds)} chunkings) match the Rust reference")
    sys.exit(1 if failures else 0)


main()
