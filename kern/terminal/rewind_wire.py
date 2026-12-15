"""Private pipe adapter for the terminal and the checked native branch task."""
import re
from struct import pack
import subprocess
from threading import Timer


class Rewind:
    def __init__(self, program, store, private, workspace):
        self.command = [program, store]
        self.scope = [private, workspace]
        self.pending = None

    def close(self):
        self.pending = None

    def review(self, args):
        result = subprocess.run([*self.command, "review", *args, *self.scope],
                                input=b"", capture_output=True, timeout=15)
        if result.returncode:
            if result.stderr.startswith((b"Close delivery", b"Resolve queued", b"Wait for delivery")):
                return b"0 1\n"
            return b"0 0\n"
        head, _, body = result.stdout.partition(b"\n")
        if not re.fullmatch(rb"[0-9]{1,19} [0-9]{1,19} [123] [0-9]{1,6}", head):
            raise ValueError
        branch, _, _, size = map(int, head.split())
        proof = body[size:]
        if (not 0 < size <= 131072 or not proof.startswith(b"table rewind {\n")
                or len(proof) > 790528):
            raise ValueError
        self.pending = args, branch, proof
        return head + b"\n" + body[:size]

    def confirm(self, terminal, pending):
        args, branch, proof = pending
        # Do not send the commit byte with the proof. Only the original
        # terminal can acknowledge staging after checking its session.
        with subprocess.Popen([*self.command, "confirm", *args, *self.scope],
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                              stderr=subprocess.DEVNULL) as writer:
            timer = Timer(15, writer.kill)
            timer.start()
            try:
                writer.stdin.write(pack("<I", len(proof)) + proof)
                writer.stdin.flush()
                size = int.from_bytes(writer.stdout.read(4), "little")
                if not 0 < size < 1048576:
                    return b"0\n"
                scene = writer.stdout.read(size)
                activation = b"table activation {\nthread\n%d\n}\n" % branch
                if len(scene) != size or not scene.startswith(activation):
                    return b"0\n"
                terminal.stdin.write(b"1\n")
                terminal.stdin.flush()
                if terminal.stdout.read(1) != b"\1":
                    return b"0\n"
                writer.stdin.write(b"\1")
                writer.stdin.flush()
                return b"1\n" if writer.wait(timeout=15) == 0 else b"2\n"
            finally:
                timer.cancel()
                if writer.poll() is None:
                    writer.kill()

    def relay(self, task, size):
        if not 1 <= size <= 384:
            raise ValueError
        request = task.stdout.read(size)
        pending, self.pending = self.pending, None
        if len(request) != size:
            raise ValueError
        if re.fullmatch(rb"review(?: [0-9]{1,19}){6,9}", request):
            reply = self.review(request.decode("ascii").split()[1:])
        elif request == b"confirm" and pending:
            reply = self.confirm(task, pending)
        elif request == b"cancel":
            reply = b"0\n"
        else:
            raise ValueError
        task.stdin.write(reply)
        task.stdin.flush()
