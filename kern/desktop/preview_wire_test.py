"""Replay complete and split watcher streams through the shared native decoder."""
from contextlib import closing
from hashlib import sha256
import os
from pathlib import Path
from random import Random
from struct import pack, unpack_from
from subprocess import run
import sys
from tempfile import TemporaryDirectory

from delivery_preview import Preview

HERE = Path(__file__).resolve().parent
WATCH = HERE.parent / "watch"
TURN = b"b"*32
GOLDEN = "b7d80aa3885fc3b9557bd63dfc3ef676ffab0d50e7c09c0677d53e546de58d03"


def streams():
    rng = Random(412)
    for ordered in (False, True):
        for activity in (False, True):
            mode = 2*ordered + activity
            head = (b"P3P2" if activity else b"P3P1") + TURN
            body = bytearray(head)
            size = 0
            for i in range(150):
                if activity:
                    length = (24, 2072, 87)[i%3]
                    body.extend(pack("<II", 65536, length)+rng.randbytes(length))
                text = ("π語🙂"*rng.randint(1, 44)).encode()
                body.extend(pack("<II", size, len(text))+text)
                size += len(text)
            for limit in (117, 3000, 16384):
                parts = []
                start = 0
                while start < len(body):
                    stop = start+rng.randint(1, limit)
                    parts.append(body[start:stop])
                    start = stop
                yield mode, parts
            # Largest partial record immediately followed by a full read.
            wide = pack("<II", 0, 4088)+b"x"*4088
            more = b"".join(pack("<II", i*4088, 4088)+b"y"*4088 for i in range(1, 5))
            yield mode, [head+wide[:-1], wide[-1:]+more[:-1], more[-1:]]


def request(mode, chunk, turn=TURN):
    return pack("<II32s", len(chunk), mode, turn)+chunk


def replay(program):
    digest = sha256()
    polls = 0
    for mode, chunks in streams():
        wire = b"".join(request(mode, chunk) for chunk in chunks)
        result = run([program], input=wire, capture_output=True, check=True, timeout=15)
        offset = 0
        for _ in chunks:
            text, span, size, frames = unpack_from("<4I", result.stdout, offset)
            assert text <= size <= 65536 and span <= 20484 and frames <= 512
            offset += 16+text+span
            polls += 1
        assert offset == len(result.stdout) and not result.stderr
        digest.update(result.stdout)
    assert digest.hexdigest() == GOLDEN, digest.hexdigest()
    print(polls, "preview polls matched the previous desktop and terminal decoder")


def compare_deltas(program):
    """Reconstruct the UI batch independently from the frozen cumulative protocol."""
    count = 0
    for mode, chunks in streams():
        if mode > 1:
            continue
        original = b"".join(request(mode, chunk) for chunk in chunks)
        old = run([program], input=original, check=True, capture_output=True, timeout=15).stdout
        pos = 0
        expected = bytearray()
        wire = bytearray()
        prefix = b""
        history = bytearray()
        for i, chunk in enumerate(chunks):
            reset = i%97 == 8
            wire.extend(request(mode+8+16*reset, chunk))
            text, span, size, frames = unpack_from("<4I", old, pos)
            pos += 16
            at, start = (0, 0) if reset else (len(history), len(prefix))
            if text:
                prefix = old[pos:pos+text]
            pos += text
            history.extend(old[pos:pos+span])
            pos += span
            body = history[at:] + prefix[start:]
            if body:
                body += pack("<III", at, start, len(history)-at)
            expected.extend(pack("<4I", 0, len(body), size, frames)+body)
            count += 1
        assert pos == len(old)
        result = run([program], input=wire, check=True, capture_output=True, timeout=15)
        assert result.stdout == expected
    print(count, "renderer polls matched cumulative prefixes and complete tool batches")


