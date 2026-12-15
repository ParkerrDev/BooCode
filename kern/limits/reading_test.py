"""Raw synthetic result objects only. No app-server, profile, clock or desktop."""
import json
from pathlib import Path
import subprocess
import sys

from reading_oracle import HERE, build

CAP = 4_194_304
NAME = 'Café "A"\\B'
ARGS = (NAME, "0")
FROZEN = HERE / "reference/reading.out"


def encode(data):
    return json.dumps(data, separators=(",", ":")).encode()


def credit(expires):
    return {"status": "available", "expiresAt": expires, "id": "PRIVATE"}


def result(primary=None, secondary=None, plan=None, **bank):
    return encode({"rateLimits": {"planType": plan, "primary": primary, "secondary": secondary},
                   "rateLimitResetCredits": bank, "accountId": "PRIVATE"})


def samples():
    yield result({"usedPercent": 0, "windowDurationMins": 300, "resetsAt": 0},
                 {"usedPercent": 100, "windowDurationMins": 10080, "resetsAt": 4294967295},
                 "prolite", availableCount=3, credits=[credit(34), {"status": "spent", "expiresAt": 1},
                                                       credit(12), credit("2"), None])
    yield result(availableCount=0)
    yield result({"usedPercent": 57.5, "windowDurationMins": 0, "resetsAt": -1},
                 {"usedPercent": 0.5, "resetsAt": 4294967296}, "new_2", credits=[credit(0)])
    yield result({"usedPercent": -1}, {"usedPercent": 3.5, "windowDurationMins": 525600},
                 "PRIVATE!", availableCount=2**63-1, credits=[credit(-1), credit(3)])
    yield result({"usedPercent": 99.99, "windowDurationMins": 525601},
                 {"usedPercent": 4, "windowDurationMins": 2**64-1},
                 "edu", availableCount=1, credits=[None] * 127 + [credit(99), credit(1)])
    yield result({"usedPercent": "3"}, {"usedPercent": 2.49, "resetsAt": 1.0},
                 "A" * 48, availableCount=False, credits=[credit(4294967296)])
    yield (br' {"rate\u004cimits":{"primary":{"usedPercent":1e2},"planType":"p\u0072o"},'
           br'"details":{"id":"PRIVATE\ud83c\udf0d"}} ')


def invoke(exe, raw, args=ARGS, ok=True, native=True):
    p = subprocess.run([exe, *args], cwd=exe.parent, input=raw, capture_output=True,
                       env={}, timeout=10)
    assert b"PRIVATE" not in p.stdout + p.stderr
    if ok:
        assert p.returncode == 0 and not p.stderr, (raw[:160], p.stderr)
    else:
        assert p.returncode > 0 and not p.stdout, (raw[:160], p.stdout)
        if native:
            assert p.stderr == b"invalid limits result\n", p.stderr
    return p.stdout


def rejected():
    good = result(availableCount=0)
    yield from (b"", b"  ", b"null", b"[]", b"{}", b"[" + good + b"]",
                b'{"result":' + good + b'}', good + good, good[:-1], good + b"\0",
                b'{"rateLimitResetCredits":{"availableCount":2}}',
                b'{"rateLimits":[],"rateLimitResetCredits":{"availableCount":0}}',
                b'{"rateLimits":{"primary":{"usedPercent":0}},"rateLimits":null}',
                result(plan="pro", credits=[credit(3)]),
                result({"usedPercent": 100.01}, {"usedPercent": -0.01}),
                result({"usedPercent": 0}, availableCount=2**63))
    for value in (False, True, "1", None, [], {}, -1, 1.0, 2**64):
        yield result({"usedPercent": "0"}, availableCount=value)
    for bad in (b'"\xff"', br'"\uD800"', br'"\uDC00"', b'"\x01"', b'1e999', b'01', b'NaN',
                b'[1,]', b'[' * 127 + b']' * 127):
        yield good[:-1] + b',"PRIVATE":' + bad + b'}'
    yield result(availableCount=0, credits=[None] * 128 + ["end"]).replace(b'"end"', b'1e')


