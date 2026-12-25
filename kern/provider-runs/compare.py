#!/usr/bin/env python3
"""Run the Kern provider runner on every transcript and compare its events
with the reference the Rust code produced (see src/provider/kern_reference.rs).

Usage: compare.py [--codex | --grok | --plain] RUNNER [NAME...]
       compare.py --limit RUNNER CODEX_RUNNER [NAME...]
       compare.py --launch DISPATCH [NAME...]
       compare.py --account DISCOVERY [NAME...]
       compare.py --models DISCOVERY [NAME...]
       compare.py --usage DISCOVERY [NAME...]
       compare.py --serde CHECKER

Set KERN_PROVIDER_SEEDS to a list of chunking seeds (default "a b c"):
every transcript runs once per seed, split into different chunks.

Each transcript runs as a fake Claude command line under the runner, with
the prompt and arguments from its .case file. The runner is given the
profile's command, "claude" unless the case names another, and finds it on
a PATH where every such name leads to fake/claude and nothing else is
found, so no real provider can start. It runs in this folder as a watched
turn, as the reference does. The output must match the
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

With --launch the requests under transcripts/launch run in a fresh folder
laid out as src/provider/kern_reference/launch.rs lays it out, with only
the environment it gives, through DISPATCH (dispatch.kn), which starts the
runner P3 would pick from its own folder. The programs are fake/launch, whose report of how each started is appended to
the events, then what is left in BASE/tmp, with the folder written as @BASE@
and the random part of a turn's file folder as XXXXXX. Attached files are
written under BASE/src and given to the runner with --file.

With --account the requests under transcripts/account, with --models
those under transcripts/models, or with --usage those under
transcripts/usage, run through DISCOVERY (discovery.kn) in a
fresh folder laid out as
src/provider/kern_reference/account.rs lays it out, with only the
environment it gives. Every provider command there is fake/launch, which
plays the case's scripts and reports how it started and what it read. Its
report follows the events, with the folder written as @BASE@. A case that
cancels gets P3_CANCEL_FD, closed before the run or once the fake marks
BASE/hung. A model list or a quota reading passes the profile's
arguments after its command.

With --serde, CHECKER (serde_main.kn) reads every text in serde/inputs.jsonl
and must print "ok" or serde_json's message for each, as the Rust reference
in reference/serde.jsonl records P3 reporting it.
"""
import atexit
import concurrent.futures
import json
import os
import re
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
# The fakes' interpreter, found through env, is the only other program there.
PYTHON = "/usr/bin/python3"
os.symlink(PYTHON, os.path.join(BIN, "python3"))
PATH = BIN
# What every runner is told about the request: a watched turn in this folder.
LAUNCH = ["--root", here, "--thread", "1", "--name", "Claude"]
launch = False
account = False
models = False
usage = False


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
        cmd = [runner] + LAUNCH + [os.path.join(here, "fake", "codex")] + case.get("args", CODEX_ARGS)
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
    if account:
        return run_account(runner, name)
    if launch:
        return run_launch(runner, name)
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
    cmd = [runner] + LAUNCH + [case.get("command", "claude")] + case.get("args", [] if is_plain else ["-p"])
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


ODD = "odd \"\\\t \u00e9"
NAMES = ["claude", "codex", "grok", "opencode", "agy", "bs", "plain"]


def layout(base, unlink):
    """The folders, links and programs every launch case starts from."""
    for folder in ["a/sub", "b", "c", ODD, "home", "bin", "tmp"]:
        os.makedirs(os.path.join(base, folder))
    os.symlink("a", os.path.join(base, "link"))
    with open(os.path.join(base, "file"), "w") as f:
        f.write("not a folder\n")
    for name in NAMES:
        os.symlink(os.path.join(here, "fake", "launch"), os.path.join(base, "bin", name))
    os.symlink(PYTHON, os.path.join(base, "bin", "python3"))
    for name, text, mode in [("noexec", "#!/bin/sh\n", 0o644), ("badexec", "not a program\n", 0o755)]:
        path = os.path.join(base, "bin", name)
        with open(path, "w") as f:
            f.write(text)
        os.chmod(path, mode)
    for name in unlink:
        os.remove(os.path.join(base, "bin", name))


def environment(base, case):
    tmp = case.get("tmp", "@BASE@/tmp").replace("@BASE@", base)
    env = {"PATH": base + "/bin", "HOME": base, "TMPDIR": tmp}
    env.update(LANG="C.UTF-8", USER="tester", BS_LEARN="1", FAKE_CANARY="kept",
               OMARCHYCODE_THREAD="77", OMARCHYCODE_ATTACHMENTS="stale", GIT_REFLOG_ACTION="stale",
               CODEX_HOME="stale", CLAUDE_CONFIG_DIR="stale", GROK_HOME="stale",
               OPENAI_API_KEY="placeholder", ANTHROPIC_API_KEY="placeholder", XAI_API_KEY="placeholder")
    return env


