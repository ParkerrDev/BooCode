"""Raw synthetic result objects only. No app-server, profile, clock or desktop."""
import json
from pathlib import Path
import subprocess
import sys

from reading_oracle import HERE, build

CAP = 4_194_304
NAME = 'Café "A"\\B'
ARGS = (NAME, "0")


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


def cases():
    yield from samples()
    for v in range(101):
        yield result({"usedPercent": v, "windowDurationMins": 3*v, "resetsAt": 10*v},
                     {"usedPercent": 100-v, "windowDurationMins": 10080}, "team")
    yield result(credits=[None, 3, {"other":[1, '",]', {}]}, credit(8)], availableCount=0)
    yield result(credits=[{"status":"spent","expiresAt":0},credit(44),credit(22)], availableCount=5)
    yield result({"usedPercent": 99.5}, plan="pro", availableCount=20)


def run():
    from tempfile import TemporaryDirectory
    exe = Path(sys.argv[1]).resolve()
    examples = list(cases())
    reports = [invoke(exe, raw) for raw in examples]
    if "--rust" in sys.argv:
        with TemporaryDirectory() as folder:
            ref = build(Path(folder))
            for i, (raw, expected) in enumerate(zip(examples, reports, strict=True)):
                actual = invoke(ref, raw)
                assert actual == expected, (i, expected, actual)
    for raw in (b"", b"not JSON", b"{}", b"[]", b'{"rateLimits":null}',
                b'{"rateLimitResetCredits":{"availableCount":2}}', result(),
                result({"usedPercent":101}), result({"usedPercent":-1}),
                result(availableCount=2**63), examples[0]+b"!", b"["+examples[1]+b"]",
                examples[1].ljust(CAP+1)):
        invoke(exe, raw, ok=False)
    for args in (("", "0"), ("a"*49, "1"), ("A\nB", "1"), ("A", "2")):
        invoke(exe, examples[0], args, ok=False)
    assert invoke(exe, examples[1].ljust(CAP)) == reports[1]
    assert b'"Pro Lite" "Current" 3 12' in reports[0]
    assert b'"Weekly" 100 10080 4294967295 0' in reports[0]
    assert b'~ "Current" 0 ~' in reports[1]
    print(f"quota: {len(reports)} results, credit expiry, invalid inputs and exact byte bound")


if __name__ == "__main__":
    run()
