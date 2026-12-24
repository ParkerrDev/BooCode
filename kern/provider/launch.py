"""Send native launch records and compare the child's observations to Rust."""
from difflib import unified_diff
from pathlib import Path
from struct import pack, unpack_from
from tempfile import TemporaryFile
import subprocess
import sys

HERE = Path(__file__).resolve().parent
RUN = Path(sys.argv[1]).resolve()
BASE = RUN.parent / "launch"
ROOTS = [BASE / "work area", BASE / 'other "π" \\dir', BASE / "third"]
HOME = BASE / "home π"
STAGED = BASE / "tasto-files-fixture"
PROMPT = 'Test "π" \\path\r\nnext\t🦀'
MODEL = "team/v1.2:abc_3-4#x@y+z"
CASES = ("plain", "model", "multi", "lean", "fast", "full", "minimal", "override",
         "files", "effortconflict", "tierconflict", "space", "persistent",
         "nomodel", "invalid", "traversal", "unsupported", "missinghome", "blank")


def stage():
    files = []
    for i, (name, mime, data) in enumerate([
        ('note "π".txt', "text/plain", b"draft"),
        ("example.png", "image/png", b"\x89PNG\r\n\x1a\n"),
        ("frame.avif", "image/avif", b"0000ftypavif"),
        ("photo.jpg", "image/jpeg", b"\xff\xd8\xff"),
        ("raw.bin", "application/octet-stream", b"\0"),
        ("icon.gif", "image/gif", b"GIF89a"),
        ("last.webp", "image/webp", b"RIFF0000WEBP"),
    ]):
        path = STAGED / f"file-{i}{Path(name).suffix}"
        path.write_bytes(data)
        files.append((name, mime, path, len(data)))
    return files


def raw(value):
    return value if isinstance(value, bytes) else str(value).encode()


def packet(*, version=1, flags=0, thread=17, roots=ROOTS[:1], files=(),
           model="", effort="", home="", prompt=PROMPT):
    fields = list(map(raw, (model, effort, home, prompt)))
    parts = [pack("<IIqIIIIII", version, flags, thread, len(roots), len(files),
                  *map(len, fields)), *fields]
    for root in map(raw, roots):
        parts.extend([pack("<I", len(root)), root])
    for name, mime, path, size in files:
        body = list(map(raw, (name, mime, path)))
        parts.extend([pack("<IIII", *map(len, body), size), *body])
    return b"".join(parts)


def launch(provider, data, child=HERE / "launch_fixture.py"):
    # Sentinels detect accidental inheritance, including another provider's home.
    env = dict(GROK_HOME="unused", CODEX_HOME="unused", CLAUDE_CONFIG_DIR="unused", OMARCHYCODE_ATTACHMENTS="unused")
    return subprocess.run([RUN, provider, child, "5000"], input=data, env=env,
                          cwd=BASE, capture_output=True, timeout=8)


def compare(provider, case, files, reference):
    model = {"model": MODEL, "combined": MODEL, "full": MODEL, "minimal": MODEL, "override": "override",
             "effortconflict": "x/model_reasoning_effort-v", "tierconflict": "x/service_tier-v",
             "space": "one two", "persistent": MODEL,
             "invalid": "--bad", "traversal": "m..v", "unsupported": MODEL}.get(case, "")
    effort = {"full": "xhigh", "minimal": "minimal", "nomodel": "high",
              "effortconflict": "high", "persistent": "persistent", "unsupported": "unknown"}.get(case, "")
    home = {"full": HOME, "missinghome": BASE / "absent"}.get(case, "")
    lean = case in ("full", "lean")
    fast = case in ("fast", "tierconflict") or (case == "full" and provider == "codex")
    data = packet(flags=lean + 2 * fast, model=model, effort=effort, home=home,
                  roots=ROOTS if case in ("full", "multi", "combined") else ROOTS[:1],
                  files=files if case in ("full", "files", "combined") else (),
                  prompt=" \t" if case == "blank" else PROMPT)
    result = launch(provider, data)
    expected = reference.read_bytes()
    code = 1 if expected.startswith(b"failed ") else 0
    if (result.stdout, result.stderr, result.returncode) != (expected, b"", code):
        diff = unified_diff(expected.decode().splitlines(True),
                            result.stdout.decode(errors="replace").splitlines(True), "Rust", "Kern")
        raise AssertionError(f"{reference.name} expected exit {code}, got {result.returncode} "
                             f"{result.stderr[:500]!r}\n{''.join(diff)[:3000]}")


def sparse(name, mime, size):
    path = STAGED / name
    with path.open("xb") as f:
        f.truncate(size)
    return name, mime, path, size


