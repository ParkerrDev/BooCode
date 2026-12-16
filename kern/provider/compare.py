#!/usr/bin/env python3
"""Run the Kern provider runner on every transcript and compare its events
with the reference the Rust code produced (see src/provider/kern_reference.rs).

Usage: compare.py [--codex | --grok | --plain] RUNNER [NAME...]
       compare.py --limit RUNNER CODEX_RUNNER [NAME...]
       compare.py --serde CHECKER

Set KERN_PROVIDER_SEEDS to a list of chunking seeds (default "a b c"):
every transcript runs once per seed, split into different chunks.

Each transcript runs as a fake Claude command line under the runner, with
the prompt and arguments from its .case file. The runner is given the
profile's command, "claude" unless the case names another, and finds it on
a PATH where every such name leads to fake/claude. The output must match the
reference byte for byte, except that a string longer than 4096 bytes is
compared by its length and FNV-1a hash, as the reference stores it.

With --codex the scripts under transcripts/codex run as a fake Codex app
server. Its log of the request lines the runner sent is appended as "sent"
events, with the project folder written as @ROOT@, as the reference does.
A script whose case has "kern": "refuse" must instead end with status 2
and a message.

With --grok the scripts under transcripts/grok run the same way as Grok's
stdio agent, each with the profile arguments its case gives.

With --plain the outputs under transcripts/plain run as command lines that
are not stream-json, and consecutive text events are joined on both sides.

With --limit the turns under transcripts/limit run until the time limit
ends them: the Codex case under CODEX_RUNNER, the others under RUNNER. The
runners are test builds whose hour is a few seconds; the message still names
the hour, as the reference records it after a real one.

With --serde, CHECKER (serde_main.kn) reads every text in serde/inputs.jsonl
and must print "ok" or serde_json's message for each, as the Rust reference
in reference/serde.jsonl records P3 reporting it.
"""
import atexit
import concurrent.futures
import json
import os
import shutil
import subprocess
import sys
import tempfile
import threading
import time

here = os.path.dirname(os.path.realpath(__file__))
LONG = 4096
CODEX_ARGS = ["exec", "--skip-git-repo-check", "--sandbox", "workspace-write", "-"]
codex = False
grok = False
plain = False
limit = False
# The runner finds a profile's command on PATH, as P3 does, so every name a
# case uses leads to the Claude fake.
BIN = tempfile.mkdtemp(prefix="kern-provider-bin.")
atexit.register(shutil.rmtree, BIN, True)
for command in ["claude", "agent", "opencode", "codex", "grok", "agy", "bs"]:
    os.symlink(os.path.join(here, "fake", "claude"), os.path.join(BIN, command))
PATH = BIN + os.pathsep + os.environ.get("PATH", "")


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


def sent(log):
    """The request lines the fake logged, as the reference writes them."""
    lines = []
    if not os.path.exists(log):
        return lines
    folder = json.dumps(here, ensure_ascii=False)[1:-1]
    with open(log, "rb") as f:
        for raw in f.read().decode().split("\n")[:-1]:
            text = raw.replace(folder, "@ROOT@")
            data = text.encode()
            if len(data) > LONG:
                text = f"@digest bytes={len(data)} fnv1a64={fnv(data):016x}"
            lines.append(json.dumps({"event": "sent", "text": text}, ensure_ascii=False, separators=(",", ":")).encode())
    return lines


def run_codex(runner, name, seed, kind="codex"):
    script = os.path.join(here, "transcripts", kind, name + ".jsonl")
    case = {}
    if os.path.exists(script[:-6] + ".case"):
        with open(script[:-6] + ".case", encoding="utf-8") as f:
            case = json.load(f)
    prompt = case.get("prompt", "Say hello.").encode() * case.get("times", 1)
    with tempfile.TemporaryDirectory() as scratch:
        log = os.path.join(scratch, "requests")
        env = dict(os.environ, FAKE_TRANSCRIPT=script, FAKE_SEED=seed, FAKE_LOG=log)
        cmd = [runner, here, os.path.join(here, "fake", "codex")] + case.get("args", CODEX_ARGS)
        if case.get("cancel") in ("before", "hung"):
            got = cancelled(cmd, prompt, env, case["cancel"])
        else:
            got = subprocess.run(cmd, input=prompt, env=env, capture_output=True, timeout=300)
        requests = sent(log)
    if case.get("kern") == "refuse":
        if got.returncode != 2 or not got.stderr:
            return f"{name} (seed {seed}): expected a refusal, got status {got.returncode}, stderr {got.stderr[:300]!r}"
        return None
    with open(os.path.join(here, "reference", kind, name + ".jsonl"), "rb") as f:
        want = f.read()
    lines = [digest(line) if len(line) > LONG else line for line in got.stdout.split(b"\n")]
    out = b"\n".join(lines[:-1] + requests + [b""]) if lines and lines[-1] == b"" else b"\n".join(lines)
    if got.returncode != 0 or got.stderr or out != want:
        return f"{name} (seed {seed}): status {got.returncode}, stderr {got.stderr[:300]!r}\n" + first_difference(want, out)
    return None


def joined(lines):
    """Join consecutive text events, as the reference does, because where a
    read splits plain output depends on the pipe's timing."""
    out = []
    pending = None
    for line in lines:
        if line.startswith(b'{"event":"text"'):
            text = json.loads(line)["text"]
            pending = text if pending is None else pending + text
            continue
        if pending is not None:
            out.append(json.dumps({"event": "text", "text": pending}, ensure_ascii=False, separators=(",", ":")).encode())
            pending = None
        out.append(line)
    return out


