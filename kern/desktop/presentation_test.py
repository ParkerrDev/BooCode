"""Offline delivery presentation across countdowns, queue states and outcomes."""
from hashlib import sha256
from itertools import permutations, product
from pathlib import Path
from struct import pack, unpack_from
from subprocess import PIPE, Popen, run
from tempfile import TemporaryDirectory
from types import SimpleNamespace
import os

from delivery import Outcome, Phase, Update
from host import HERE
from outbox import present

PROGRAM = HERE/"build/outbox"
GOLDEN = "ce91a23cce29a84f547a149bfe0149a57128637447509a137c52665d1212f77e"
REASONS = ("", "no watcher", "draft-conflict", "local", "command", "occupied", "review", "busy",
           "invalid", "full", "cancelled", "withdrawn", "stale", "unexpected λ", "a long custom message")
MAIN = """
fn main(p,m,c,s,u,d,r,k) = {
  let state = send_state(p,m,c,s,u,d);
  if k == 0 { state } else { send_delay(state,m,r) }
}
"""


def cases():
    for ms in range(3001):
        yield Phase.HELD, 0, 0, 0, 0, 0, ms, "held", ""
    for phase, queue, stop, running, reopen, outcome, reason in product(
            Phase, ((0, 0), (1, 0), (1, 1), (9, 1)), range(2), range(2), range(2), Outcome, REASONS):
        ms = {Phase.SAVING: 3000, Phase.HELD: 1001, Phase.READY: 0}.get(phase, -1)
        yield phase, queue[0], stop, running, queue[1], reopen, ms, outcome, reason


def request(row):
    phase, count, stop, running, route, reopen, ms, outcome, reason = row
    tag = reason.encode()
    if len(tag) > 16:
        tag = b"?"
    return pack("<8Bq16s16s", phase, count, stop, running, route, reopen, len(outcome),
                len(tag), ms, outcome.encode(), tag)


def canonical(state, label, escape, terminal, retire, live, delay, poll, note):
    text = note.encode()
    return pack("<6BIBH", state, label, escape, terminal, retire, live, delay, poll, len(text))+text


def replay():
    rows = list(cases())
    wire = b"".join(map(request, rows))
    result = run([PROGRAM], input=wire, capture_output=True, check=True, timeout=15)
    data, offset = result.stdout, 0
    digest = sha256()
    for row in rows:
        state, label, key, done, retire, live, size, fallback, delay, poll = unpack_from("<8BIB", data, offset)
        assert poll >> 6 == 2
        assert bool(poll & 4) == (state == 0)
        assert bool(poll & 8) == (1 <= state <= 6)
        assert bool(poll & 16) == (state not in (7, 8))
        assert bool(poll & 32) == (state == 7)
        assert (poll >> 1) & 1 == int(row[-1] in ("moved", "editing", "withdrawn"))
        poll &= 1
        offset += 13
        assert fallback in (0, 1) and (not fallback or size == 0)
        note = row[-1] if fallback else data[offset:offset+size].decode()
        offset += size
        digest.update(canonical(state, label, key, done, retire, live, delay, poll, note))
    assert offset == len(data) and not result.stderr
    assert digest.hexdigest() == GOLDEN, digest.hexdigest()
    print(len(rows), "delivery projections matched the pre-port desktop")


def layout(old, states, new):
    return pack("<I4B8q", 255, *states, *([0]*(4-len(states))),
                *old, *([0]*(4-len(old))), *new, *([0]*(4-len(new))))