def malformed(files):
    link = BASE / "link"
    link.symlink_to(BASE)
    name, mime, path, size = files[0]
    one = packet(files=files[:1])
    image = sparse("image.jpg", "image/jpeg", 10 << 20)
    blob = sparse("blob.bin", "application/octet-stream", 50 << 20)
    large = sparse("large.png", "image/png", (10 << 20) + 1)
    huge = sparse("huge.bin", "application/octet-stream", (50 << 20) + 1)
    return {
        "header": one[:39], "version": packet(version=2), "flags": packet(flags=4),
        "thread": packet(thread=0), "negative": packet(thread=-1),
        "empty": packet(roots=[]), "too many roots": packet(roots=ROOTS * 11),
        "duplicate": packet(roots=ROOTS + ROOTS[:1]), "missing": packet(roots=[BASE / "absent"]),
        "relative": packet(roots=["work area"]), "file root": packet(roots=[path]),
        "symlink": packet(roots=[link / "work area"]), "dot": packet(roots=[f"{BASE}/./third"]),
        "nul root": packet(roots=[raw(BASE) + b"\0"]), "root length": packet()[:-len(raw(ROOTS[0]))-1],
        "root text": packet()[:-1], "nul": packet(prompt="a\0b"), "utf8": packet(prompt=b"\xff"),
        "oversize": packet(prompt="x" * 131073), "bad model": packet(model=b"\xff"),
        "long field": packet(effort="x" * 4097), "too many files": packet(files=files[:1] * 101),
        "file header": one[:len(packet()) + 15], "file text": one[:-1],
        "name": packet(files=[("../a", mime, path, size)]),
        "control": packet(files=[("a\nb", mime, path, size)]),
        "mime": packet(files=[(name, "bogus", path, size)]),
        "suffix": packet(files=[(name, "image/png", path, size)]),
        "large image": packet(files=[large]), "large file": packet(files=[huge]),
        "image total": packet(files=[image] * 9), "file total": packet(files=[blob] * 11),
        "size": packet(files=[(name, mime, path, size + 1)]),
        "directory": packet(files=[(name, mime, BASE, size)]),
        "file symlink": packet(files=[(name, mime, link / STAGED.name / path.name, size)]),
    }


def boundaries():
    roots = [ROOTS[0]]
    for i in range(1, 32):
        root = BASE / f"folder {i}"
        root.mkdir()
        roots.append(root)
    files = []
    for i in range(100):
        path = STAGED / f"limit-{i}.txt"
        path.touch()
        files.append(("π" * 125 + '"' + ".txt", "text/plain", path, 0))
    for provider in ("claude", "codex", "grok", "opencode"):
        model, effort = ("a/" + "x"*190, "") if provider == "opencode" else ("x"*192, "max")
        data = packet(model=model, effort=effort, roots=roots, files=files, prompt="\x01" * 131072)
        result = launch(provider, data)
        if result.returncode or result.stderr or not result.stdout.endswith(b"idle\n"):
            raise AssertionError(f"{provider} limits: {result.returncode} {result.stdout[:500]!r} {result.stderr!r}")
        for token in [b"folder 31", b"limit-99.txt", model.encode(), effort.encode(), b"\\x01" * 131072]:
            if token not in result.stdout:
                raise AssertionError(f"{provider} truncated {token[:16]!r}")
        cancelled = launch(provider, packet(roots=ROOTS, files=files[:1]) + b"!")
        if (cancelled.returncode, cancelled.stdout, cancelled.stderr) != (130, b"stopped\n", b""):
            raise AssertionError(cancelled)


def invalid(files):
    marker = BASE / "started"
    child = BASE / "sentinel"
    child.write_text(f"#!/usr/bin/python3 -I\nfrom pathlib import Path\nPath({str(marker)!r}).touch()\n")
    child.chmod(0o700)
    cases = malformed(files)
    for case, data in cases.items():
        result = launch("codex", data, child)
        if (result.returncode, result.stdout, result.stderr) != (64, b"", b"") or marker.exists():
            raise AssertionError(f"{case} launched={marker.exists()} {result}")
    long_model = launch("claude", packet(model="x" * 193), child)
    if (long_model.returncode, long_model.stdout, long_model.stderr) != (
            1, b"failed Enter a single provider model ID\n", b"") or marker.exists():
        raise AssertionError(long_model)
    # A stalled writer cannot keep the launch blocked indefinitely.
    with subprocess.Popen([RUN, "claude", child, "100"], env={}, stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, stderr=subprocess.PIPE) as proc:
        proc.stdin.write(packet()[:10])
        proc.stdin.flush()
        if proc.wait(timeout=3) != 64 or proc.stdout.read() or proc.stderr.read() or marker.exists():
            raise AssertionError("stalled launch")
    return len(cases) + 2