def additional():
    for plan in ("plus", "free", "team", "enterprise", "business", "", None, "é", "A"*49):
        yield result({"usedPercent": 7, "windowDurationMins": 17}, plan=plan)
    yield result({"usedPercent": 0}, availableCount=2**64, credits=[credit(2**63), credit(4294967295)])
    yield result({"usedPercent": 11, "windowDurationMins": -1, "resetsAt": "123"},
                 credits=[credit(1.0), credit(False), credit(42)])
    yield result([], {"usedPercent": 11}, credits=[credit(14)] * 128 + [credit(0)])
    yield result(availableCount=10, credits=[{"status": "AVAILABLE", "expiresAt": 0}])
    yield result(availableCount=0, credits=[credit(10)] * 127 + [credit(0)])
    yield result(availableCount=2, credits=[credit(-(2**63)), credit(9)])
    yield result({"usedPercent": 75, "label": "PRIVATE", "resetsAt": 2**63},
                 {"usedPercent": 12, "windowDurationMins": 300},
                 credits=[{"status": "available", "id": "PRIVATE"}, credit(123)])
    yield b'{"rateLimits":{"primary":{"usedPercent":false,"usedPercent":1.5}}}'
    yield b'{"rateLimits":{"primary":{"usedPercent":0,"resetsAt":-0,"windowDurationMins":3e2}}}'
    for value in (b"-0", b"-1e-400", b"0.49999999999999994", b"0.5", b"2.1e1", b"1.00E+2",
                  b"100.00000000000001", b"100.01", b"1e-100", b"1e100"):
        yield result({"usedPercent": "value"}, availableCount=0).replace(b'"value"', value)
    for i in range(100):
        yield result({"usedPercent": i + 0.5})


def boundaries(exe):
    good = result(availableCount=0)
    for args in ((), ("name",), (*ARGS, "extra"), ("", "1"), (" x", "1"), ("x\u3000", "1"),
                 ("x\n", "1"), ("x\u2028y", "1"), (b"\xff", "1"), ("é"*25, "1"),
                 ("name", "01"), ("name", "-1"), ("name", ""), ("name", "2")):
        invoke(exe, good, args, False)
    assert b' 1 1 ~ "Current" 0 ~' in invoke(exe, good, ("é"*24, "1"))
    expected = invoke(exe, good)
    exact = good[:-1] + b',"unused":""}'
    exact = exact[:-2] + b"x" * (CAP-len(exact)) + exact[-2:]
    assert len(exact) == CAP and invoke(exe, exact) == expected
    invoke(exe, exact + b" ", ok=False)
    # Exercise an array much larger than the retained prefix.
    assert invoke(exe, result(availableCount=0, credits=[None] * 20000 + [credit(1)])) == expected


def host_check(work, reader, compiler):
    # Replace only the standalone entry point. Poison the byte just outside
    # the slice. A host failure must return to its caller without diagnostics.
    src = (HERE / "reading.kn").read_text()
    prefix, marker, _ = src.partition("  proc main() {")
    assert marker
    host = work / "host.kn"
    host.write_text(prefix + """  proc main() {
    if argc() != 5 { return 3; }
    var n = 0;
    while n < 8192 {
      let got = read(0, input, n, 8192 - n);
      if got == 0 {
        input[n] = 123;
        if reading_result(-1) != 2 || reading_result(len(input)) != 2 { return 4; }
        if reading_result(n) != 0 { return 5; }
        return 0;
      }
      n = n + got;
    }
    return 6;
  }
}
""")
    exe = work / "host"
    subprocess.run([compiler, "build", host, "--io", "--include", HERE, "-o", exe],
                   check=True, timeout=60)
    args = (*ARGS, "unused-program", "5000")
    for raw in samples():
        assert invoke(exe, raw, args) == invoke(reader, raw)
    for raw, argv in ((b"{}", args), (result(availableCount=0), ("A", "9", *args[2:]))):
        p = subprocess.run([exe, *argv], input=raw, capture_output=True, env={}, cwd=work, timeout=5)
        assert (p.returncode, p.stdout, p.stderr) == (5, b"", b"")
    # A read-only stdout must return control to the host as well.
    with host.open("rb") as readonly:
        p = subprocess.run([exe, *args], input=result(availableCount=1), stdout=readonly,
                           stderr=subprocess.PIPE, env={}, cwd=work, timeout=5)
        assert (p.returncode, p.stderr) == (5, b"")


def main():
    work = Path(sys.argv[1])
    exe = work / "limits-reading"
    oracle = build(work) if "--rust" in sys.argv else None
    assert b"".join(invoke(exe, x) for x in samples()) == FROZEN.read_bytes()
    if oracle:
        assert b"".join(invoke(oracle, x) for x in samples()) == FROZEN.read_bytes()
    for raw in rejected():
        invoke(exe, raw, ok=False)
        if oracle:
            invoke(oracle, raw, ok=False, native=False)
    for raw in additional():
        table = invoke(exe, raw, ("Work", "1"))
        if oracle:
            assert table == invoke(oracle, raw, ("Work", "1")), (raw[:160], table)
    boundaries(exe)
    host_check(work, exe, sys.argv[2])
    print("limits reading passed with frozen tables, bounds, invalid input and host calls"
          + (" and fresh Rust comparison" if oracle else ""))


if __name__ == "__main__":
    main()
