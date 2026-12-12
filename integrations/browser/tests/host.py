"""Drive the real native messaging host with a simulated browser and client."""

import base64
import hashlib
import json
import os
from pathlib import Path
import select
import struct
import subprocess
import sys
import tempfile
import time
import unittest

BUNDLE = Path(sys.argv.pop(1))


def frame(message):
    body = json.dumps(message).encode()
    return struct.pack("<I", len(body)) + body


def command(process):
    if not select.select([process.stdout], [], [], 3)[0]:
        raise TimeoutError("no browser command arrived")
    size = struct.unpack("<I", process.stdout.read(4))[0]
    return json.loads(process.stdout.read(size))


class Bundle(unittest.TestCase):
    def setUp(self):
        home = tempfile.TemporaryDirectory()
        self.addCleanup(home.cleanup)
        self.home = Path(home.name)
        self.env = dict(os.environ, HOME=home.name)
        self.run_tool = str(BUNDLE / "run")
        self.socket = self.home / ".cache/omarchycode/browser.sock"
        manifest = json.loads((BUNDLE / "browser/extension/manifest.json").read_text())
        key = base64.b64decode(manifest["key"])
        digits = hashlib.sha256(key).hexdigest()[:32]
        extension_id = "".join(chr(97 + int(d, 16)) for d in digits)
        self.origin = f"chrome-extension://{extension_id}/"

    def invoke(self, *args, data=b"", check=True):
        return subprocess.run([self.run_tool, *args], timeout=8, env=self.env,
                              check=check, input=data, capture_output=True)

    def test_install(self):
        for browser in ("brave", "chrome", "chromium"):
            self.invoke("browser", "install", browser)
            self.invoke("browser", "install", browser)
        items = list(self.home.rglob("NativeMessagingHosts/*.json"))
        self.assertEqual(len(items), 3)
        for item in items:
            manifest = json.loads(item.read_text())
            self.assertEqual(manifest["allowed_origins"], [self.origin])
            self.assertEqual(manifest["name"], "dev.parkerr.omarchycode")
            self.assertEqual(Path(manifest["path"]), BUNDLE / "bin/omarchycode-browser")
        self.assertNotEqual(self.invoke("browser", "install", "../other", check=False).returncode, 0)

    def test_scope_and_stale_reply(self):
        self.assertNotEqual(self.invoke("browser", "snapshot", check=False).returncode, 0)
        self.assertNotEqual(self.invoke("browser", "chrome-extension://other/", check=False).returncode, 0)
        with subprocess.Popen([self.run_tool, "browser", self.origin], env=self.env,
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE) as host:
            try:
                for _ in range(150):
                    if self.socket.is_socket():
                        break
                    time.sleep(0.01)
                self.assertEqual(self.socket.stat().st_mode & 0o777, 0o600)
                self.assertNotEqual(self.invoke("browser", self.origin, check=False).returncode, 0)
                self.assertNotEqual(self.invoke("browser", "evaluate", check=False).returncode, 0)
                with subprocess.Popen([self.run_tool, "browser", "down"], env=self.env,
                                      stdout=subprocess.PIPE) as client:
                    req = command(host)
                    self.assertEqual(req["action"], "down")
                    host.stdin.write(frame({"id": 9999, "result": "stale"}))
                    host.stdin.write(frame({"id": req["id"], "result": "current"}))
                    host.stdin.flush()
                    self.assertEqual(json.loads(client.communicate(timeout=4)[0]), "current")
                self.assertNotEqual(self.invoke("browser", "click", "https://example.test", check=False).returncode, 0)
                self.assertNotEqual(self.invoke("browser", "click", check=False).returncode, 0)
                target = "a" * 32
                query = {"jsonrpc": "2.0", "id": 42, "method": "tools/call",
                         "params": {"name": "shared_tab", "arguments": {"action": "click", "target": target}}}
                with subprocess.Popen([self.run_tool, "browser", "mcp"], env=self.env,
                                      stdin=subprocess.PIPE, stdout=subprocess.PIPE) as client:
                    client.stdin.write(json.dumps(query).encode() + b"\n")
                    client.stdin.flush()
                    request = command(host)
                    self.assertEqual((request["action"], request["target"]), ("click", target))
                    host.stdin.write(frame({"id": request["id"], "result": {"status": "pending"}}))
                    host.stdin.flush()
                    response = json.loads(client.communicate(timeout=4)[0])
                    self.assertEqual(json.loads(response["result"]["content"][0]["text"]), {"status": "pending"})
            finally:
                host.stdin.close()
                host.wait(timeout=4)
        self.assertFalse(self.socket.exists())

    def test_recover_after_bad_json(self):
        output = self.invoke("browser", "mcp", data=b'wrong\n{"jsonrpc":"2.0","id":5,"method":"ping"}\n')
        bad, good = map(json.loads, output.stdout.splitlines())
        self.assertEqual(bad["error"]["code"], -32700)
        self.assertEqual(good, {"jsonrpc": "2.0", "id": 5, "result": {}})

    def test_invalid_mcp_call(self):
        query = {"id": 3, "method": "tools/call", "jsonrpc": "2.0",
                 "params": {"name": "shared_tab", "arguments": {"action": "evaluate"}}}
        result = self.invoke("browser", "mcp", data=json.dumps(query).encode() + b"\n")
        self.assertTrue(json.loads(result.stdout)["result"]["isError"])

    def test_chat_adapter_keeps_prompts_on_stdin(self):
        fake = self.home / "chatgpt-agent"
        fake.write_text("""#!/usr/bin/env python3
import json, sys
assert len(sys.argv) == 10
assert sys.argv[1] == "new" and sys.argv[2].startswith("omarchycode-")
assert sys.argv[3:] == ["-", "--json", "--keep", "--no-window", "--close-window", "--timeout", "3500"]
body = sys.stdin.read()
if body == "failure":
    print("partial result")
    print("private diagnostic", file=sys.stderr)
    sys.exit(2)
print(json.dumps({"chat": sys.argv[2] if body != "stale" else "other",
                  "text": "Answer to " + body, "failed": body == "incomplete"}))
""")
        fake.chmod(0o700)
        self.env["PATH"] = str(self.home) + os.pathsep + self.env["PATH"]
        prompt = b"-not-an-option\n$(false)\n"
        result = self.invoke("chat", "ask", data=prompt)
        self.assertEqual(result.stdout, b"Answer to " + prompt)
        for invalid in (b"", b"failure", b"stale", b"incomplete", b"x" * 262145):
            failed = self.invoke("chat", "ask", data=invalid, check=False)
            self.assertNotEqual(failed.returncode, 0)
            self.assertEqual(failed.stdout, b"")
            self.assertNotIn(b"private diagnostic", failed.stderr)

    def test_chat_final_only(self):
        messages = [{"role": "user", "id": 1},
                    {"role": "assistant", "ct": "text", "ch": "commentary", "parts": ["work"]},
                    {"role": "assistant", "ct": "text", "ch": "final", "end": True,
                     "parts": ["done"], "status": "finished_successfully"}]
        final = self.invoke("chat", "turn", data=json.dumps(messages).encode())
        self.assertEqual(json.loads(final.stdout), {"state": "done", "answer": "done"})
        partial = self.invoke("chat", "turn", data=json.dumps(messages[:2]).encode())
        self.assertEqual(json.loads(partial.stdout), {"state": "answering", "answer": ""})


if __name__ == "__main__":
    unittest.main()
