"""Check attachment inspection against Slop tables and exact sparse file sizes."""
from pathlib import Path
import os
import shutil
import subprocess
import sys
import tempfile
import zlib

from forms.log import MAGIC, Delete, Put, record
from forms.storage import encode
from forms.table import Table

HERE = Path(__file__).resolve().parent
COLUMNS = tuple("id message source name mime bytes content".split())
HEADER = (" ".join(COLUMNS) + "\n").encode()
TABLE = ("table", "attachments", "1")
MAX_IMAGE = (1 << 32) - 1
MIB = 1 << 20


def row(key, data):
    return (key, 1, "origin", "file", "bytes", len(data or b""), data)


def prefix(key, size):
    return f'{key} 1 "origin" "file" "bytes" {size} '.encode()


def render(rows):
    answer = bytearray(HEADER)
    for entry in rows:
        data = entry[-1]
        answer.extend(prefix(entry[0], entry[-2]))
        answer.extend(b"~" if data is None else b"0x" + data.hex().encode())
        answer.extend(b"\n")
    return bytes(answer)


def refused(store, args, diagnostic):
    result = subprocess.run([sys.argv[1], store, *args], capture_output=True, timeout=90)
    assert result.returncode == 2 and not result.stdout and diagnostic in result.stderr, (
        args, result.returncode, len(result.stdout), result.stderr[:200])


def check(store, args, expected):
    result = subprocess.run([sys.argv[1], store, *args], capture_output=True, timeout=90)
    assert not result.returncode and not result.stderr and result.stdout == expected, (
        args, result.returncode, len(result.stdout), result.stderr[:200])


def mixed(store):
    first = bytes(range(256)) * 256
    other = first[:-1] + b"x"
    data = [first, other, first, None, b"", b"\0\xff", first * 16 + b"end", first, other]
    rows = [row(i, item) for i, item in enumerate(data, 1)]
    raw = encode(Table(COLUMNS, tuple(rows)))
    path = store / "attachments.ktb"
    path.write_bytes(raw)
    alias = store.parent / "external input"
    alias.write_bytes(raw)
    dump = ("dump", alias)
    log = store / "log.ktl"
    frame = record([Delete("attachments", (1,)), Put("attachments", 1, row(3, b"new")),
                    Put("attachments", 1, row(12, other))])
    log.write_bytes(MAGIC + frame + frame[:7])
    check(store, dump, render(rows))
    check(store, TABLE, render([rows[1], row(3, b"new"), *rows[3:], row(12, other)]))
    assert path.read_bytes() == raw and log.read_bytes() == MAGIC + frame + frame[:7]

    body = raw[:-4].replace(other, first)
    duplicate = body + zlib.crc32(body).to_bytes(4, "little")
    for image, error in ((duplicate, b"duplicate literal"), (raw[:-1] + bytes([raw[-1] ^ 1]), b"checksum")):
        path.write_bytes(image)
        alias.write_bytes(image)
        refused(store, TABLE, error)
        refused(store, dump, error)
    # A different final column name uses the ordinary decoder.
    alias.write_bytes(encode(Table((*COLUMNS[:-1], "extra"), tuple(rows))))
    check(store, dump, render(rows).replace(b" content\n", b" extra\n", 1))
    path.write_bytes(raw)
    log.write_bytes(MAGIC)
    check(store, ("table", "attachments", "2"), render(rows))


def windows(store):
    # End at, just under and just over the read window. Jump back to
    # earlier dictionary entries after both buffered and large reads.
    files = [b"", b"", b"a"*8191, b"b"*8192, b"c"*8193, b"d"*8191, b"e", None]
    files.extend(bytes([i]) * (127+i) for i in range(256))
    files.extend([files[3], files[2], files[4], files[9], b"", files[8]])
    files.append(b"f" * MIB)
    rows = [row(i, data) for i, data in enumerate(files, 1)]
    path = store / "attachments.ktb"
    path.write_bytes(encode(Table(COLUMNS, tuple(rows))))
    check(store, ("dump", path), render(rows))
    change = row(2, files[8])
    log = store / "log.ktl"
    log.write_bytes(MAGIC + record([Delete("attachments", (1,)), Put("attachments", 1, change)]))
    expected = [change, *rows[2:]]
    check(store, TABLE, render(expected))
    check(store, ("compact",), b"")
    assert path.read_bytes() == encode(Table(COLUMNS, tuple(expected))) and log.read_bytes() == MAGIC
    check(store, TABLE, render(expected))


