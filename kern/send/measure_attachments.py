"""Compare proof checks and one terminal frame against an earlier Slop build on Linux."""
from hashlib import sha256
from pathlib import Path
from struct import pack
import os
import shutil
import subprocess
import sys
import tempfile
import time

from attachment_test import MAGIC, ROOT, changed_file, digest, populate
from measure_format import order


def timed(argv, packet):
    with tempfile.TemporaryFile() as src, tempfile.TemporaryFile() as out, tempfile.TemporaryFile() as err:
        src.write(packet)
        src.seek(0)
        actions = [(os.POSIX_SPAWN_DUP2, f.fileno(), index) for index, f in enumerate((src, out, err))]
        start = time.monotonic_ns()
        pid = os.posix_spawn(argv[0], argv, {}, file_actions=actions)
        waited, status, usage = os.wait4(pid, 0)
        duration = time.monotonic_ns() - start
        err.seek(0)
        errors = err.read()
        assert waited == pid and status == 0 and not errors, (argv, status, errors)
        cpu = round((usage.ru_utime + usage.ru_stime) * 1e9)
        out.seek(0)
        return (duration, cpu, usage.ru_maxrss), out.read()


def compare(work, earlier, importer, label, size, starts):
    store, _, _, _ = populate(work, importer, size)
    before = (store / "log.ktl").read_bytes()
    for exe, args, packet in (("store", ["check-links"], b""), ("terminal", ["61"], pack("<III", 120, 32, 0))):
        print(f"table {label}_{exe} {{")
        print("sample first_build earlier_ns earlier_cpu_ns earlier_peak_kib current_ns current_cpu_ns current_peak_kib")
        for i, first in enumerate(starts):
            data = {}
            for side in (first, 1 - first):
                program = (earlier, ROOT)[side] / exe
                data[side] = timed([str(program), str(store), *args], packet)
            result = data[0][1]
            assert data[1][1] == result
            if exe == "store":
                assert result == b"ok\n"
            else:
                assert b"large-0.txt" in result and len(result) == 8 + int.from_bytes(result[:4], "little")
            if i >= 4:
                print(i-3, first, *data[0][0], *data[1][0], flush=True)
        print("}")
    assert (store / "log.ktl").read_bytes() == before


def compact_pair(work, earlier, importer, label, size, starts):
    store, _, _, _ = populate(work, importer, size)
    path = store / "attachments.ktb"
    backup = work / "original.ktb"
    path.rename(backup)
    log = store / "log.ktl"
    assert log.read_bytes() == MAGIC
    frame, expected = changed_file(work, importer)
    checksum = digest(expected)
    assert checksum != digest(backup)
    print(f"table {label}_compact {{")
    print("sample first_build earlier_ns earlier_cpu_ns earlier_peak_kib current_ns current_cpu_ns current_peak_kib")
    for i, first in enumerate(starts):
        data = {}
        for side in (first, 1 - first):
            shutil.copyfile(backup, path)
            log.write_bytes(MAGIC + frame)
            program = (earlier, ROOT)[side] / "store"
            data[side], answer = timed([str(program), str(store), "compact"], b"")
            assert not answer and log.read_bytes() == MAGIC and digest(path) == checksum
        if i >= 4:
            print(i-3, first, *data[0], *data[1], flush=True)
    print("}")


def resident_frame(process, key):
    process.stdin.write(pack("<III", 120, 32, len(key)) + key)
    process.stdin.flush()
    header = process.stdout.read(8)
    assert len(header) == 8 and header[4:] == bytes(4), header
    size = int.from_bytes(header[:4], "little")
    assert 0 < size <= 4194304
    frame = process.stdout.read(size)
    assert len(frame) == size and b"large-0.txt" in frame
    return frame


def resident_run(binary, store):
    # Read the running Slop process after exec. Unlike wait4 this does
    # not count the parent's resident pages before the executable starts.
    with subprocess.Popen([binary, store, "61"], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE, env={}) as child:
        folder = Path(f"/proc/{child.pid}")
        frames = []
        samples = []
        for index in range(9):
            frames.append(resident_frame(child, b"\x12" if index else b""))
            values = {line.split()[0]: int(line.split()[1]) for line in
                      (folder / "status").read_text().splitlines() if line.startswith(("VmHWM:", "VmRSS:"))}
            samples.append((values["VmHWM:"], values["VmRSS:"], len(list((folder / "fd").iterdir()))))
        child.stdin.close()
        assert child.wait(timeout=6) == 0 and not child.stderr.read()
        assert len(set(frames[1:])) == 1
        assert len({sample[-1] for sample in samples}) == 1
        return frames, samples


def resident(earlier, importer):
    print("table resident {\nmib build reload peak_kib resident_kib descriptors")
    for size in (2, 12, 16):
        with tempfile.TemporaryDirectory() as work:
            store, _, _, _ = populate(Path(work), importer, size << 20)
            log = (store / "log.ktl").read_bytes()
            reference = None
            for side, binary in enumerate((earlier, ROOT)):
                if size == 16 and side == 0:
                    continue
                frames, samples = resident_run(binary / "terminal", store)
                if reference is not None:
                    assert frames == reference
                reference = frames
                for index, sample in enumerate(samples):
                    print(size*11, side, index, *sample)
            assert (store / "log.ktl").read_bytes() == log
    print("}")


def main():
    earlier = Path(sys.argv[4]).resolve()
    print("table executables {\nbuild program sha256 bytes")
    for i, folder in enumerate((earlier, ROOT)):
        for name in ("store", "terminal"):
            data = (folder / name).read_bytes()
            print(i, f'"{name}"', f'"{sha256(data).hexdigest()}"', len(data))
    print("}")
    if sys.argv[5:] == ["--resident"]:
        return resident(earlier, Path(sys.argv[3]).resolve())
    if sys.argv[5:] == ["--compact"]:
        starts = order(True)
        for label, size in (("small", 4096), ("medium", 256 << 10), ("large", 2 << 20)):
            with tempfile.TemporaryDirectory() as work:
                compact_pair(Path(work), earlier, Path(sys.argv[3]).resolve(), label, size, starts)
        return
    assert len(sys.argv) == 5
    starts = order(True)
    for label, size in (("small", 4096), ("medium", 2 << 20), ("large", 12 << 20)):
        with tempfile.TemporaryDirectory() as work:
            compare(Path(work), earlier, Path(sys.argv[3]).resolve(), label, size, starts)


if __name__ == "__main__":
    main()
