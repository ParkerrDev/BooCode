"""Check the page builder separately from the renderer's table validation."""
from struct import pack
import subprocess
import sys

PROFILES = b"id version name command enabled supported lean\n"
SOURCES = b"table limit_sources {\nid version state\n"
ACCOUNTS = b"table limit_accounts {\nkind name enabled signed_in plan status credits expires\n"
WINDOWS = b"table limit_windows {\nowner label used minutes reset credit\n"
END = b"}\n"
PERSON = '0 "Café" 1 1 "Pro" "Current" 2 4102444700\n'.encode()
BAND = b' "5h" 32 300 4102444800 0\n'
VERSION = 2**63 - 1


def reading(n):
    return ACCOUNTS + b"  " + PERSON + END + WINDOWS + (b"  1" + BAND) * n + END


def record(i, state, data=b""):
    return pack("<IqII", i, VERSION, state, len(data)) + data


def request(mode, count, data, rows=PROFILES):
    return pack("<5I", 2**32 - 1, 65, mode, len(rows), count) + rows + data


def check(data, expected=None):
    result = subprocess.run([sys.argv[1]], input=data, capture_output=True, timeout=10)
    if expected is None:
        assert result.returncode and not result.stdout and result.stderr, (len(data), result.returncode)
    else:
        assert not result.returncode and not result.stderr, result.stderr
        assert result.stdout == expected, (len(data), len(result.stdout), len(expected))


def page(sources, rows, supplied, snapshot):
    clock = b"table limit_clock {\nnow supplied accounts\n4294967295 %d 65\n}\n" % supplied
    prefix = sources + b"table limit_profiles {\n" + rows + END + clock
    return pack("<IB", 5 + len(prefix), supplied) + prefix + snapshot


empty = ACCOUNTS + END + WINDOWS + END
check(request(0, 0, b""), page(b"", PROFILES, 0, empty))
snapshot = empty.ljust(262144, b" ")
check(request(1, 0, snapshot), page(b"", PROFILES, 1, snapshot))
check(request(1, 0, snapshot + b" "))
check(request(2, 0, b""), page(SOURCES + END, PROFILES, 0, empty))
for states in ([0], [0, 2, 1, 2, 3, 4, 5, 6, 7, 8, 2], [2] * 64):
    rows = PROFILES
    if len(states) == 64:
        rows = rows.ljust(524287, b" ") + b"\n"
    records, sources, people, bands = b"", SOURCES, b"", b""
    owner = 0
    for i, state in enumerate(states, 1):
        sources += f"{i} {VERSION} {state}\n".encode()
        data = b""
        if state == 2:
            owner += 1
            n = owner % 3
            data = reading(n)
            if len(states) == 64:
                data = data.rjust(4096, b" ")
            people += PERSON
            bands += (str(owner).encode() + BAND) * n
        records += record(i, state, data)
    wire = request(2, len(states), records, rows)
    check(wire, page(sources + END, rows, int(any(states)), ACCOUNTS + people + END + WINDOWS + bands + END))
    check(wire[:-1])
    check(wire + b"x")
    if len(states) == 64:
        check(request(2, 64, records, rows + b"\n"))
check(wire[:19])

good = reading(2)
for bad in (b"", good[:-1], good + END, good.replace(b"  1 ", b"  2 "), reading(3),
            good.replace(b"owner", b"Owner"), good.rjust(4097, b" "), good.replace(PERSON, PERSON * 2)):
    check(request(2, 1, record(1, 2, bad)))
for bad in (record(1, 0, good), record(1, 9), record(65, 1), record(0, 1)):
    check(request(2, 1, bad))
check(request(2, 2, record(3, 1) + record(3, 0)))
check(request(2, 65, record(1, 0) * 65))
check(request(1, 0, b""))
check(request(0, 0, good))
check(request(3, 0, b""))
print("limits page: exact snapshot bytes, owner order, 64 full records and malformed frames passed")
