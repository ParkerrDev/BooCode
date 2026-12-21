"""Check the Metal report worker with synthetic journals and a disposable store."""
import os
from pathlib import Path
import random
import shutil
from struct import pack
import subprocess
import sys
from tempfile import TemporaryDirectory
from time import monotonic
from unittest.mock import patch

import diagnose
from diagnose_test import SOURCE, compare, executable, journal
from host import Workspace


def invoke(root, program, store, *args, accepted=True):
    env = {"HOME": str(root), "PATH": str(root), "OMARCHY_PATH": "/tmp/test omarchy"}
    result = subprocess.run([program, store, root / "store", *args], capture_output=True,
                            stdin=subprocess.DEVNULL, env=env, timeout=12)
    if accepted:
        assert result.returncode == 0 and not result.stderr, result.stderr[:160]
        return result.stdout
    assert result.returncode != 0 and not result.stdout, args


def fields(root, program):
    # Capture all six fields, including evidence beyond the store's display limit.
    sink = root / "sink"
    executable(sink, """test "$2" = diagnose && test "$3" = 843 && test "$4" = 7 || exit 2
/bin/cat > "$HOME/packet"
printf ok
""")
    journal(root)
    rng = random.Random(843)
    info = bytes(range(256)) + b"\xed\xa0\x80\xf0\x90\x80X\xe1\x80\0" + rng.randbytes(65536)
    listing = b"example\0x\xc2\xe2\x82"
    for record in (info, b"z" * 1048576, b"\xff" * 1048576, b"a" * 1048577):
        (root / "info").write_bytes(record)
        (root / "list").write_bytes(listing)
        assert invoke(root, program, sink, "facts", "843", "", "-", "11") == b"ok"
        packet = (root / "packet").read_bytes()
        values = [b"/tmp/test omarchy", b"", b"-", b"11",
                  record if len(record) <= 1048576 else b"", listing]
        expected = bytearray()
        for value in values:
            data = value.decode(errors="replace").replace("\0", "�").encode()
            expected.extend(pack("<I", len(data)) + data)
        assert packet == expected, (len(packet), len(expected))
    print("journal fields matched lossy UTF-8, NUL, explicit empty facts and the 1 MiB boundary")


def deadlines(root, program, store):
    executable(root / "coredumpctl", """
if test "$1" = info; then
    echo private
    exec 1>&-
    /bin/sleep 30
else
    echo 'one two three four'
fi
""")
    start = monotonic()
    draft = invoke(root, program, store, "facts", "843")
    duration = monotonic() - start
    assert 2.9 <= duration < 8 and b"private" not in draft and b"one two" in draft
    assert b"Logs from" not in draft
    print("journal exit deadline discarded partial output and retained independent list data")


def invalid(root, program):
    executable(root / "coredumpctl", 'echo called > "$HOME/unexpected"')
    fake = root / "invalid-store"
    executable(fake, 'echo called > "$HOME/unexpected"')
    for pid in ("", "-1", "0", "1x", "4294967296", "9" * 21, "+43", " 843"):
        invoke(root, program, fake, "facts", pid, accepted=False)
    for count in ("0", "-1", "2147483648"):
        invoke(root, program, fake, "dismiss", "1", count, accepted=False)
    assert not (root / "unexpected").exists()
    executable(fake, 'printf "id occurrences\\n12 4\\n"')
    invoke(root, program, fake, "dismiss", "12", "5", accepted=False)
    invoke(root, program, fake, "reports", accepted=False)
    executable(fake, 'printf "table reports {"; /bin/head -c 786432 /dev/zero')
    invoke(root, program, fake, "reports", accepted=False)
    executable(fake, 'printf "0\\nlocal only"')
    assert invoke(root, program, fake, "target", "4", "1", "3", "0", "1") == b"local only"
    assert not (root / "unexpected").exists()
    print("invalid numbers, wrong dismissal receipt, oversized list and journal-free local draft passed")


def main(tools):
    program, store = tools / "diagnose", tools / "store"
    with TemporaryDirectory() as folder:
        root = Path(folder)
        scene = Workspace(shutil.copytree(SOURCE, root / "store"), editable=True)
        with patch.object(diagnose, "HERE", tools.parent), patch.object(diagnose, "STORE", store):
            compare(root, scene, None, False)
        print("15 pinned Rust prompts and report lookup passed")
        fields(root, program)
        deadlines(root, program, store)
        invalid(root, program)


if __name__ == "__main__":
    main(Path(sys.argv[1]).resolve(strict=True))