def run(runner, name, seed):
    if codex:
        return run_codex(runner, name, seed)
    if grok:
        return run_codex(runner, name, seed, "grok")
    if limit:
        return run_limit(runner, name, seed)
    folder = os.path.join(here, "transcripts", "plain") if plain else os.path.join(here, "transcripts")
    transcript = os.path.join(folder, name + (".out" if plain else ".jsonl"))
    return run_case(runner, name, seed, transcript, plain)


def run_limit(runners, name, seed):
    folder = os.path.join(here, "transcripts", "limit")
    with open(os.path.join(folder, name + ".case"), encoding="utf-8") as f:
        case = json.load(f)
    if case.get("command") == "codex":
        return run_codex(runners[1], name, seed, "limit")
    out = os.path.join(folder, name + ".out")
    transcript = out if os.path.exists(out) else os.path.join(folder, name + ".jsonl")
    return run_case(runners[0], name, seed, transcript, transcript == out, "limit")


def run_case(runner, name, seed, transcript, is_plain, kind=None):
    case = {}
    if os.path.exists(os.path.splitext(transcript)[0] + ".case"):
        with open(os.path.splitext(transcript)[0] + ".case", encoding="utf-8") as f:
            case = json.load(f)
    prompt = case.get("prompt", "Say hello.").encode() * case.get("times", 1)
    env = dict(os.environ, FAKE_TRANSCRIPT=transcript, FAKE_SEED=seed, PATH=PATH)
    cmd = [runner, case.get("command", "claude")] + case.get("args", [] if is_plain else ["-p"])
    if case.get("cancel") in ("before", "hung"):
        got = cancelled(cmd, prompt, env, case["cancel"])
    else:
        got = subprocess.run(cmd, input=prompt, env=env, capture_output=True, timeout=300)
    if kind is None:
        kind = "plain" if is_plain else ""
    reference = os.path.join(here, "reference", kind, name + ".jsonl")
    with open(reference, "rb") as f:
        want = f.read()
    lines = got.stdout.split(b"\n")
    if is_plain:
        lines = joined(lines)
    lines = [digest(line) if len(line) > LONG else line for line in lines]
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


def serde(checker):
    """Compare the serde_json message check with reference/serde.jsonl."""
    with open(os.path.join(here, "serde", "inputs.jsonl"), encoding="utf-8") as f:
        texts = [json.loads(line) for line in f]
    with open(os.path.join(here, "reference", "serde.jsonl"), encoding="utf-8") as f:
        expected = [json.loads(line) for line in f]
    if len(texts) != len(expected):
        sys.exit("serde/inputs.jsonl and reference/serde.jsonl differ in length")
    framed = b"".join(str(len(t.encode())).encode() + b"\n" + t.encode() for t in texts)
    done = subprocess.run([checker], input=framed, capture_output=True, timeout=120)
    got = done.stdout.decode().split("\n")[:-1]
    if done.returncode != 0 or len(got) != len(texts):
        sys.exit(f"the checker failed: status {done.returncode}, {done.stderr.decode()!r}")
    failures = 0
    for text, want, line in zip(texts, expected, got):
        have = "ok" if line == "ok" else "Invalid JSON: " + line
        if have != want:
            failures += 1
            if failures <= 20:
                print(f"{text[:200]!r}: expected {want!r}, got {have!r}")
    print(f"{len(texts) - failures} of {len(texts)} texts get serde_json's message")
    sys.exit(1 if failures else 0)


def main():
    global codex, grok, plain, limit
    argv = sys.argv[1:]
    if argv and argv[0] == "--serde":
        serde(argv[1])
    if argv and argv[0] == "--codex":
        codex = True
        argv = argv[1:]
    if argv and argv[0] == "--grok":
        grok = True
        argv = argv[1:]
    if argv and argv[0] == "--plain":
        plain = True
        argv = argv[1:]
    if argv and argv[0] == "--limit":
        limit = True
        argv = [(argv[1], argv[2])] + argv[3:]
    runner = argv[0]
    folder = os.path.join(here, "transcripts", "codex" if codex else "grok" if grok else "")
    extension = ".jsonl"
    if plain:
        folder, extension = os.path.join(here, "transcripts", "plain"), ".out"
    if limit:
        folder, extension = os.path.join(here, "transcripts", "limit"), ".case"
    names = argv[1:] or sorted(n[:-len(extension)] for n in os.listdir(folder) if n.endswith(extension))
    seeds = os.environ.get("KERN_PROVIDER_SEEDS", "a b c").split()
    jobs = [(n, s) for s in seeds for n in names]
    with concurrent.futures.ThreadPoolExecutor(max_workers=6) as pool:
        failures = [f for f in pool.map(lambda job: run(runner, *job), jobs) if f]
    for f in failures:
        print(f)
    kind = "Codex scripts" if codex else "Grok scripts" if grok else "plain outputs" if plain else "turns ended by the time limit" if limit else "transcripts"
    print(f"{len(jobs) - len(failures)} of {len(jobs)} runs ({len(names)} {kind}, "
          f"{len(seeds)} chunkings) match the Rust reference")
    sys.exit(1 if failures else 0)


main()