def preview_traces():
    cases = [
        ("opencode", "split", ["π🦀", "\n\n", "next\nline"]),
        ("opencode", "tools", ["final"]),
        ("claude", "split", ["π", "draft\n"]),
        ("claude", "tools", []),
        ("claude", "missing", ["draft only"]),
        ("codex", "live", ["preview"]),
        ("codex", "approval", []),
        ("codex", "tools", []),
        ("grok", "complete", ["I'll read the file.", "exact", " reply"]),
        ("grok", "permission", ["I need to edit a file.", "declined"]),
        ("grok", "foreign", ["only", " this 🦀"]),
    ]
    for provider, case, deltas in cases:
        root = BASE / provider / case
        root.mkdir(parents=True)
        child = HERE / ("grok_fixture.py" if provider == "grok" else "fixture.py")
        if provider == "opencode":
            child = HERE / "opencode_fixture.py"
        data = packet(roots=[root], prompt=case + ' "π"\n')
        p = subprocess.run([RUN, provider, child, "5000", "--preview"], input=data, env={},
                           cwd=BASE, capture_output=True, timeout=8)
        path = HERE / "reference" / f"{provider}-{case}.out"
        if provider == "opencode":
            path = HERE / "reference/opencode/streams" / f"{case}.out"
        trace = path.read_bytes()
        assert (p.returncode, p.stdout) == (int(case == "missing"), trace), (provider, case, p)
        expected = bytearray()
        offset = 0
        for text in deltas:
            body = text.encode()
            expected.extend(pack("<II", offset, len(body)) + body)
            offset += len(body)
        assert p.stderr == expected, (provider, case, p.stderr)
    print(f"ok   preview ({len(cases)} unchanged Rust traces, only assistant deltas)")


def preview_limits():
    child = BASE / "deltas"
    child.write_text("""#!/usr/bin/python3 -I
import json
import sys
case = sys.stdin.read()
texts = ["a" * 4087 + "🦀" + "b" * 70000] if case == "bytes" else ["π"] * 513
if case == "desktop":
    texts = ["a" * 4095 + "b"] * 511 + ["z" * 4092 + "🦀"]
for text in texts:
    print(json.dumps(dict(type="stream_event", event=dict(delta=dict(type="text_delta", text=text)))))
print('{"type":"result","subtype":"success","result":"confirmed"}')
""")
    child.chmod(0o700)
    for case, expected in (("bytes", "a" * 4087 + "🦀" + "b" * (65536-4091)), ("frames", "π" * 512),
                           ("desktop", ("a"*4095+"b")*511+"z"*4092+"🦀")):
        option = "--desktop" if case == "desktop" else "--preview"
        limit = 2097152 + 1025*8 if case == "desktop" else 69632
        # A file gives deterministic writable polls throughout the cap test.
        with TemporaryFile(dir=BASE) as sink:
            p = subprocess.run([RUN, "claude", child, "5000", option], input=packet(prompt=case),
                               env={}, cwd=BASE, stdout=subprocess.PIPE, stderr=sink, timeout=8)
            assert p.returncode == 0 and p.stdout.endswith(b"confirmed 9:confirmed\nidle\n")
            sink.seek(0)
            raw = sink.read(limit+1)
        assert len(raw) <= limit
        pos = 0
        prefix = bytearray()
        while pos < len(raw):
            offset, size = unpack_from("<II", raw, pos)
            pos += 8
            assert offset == len(prefix) and 1 <= size <= 4088 and pos + size <= len(raw)
            part = raw[pos:pos+size]
            part.decode("utf-8")
            prefix.extend(part)
            pos += size
        assert prefix == expected.encode(), (case, len(prefix))
    print("ok   preview (UTF-8 frame boundary, compact caps and full 2 MiB desktop reply)")


BASE.mkdir()
for folder in [*ROOTS, HOME, STAGED]:
    folder.mkdir()
files = stage()
folder = HERE / "reference" / "launch"
references = {(p, case): folder / f"{p}-{case}.out" for p in ("claude", "codex", "grok") for case in CASES}
if set(references.values()) != set(folder.iterdir()):
    raise SystemExit("launch cases and reference files disagree")
for (provider, case), reference in references.items():
    compare(provider, case, files, reference)
opencode = sorted((HERE / "reference/opencode/launch").glob("*.out"))
assert len(opencode) == 14
for reference in opencode:
    compare("opencode", reference.stem, files, reference)
print(f"ok   OpenCode ({len(opencode)} Rust launches)")
boundaries()
print(f"ok   launch ({len(references)} Rust traces, {invalid(files)} invalid records, limits, cancellation)")
preview_traces()
preview_limits()