def concurrent(store):
    # Waiting for the first output proves that the image passed validation.
    # Leave enough unread content to block the writer before its last row.
    path = store.parent / "pinned"
    last = b"z" * 65537
    rows = (row(1, b"x" * (3*MIB)), row(2, last))
    raw = encode(Table(COLUMNS, rows))
    command = [sys.argv[1], store, "dump", path]
    for replace in (True, False):
        path.write_bytes(raw)
        with subprocess.Popen(command, stdout=subprocess.PIPE, stderr=subprocess.PIPE) as child:
            assert child.stdout.read(len(HEADER)) == HEADER
            if replace:
                path.rename(store.parent / "old")
                path.write_bytes(b"unrelated")
            else:
                with path.open("r+b") as file:
                    file.seek(raw.index(last))
                    file.write(b"changed!")
            output = child.stdout.read()
            error = child.stderr.read()
            if replace:
                assert child.wait(timeout=10) == 0 and not error and HEADER + output == render(rows)
            else:
                assert child.wait(timeout=10) == 2 and error == b"store: attachment changed\n"


def token(value):
    result = bytearray()
    while value >= 128:
        result.append(128 + value % 128)
        value //= 128
    return result + bytes([value])


def sparse(path, size):
    # Keep metadata and binary tokens canonical. Each file ends with a
    # different byte. The zero prefixes occupy holes on the test volume.
    count = (size + 16*MIB - 1) // (16*MIB)
    lengths = [16*MIB] * count
    for _ in range(4):
        rows = tuple((*row(i+1, b"")[:-2], n, bytes([i])) for i, n in enumerate(lengths))
        head = encode(Table(COLUMNS, rows))[:-(2*count + 4)]
        total = len(head) + sum(n + len(token(2*n)) for n in lengths) + 4
        if total == size:
            break
        lengths[-1] += size - total
    assert total == size and 0 < min(lengths) <= max(lengths) <= 16*MIB
    zeros = bytes(MIB)
    with path.open("wb") as output:
        output.write(head)
        crc = zlib.crc32(head)
        for i, n in enumerate(lengths):
            code = token(2*n)
            output.write(code)
            crc = zlib.crc32(code, crc)
            output.seek(n-1, os.SEEK_CUR)
            for start in range(0, n-1, MIB):
                crc = zlib.crc32(zeros[:n-1-start], crc)
            output.write(bytes([i]))
            crc = zlib.crc32(bytes([i]), crc)
        output.write(crc.to_bytes(4, "little"))
    assert path.stat().st_size == size
    return lengths


def verify_file(stream, key, n):
    zeros = b"00" * MIB
    line = prefix(key, n) + b"0x"
    assert stream.read(len(line)) == line
    for start in range(0, n-1, MIB):
        expected = zeros[:2*(n-1-start)]
        assert stream.read(len(expected)) == expected
    assert stream.read(3) == f"{key-1:02x}\n".encode()


def verify_stream(store, args, lengths):
    with subprocess.Popen([sys.argv[1], store, *args], stdout=subprocess.PIPE) as child:
        stream = child.stdout
        if args == TABLE:
            start = render([row(1, b"after")])
            assert stream.read(len(start)) == start
            verify_file(stream, len(lengths), lengths[-1])
        else:
            assert stream.readline(128) == HEADER
            for i, n in enumerate(lengths, 1):
                verify_file(stream, i, n)
        assert not stream.read(1) and child.wait(timeout=10) == 0


def limits(store, size):
    path = store / "attachments.ktb"
    lengths = sparse(path, size)
    dump = ("dump", path)
    verify_stream(store, dump, lengths)
    # Keep the literal at the far end of the image alongside a log value.
    changes = [Delete("attachments", (i,)) for i in range(1, len(lengths))]
    changes.append(Put("attachments", 1, row(1, b"after")))
    (store / "log.ktl").write_bytes(MAGIC + record(changes))
    verify_stream(store, TABLE, lengths)
    with path.open("r+b") as file:
        file.truncate(MAX_IMAGE + 1)
    for args in (dump, TABLE):
        refused(store, args, b"invalid attachment table size")
    print(f"inspection: {size} byte image, every hex digit, logged replacement and oversize refusal")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(dir=os.environ["STORE_TMP"]) as folder:
        work = shutil.copytree(HERE / "reference/store", Path(folder) / "store")
        mixed(work)
        windows(work)
        concurrent(work)
        limits(work, MAX_IMAGE if sys.argv[2:] == ["--limit"] else 160*MIB)