def bindings():
    ids = (1, 2**32+1, 61, 2**63-1)
    orders = [order for n in range(5) for order in permutations(ids, n)]
    requests, expected = bytearray(), bytearray()
    for old, new, state in product(orders, orders[1:], range(10)):
        states = [(i+state)%10 for i in range(len(old))]
        requests.extend(layout(old, states, new))
        if any(t not in new and 1 <= s <= 6 for t, s in zip(old, states)):
            expected.append(2)
        else:
            expected.append(1)
            expected.extend(bytes(t not in new for t in old).ljust(4, bytes(1)))
            expected.extend(bytes(t not in old for t in new).ljust(4, bytes(1)))
    result = run([PROGRAM], input=requests, capture_output=True, check=True, timeout=20)
    assert result.stdout == expected and not result.stderr
    print(len(requests)//72, "pane transitions matched by thread and delivery state")


def refusals():
    binding = layout([61], [2], [61])
    for bad in (binding[:-1], binding[:1]+b"x"+binding[2:], layout([], [], []),
                layout([61], [10], [61]), layout([61], [1, 1], [61]),
                *(layout(old, [], [61]) for old in ((-1,), (0,61), (61,61))),
                *(layout([61], [0], new) for new in ((-1,), (0,61), (61,61)))):
        result = run([PROGRAM], input=bad, capture_output=True, timeout=5)
        assert result.returncode and not result.stdout and result.stderr
    good = request(next(cases()))
    for bad in (good[:-1], *(good[:i]+bytes([v])+good[i+1:] for i, v in enumerate((6, 10, 2, 2, 2, 2, 17, 17))),
                good[:8]+pack("<q", 3001)+good[16:], good[:8]+pack("<q", -2)+good[16:]):
        result = run([PROGRAM], input=bad, capture_output=True, timeout=5)
        assert result.returncode and not result.stdout and result.stderr


def adapter():
    pane = SimpleNamespace(phase=0, count=0, running=0, stopping=0, left_ms=-1, queue=())
    with Popen([PROGRAM], stdin=PIPE, stdout=PIPE) as task:
        for reason in ("stale", "λ"*15, "interrupted"*100):
            update = Update(Outcome.BLOCKED, pane, reason)
            result = present(task, update)
            assert result.note == reason and result.pane is pane and not result.delay
        for reason in ("editing", "moved", "withdrawn", "paused", "blocked"):
            update = Update(Outcome.READY, SimpleNamespace(**vars(pane), selected=4), reason)
            assert present(task, update).selection == 0
            expected = 5 if reason in ("editing", "moved", "withdrawn") else 0
            assert present(task, update, True).selection == expected
        task.stdin.close()
        assert task.wait(timeout=3) == 0


def laws():
    compiler = Path(os.environ["KERN_TREE"])/"kern-cross"
    with TemporaryDirectory() as tmp:
        path = Path(tmp)/"rules.kn"
        policy = (HERE/"src/send_policy.kn").read_text()+"\nfn main(s) = send_policy(s)\n"
        check = [compiler, "check", path, "--strict", "--laws", HERE/"src/send_policy.laws.kn"]
        path.write_text(policy)
        run(check, check=True, timeout=30)
        path.write_text(policy.replace("state <= 6", "state <= 5"))
        bad = run(check, capture_output=True, timeout=30)
        assert bad.returncode == 1 and b"E34" in bad.stderr
        timer = (HERE/"src/send_deadline.kn").read_text()
        timer += "\nfn main(t,d) = send_deadline(t,d)\n"
        check = [compiler, "check", path, "--strict", "--laws", HERE/"src/send_deadline.laws.kn"]
        path.write_text(timer)
        run(check, check=True, timeout=30)
        path.write_text(timer.replace("1000", "999"))
        bad = run(check, capture_output=True, timeout=30)
        assert bad.returncode == 1 and b"E34" in bad.stderr
        cursor = (HERE/"src/queue_cursor.kn").read_text()
        cursor += "\nfn main(p,d,h,a) = queue_cursor(p,d,h,a)\n"
        check = [compiler, "check", path, "--strict", "--laws", HERE/"src/queue_cursor.laws.kn"]
        path.write_text(cursor)
        run(check, check=True, timeout=30)
        path.write_text(cursor.replace("painted == 1", "painted == 0"))
        bad = run(check, capture_output=True, timeout=30)
        assert bad.returncode == 1 and b"E34" in bad.stderr
        position = (HERE/"src/queue_position.kn").read_text()
        position += "\nfn main(s,n,i,a) = queue_position(s,n,i,a)\n"
        check = [compiler, "check", path, "--strict", "--laws", HERE/"src/queue_position.laws.kn"]
        path.write_text(position)
        run(check, check=True, timeout=30)
        path.write_text(position.replace("action == 65", "action == 66"))
        bad = run(check, capture_output=True, timeout=30)
        assert bad.returncode == 1 and b"E34" in bad.stderr
        rules = (HERE/"src/send_state.kn").read_text()
        cmd = [compiler, "check", path, "--strict", "--laws", HERE/"src/send_state.laws.kn"]
        path.write_text(rules+MAIN)
        run(cmd, check=True, timeout=30)
        path.write_text(rules.replace("125", "126")+MAIN)
        bad = run(cmd, capture_output=True, timeout=30)
        assert bad.returncode == 1 and b"E34" in bad.stderr


if __name__ == "__main__":
    from argparse import ArgumentParser
    parser = ArgumentParser()
    parser.add_argument("--program", type=Path, default=PROGRAM)
    PROGRAM = parser.parse_args().program
    laws()
    replay()
    bindings()
    refusals()
    adapter()