def renderer(program):
    # Replay partial headers, a mixed batch, a partial multibyte frame and
    # a malformed poll after a previously published prefix.
    head = b"P3P2"+TURN
    first = "π".encode()
    tool = pack("<II", 65536, 24)+bytes(24)
    text = pack("<II", 0, len(first))+first
    tail = pack("<II", len(first), 3)+b"end"

    def response(body=b"", size=0, frames=0, stop=0):
        return pack("<4I", stop, len(body), size, frames)+body

    def batch(activity, data, at=0, pos=0):
        return activity+data+pack("<III", at, pos, len(activity))

    snapshot = batch(tool, first+b"end")
    cases = [
        (9, head[:19], response()),
        (25, b"", response()),
        (9, head[19:]+tool+text[:-1], response(batch(tool, b""))),
        (25, text[-1:], response(batch(tool, first), 2, 1)),
        (9, tail, response(batch(b"", b"end", len(tool), 2), 5, 2)),
        (25, b"", response(snapshot, 5, 2)),
        (9, tool+pack("<II", 5, 1)+b"!"+text, response(size=5, frames=2, stop=1)),
        (25, b"", response(snapshot, 5, 2)),
    ]
    wire = b"".join(request(mode, chunk) for mode, chunk, _ in cases)
    expected = b"".join(reply for _, _, reply in cases)
    result = run([program], input=wire, capture_output=True, check=True, timeout=10)
    assert result.stdout == expected
    for extra in (request(25, b"", b"c"*32), request(24, b""), request(9, tool), request(9, b"")):
        result = run([program], input=wire+extra, capture_output=True, timeout=10)
        assert result.returncode and result.stdout == expected

    # Every poll adds 16 whole tools and one text frame. A refresh must
    # deliver all 8192 tools and 64 KiB of text in a single reply.
    activity = (pack("<II", 65536, 56)+bytes(56))*16
    data = b"z"*128
    wire = bytearray(request(9, head))
    expected = bytearray(response())
    for i in range(512):
        wire.extend(request(9, activity+pack("<II", i*128, 128)+data))
        expected.extend(response(batch(activity, data, i*1024, i*128), (i+1)*128, i+1))
    wire.extend(request(25, b""))
    expected.extend(response(batch(activity*512, data*512), 65536, 512))
    result = run([program], input=wire, capture_output=True, check=True, timeout=10)
    assert result.stdout == expected

    with closing(Preview(decoder=program)) as reader:
        writer = reader.open()
        try:
            os.write(writer, b"P3P1"+TURN+text)
            reader.read(TURN.decode(), False)
            assert reader.events == batch(b"", first)
            reader.read(TURN.decode(), True)
            assert reader.events == batch(b"", first)
        finally:
            os.close(writer)
        reader.read(TURN.decode(), False)
        assert reader.reader is None and not reader.events
        reader.read(TURN.decode(), True)
        assert reader.events == batch(b"", first)
    print("renderer deltas, replay after EOF, malformed poll rollback and full snapshot passed")


def desktop(program):
    marker = 2097152
    tool = pack("<II", marker, 24)+bytes(24)
    canonical = pack("<II", 65536, 24)+bytes(24)
    with closing(Preview(True, decoder=program, desktop=True)) as reader:
        def send(chunk, replay=False):
            reader._consume(TURN.decode(), chunk, replay)
            return reader.events

        assert not send(b"P3P3"+TURN)
        data = b"a"*2048
        for pos in range(0, marker, len(data)):
            assert send(pack("<II", pos, len(data))+data) == data+pack("<III", 0, pos, 0)
        assert reader.frames == 1024
        assert send(tool) == canonical+pack("<III", 0, marker, 32)
        snapshot = canonical+b"a"*marker+pack("<III", 0, 0, 32)
        assert send(b"", True) == snapshot
        assert not send(pack("<II", marker, 1)+b"x")
        assert send(b"", True) == snapshot
    print("desktop replay preserved 2 MiB across 1024 deltas, tools and a refused overflow")