def launch_command(dispatch, case, base):
    """The dispatcher, which picks the runner P3 would, and the options
    that describe the request."""
    at = lambda text: text.replace("@BASE@", base)
    watched = case.get("watch", True)
    command, args = case.get("command", "plain"), case.get("args", [])
    cmd = [dispatch]
    for root in case.get("roots", []):
        cmd += ["--root", at(root)]
    if watched:
        cmd += ["--thread", "1"]
    if case.get("delegated"):
        cmd.append("--delegated")
    if case.get("lean"):
        cmd.append("--lean")
    if "home" in case:
        cmd += ["--home", at(case["home"])]
    cmd += ["--name", case.get("name", "Tester")]
    for i, item in enumerate(case.get("files", [])):
        cmd += ["--file", item["name"], sources(base, i, item)]
    if watched and command == "bs":
        own = os.path.join(base, "message")
        with open(own, "wb") as f:
            f.write(case.get("prompt", "Say hello.").encode() * case.get("times", 1))
        cmd += ["--turn", "turn", "--prompt", own]
        if "session" in case and "scope" not in case:
            cmd += ["--session", case["session"]]
    return cmd + [at(command)] + [at(arg) for arg in args]


def sources(base, i, item):
    """Write attached file i under BASE/src, its padding as a hole when
    the fill is zero, and return its path."""
    path = os.path.join(base, "src", str(i))
    os.makedirs(os.path.dirname(path), exist_ok=True)
    head, pad, fill = bytes.fromhex(item["hex"]), item.get("pad", 0), item.get("fill", 0)
    with open(path, "wb") as f:
        f.write(head)
        if fill:
            f.write(bytes([fill]) * pad)
        else:
            f.truncate(len(head) + pad)
    return path


def left(base):
    """What BASE/tmp still holds after a run, as one line, or nothing."""
    top = os.path.join(base, "tmp")
    found = []
    for at, dirs, files in os.walk(top):
        found += [os.path.relpath(os.path.join(at, n), top) for n in dirs + files]
    if not found:
        return []
    return [json.dumps({"left": sorted(found)}, separators=(",", ":"), ensure_ascii=False).encode()]


def run_launch(dispatch, name):
    path = os.path.join(here, "transcripts", "launch", name + ".case")
    with open(path, encoding="utf-8") as f:
        case = json.load(f)
    prompt = case.get("context", "").encode() + case.get("prompt", "Say hello.").encode() * case.get("times", 1)
    with tempfile.TemporaryDirectory() as scratch:
        base = os.path.realpath(scratch)
        layout(base, case.get("unlink", []))
        shutil.copy(path, os.path.join(base, "case.json"))
        for folder in case.get("mkdir", []):
            os.makedirs(os.path.join(base, folder))
        got = subprocess.run(launch_command(dispatch, case, base), input=prompt, env=environment(base, case),
                             capture_output=True, timeout=300)
        report = os.path.join(base, "report.jsonl")
        lines = [digest(line) if len(line) > LONG else line for line in joined(got.stdout.split(b"\n"))[:-1]]
        if os.path.exists(report):
            with open(report, "rb") as f:
                lines += f.read().split(b"\n")[:-1]
        lines += left(base)
        out = b"\n".join(lines + [b""]).replace(base.encode(), b"@BASE@")
        out = re.sub(rb"tasto-files-[A-Za-z0-9]{6}", b"tasto-files-XXXXXX", out)
        alive = survivors(base)
    with open(os.path.join(here, "reference", "launch", name + ".jsonl"), "rb") as f:
        want = f.read()
    if alive:
        return f"{name}: {alive} provider processes outlived the run"
    if got.returncode != 0 or got.stderr or out != want:
        return f"{name}: status {got.returncode}, stderr {got.stderr[:300]!r}\n" + first_difference(want, out)
    return None


def survivors(base):
    """Kill every process whose command line names the case's folder, as
    the fakes run from it, and say how many there were: a run must stop
    every program it started, a provider's own children included."""
    found = 0
    for pid in os.listdir("/proc"):
        if not pid.isdigit():
            continue
        try:
            with open(f"/proc/{pid}/cmdline", "rb") as f:
                cmdline = f.read()
        except OSError:
            continue
        if base.encode() + b"/" in cmdline:
            found += 1
            try:
                os.kill(int(pid), 9)
            except OSError:
                pass
    return found