def invalid(program):
    head = b"P3P2"+TURN
    good = pack("<II", 0, 2)+b"ok"
    first = request(1, head)
    for data in (request(1, head+good+good), request(1, head+good+pack("<II", 2, 1)+b"\xff"),
                 request(1, head+pack("<II", 65536, 2073)), request(4, head),
                 first[:-1], first[:35], request(1, b"a"*16385)):
        bad = run([program], input=data, capture_output=True, timeout=5)
        assert bad.returncode and not bad.stdout
    for packet in (request(1, good, b"c"*32), request(0, good), request(3, good)):
        bad = run([program], input=first+packet, capture_output=True, timeout=5)
        assert bad.returncode and bad.stdout == bytes(16)
    tool = pack("<II", 65536, 24)+bytes(24)
    full = first+request(1, tool*512)*16
    result = run([program], input=full+request(1, good), capture_output=True, check=True, timeout=10)
    assert result.stdout.endswith(pack("<4I", 2, 0, 2, 1)+b"ok")
    bad = run([program], input=full+request(1, tool), capture_output=True, timeout=10)
    assert bad.returncode and bad.stdout == result.stdout[:-18]


def unavailable(program):
    for path in (program, program.with_name("absent-wire")):
        with closing(Preview(decoder=path)) as preview:
            writer = preview.open()
            try:
                os.write(writer, b"P3P1"+TURN)
                assert preview.read(TURN.decode()) is None
                if path == program:
                    preview.task.kill()
                    preview.task.wait(timeout=5)
                    os.write(writer, b"x")
                    assert preview.read(TURN.decode()) is None
                assert preview.reader is None and preview.task is None
            finally:
                os.close(writer)


def laws():
    with TemporaryDirectory() as folder:
        src = Path(folder)/"extent.kn"
        poll = (HERE/"src/preview_poll.kn").read_text()
        src.write_text(poll+"\nfn main(s,p,w,c,f,n) = preview_poll(s,p,w,c,f,n)\n")
        check = [Path(os.environ["KERN_TREE"])/"kern-cross", "check", src, "--strict",
                 "--laws", HERE/"src/preview_poll.laws.kn"]
        run(check, check=True, timeout=15)
        src.write_text(src.read_text().replace("clock >= prior", "clock > prior"))
        wrong = run(check, capture_output=True, timeout=15)
        assert wrong.returncode == 1 and b"E34" in wrong.stderr
        rules = (WATCH/"extent.kn").read_text()
        src.write_text(rules+"\nfn main(flags,count) = preview_mode(flags,count)\n")
        run([Path(os.environ["KERN_TREE"])/"kern-cross", "check", src, "--strict",
             "--spec", WATCH/"mode.spec.kn"], check=True, timeout=15)
        body = rules+"\nfn main(a,o,n,u,f,t) = preview_extent(a,o,n,u,f,t)\n"
        cmd = [Path(os.environ["KERN_TREE"])/"kern-cross", "check", src, "--strict",
               "--laws", WATCH/"extent.laws.kn"]
        src.write_text(body)
        run(cmd, check=True, timeout=15)
        wide = rules+"\nfn main(o,n,u,f,t) = desktop_extent(o,n,u,f,t)\n"
        src.write_text(wide)
        run(cmd[:-1]+[WATCH/"desktop.laws.kn"], check=True, timeout=15)
        src.write_text(body.replace("tools < 8192", "tools <= 8192"))
        wrong = run(cmd, capture_output=True, timeout=15)
        assert wrong.returncode == 1 and b"E34" in wrong.stderr


if __name__ == "__main__":
    binary = Path(sys.argv[1]) if len(sys.argv) > 1 else HERE/"build/preview-wire"
    laws()
    replay(binary)
    renderer(binary)
    compare_deltas(binary)
    desktop(binary)
    invalid(binary)
    unavailable(binary)