def account_layout(base, unlink):
    """The folders, link and programs every account case starts from."""
    for folder in ["home", "bin"]:
        os.makedirs(os.path.join(base, folder))
    os.symlink("home", os.path.join(base, "link"))
    with open(os.path.join(base, "file"), "w") as f:
        f.write("not a folder\n")
    for name in ["claude", "codex", "opencode", "grok"]:
        os.symlink(os.path.join(here, "fake", "launch"), os.path.join(base, "bin", name))
    os.symlink(PYTHON, os.path.join(base, "bin", "python3"))
    for name in unlink:
        os.remove(os.path.join(base, "bin", name))


def account_environment(base):
    env = {"PATH": base + "/bin", "HOME": base}
    env.update(LANG="C.UTF-8", USER="tester", FAKE_CANARY="kept",
               CODEX_HOME="stale", CLAUDE_CONFIG_DIR="stale", GROK_HOME="stale")
    for key in ["OPENAI_API_KEY", "ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN",
                "CLAUDE_CODE_OAUTH_TOKEN", "XAI_API_KEY", "CODEX_API_KEY"]:
        env[key] = "placeholder"
    return env


def run_account(program, name):
    kind = "usage" if usage else "models" if models else "account"
    path = os.path.join(here, "transcripts", kind, name + ".case")
    with open(path, encoding="utf-8") as f:
        case = json.load(f)
    with tempfile.TemporaryDirectory() as scratch:
        base = os.path.realpath(scratch)
        account_layout(base, case.get("unlink", []))
        shutil.copy(path, os.path.join(base, "case.json"))
        at = lambda text: text.replace("@BASE@", base)
        cmd = [program]
        if "home" in case:
            cmd += ["--home", at(case["home"])]
        cmd += [case["op"], at(case["command"])] + case.get("args", [])
        env = account_environment(base)
        when = case.get("cancel")
        r, w = os.pipe()
        if when == "before":
            os.close(w)

        def watch():
            hung = os.path.join(base, "hung")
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
            if when:
                env["P3_CANCEL_FD"] = str(r)
            got = subprocess.run(cmd, stdin=subprocess.DEVNULL, env=env, capture_output=True, timeout=600,
                                 pass_fds=(r,) if when else ())
        finally:
            os.close(r)
            if waiter:
                waiter.join()
            elif when != "before":
                os.close(w)
        lines = [digest(line) if len(line) > LONG else line for line in got.stdout.split(b"\n")[:-1]]
        report = os.path.join(base, "report.jsonl")
        if os.path.exists(report):
            with open(report, "rb") as f:
                lines += f.read().split(b"\n")[:-1]
        out = b"\n".join(lines + [b""]).replace(base.encode(), b"@BASE@")
        alive = survivors(base)
    with open(os.path.join(here, "reference", kind, name + ".jsonl"), "rb") as f:
        want = f.read()
    if alive:
        return f"{name}: {alive} provider processes outlived the run"
    if got.returncode != 0 or got.stderr or out != want:
        return f"{name}: status {got.returncode}, stderr {got.stderr[:300]!r}\n" + first_difference(want, out)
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
    global codex, grok, plain, limit, launch, account, models, usage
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
    if argv and argv[0] == "--launch":
        launch = True
        argv = argv[1:]
    if argv and argv[0] == "--account":
        account = True
        argv = argv[1:]
    if argv and argv[0] == "--models":
        account = models = True
        argv = argv[1:]
    if argv and argv[0] == "--usage":
        account = usage = True
        argv = argv[1:]
    runner = argv[0]
    folder = os.path.join(here, "transcripts", "codex" if codex else "grok" if grok else "")
    extension = ".jsonl"
    if plain:
        folder, extension = os.path.join(here, "transcripts", "plain"), ".out"
    if limit:
        folder, extension = os.path.join(here, "transcripts", "limit"), ".case"
    if launch:
        folder, extension = os.path.join(here, "transcripts", "launch"), ".case"
    if account:
        kind = "usage" if usage else "models" if models else "account"
        folder, extension = os.path.join(here, "transcripts", kind), ".case"
    names = argv[1:] or sorted(n[:-len(extension)] for n in os.listdir(folder) if n.endswith(extension))
    seeds = ["-"] if launch or account else os.environ.get("KERN_PROVIDER_SEEDS", "a b c").split()
    jobs = [(n, s) for s in seeds for n in names]
    with concurrent.futures.ThreadPoolExecutor(max_workers=16 if account else 6) as pool:
        failures = [f for f in pool.map(lambda job: run(runner, *job), jobs) if f]
    for f in failures:
        print(f)
    kind = "Codex scripts" if codex else "Grok scripts" if grok else "plain outputs" if plain else "turns ended by the time limit" if limit else "requests" if launch else "model lists" if models else "quota readings" if usage else "account requests" if account else "transcripts"
    print(f"{len(jobs) - len(failures)} of {len(jobs)} runs ({len(names)} {kind}, "
          f"{len(seeds)} chunkings) match the Rust reference")
    sys.exit(1 if failures else 0)


main()
