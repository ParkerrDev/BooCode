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
        self.assertIn(b"share a tab", self.invoke("browser", "snapshot", check=False).stderr)
        self.assertIn(b"unsupported action", self.invoke("browser", "chrome-extension://other/", check=False).stderr)
        with subprocess.Popen([self.run_tool, "browser", self.origin], env=self.env,
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE) as host:
            try:
                ready = command(host)
                self.assertEqual(ready["type"], "ready")
                schema = self.invoke("browser", "mcp", data=b'{"jsonrpc":"2.0","id":1,"method":"tools/list"}\n')
                tool = json.loads(schema.stdout)["result"]["tools"][0]
                self.assertEqual(ready["actions"], tool["inputSchema"]["properties"]["action"]["enum"])
                self.assertEqual(self.socket.stat().st_mode & 0o777, 0o600)
                self.assertIn(b"already shared", self.invoke("browser", self.origin, check=False).stderr)
                self.assertIn(b"unsupported action", self.invoke("browser", "evaluate", check=False).stderr)
                with subprocess.Popen([self.run_tool, "browser", "down"], env=self.env,
                                      stdout=subprocess.PIPE) as client:
                    req = command(host)
                    self.assertEqual(req["action"], "down")
                    host.stdin.write(frame({"id": 9999, "result": "stale"}))
                    host.stdin.write(frame({"id": req["id"], "result": "current"}))
                    host.stdin.flush()
                    self.assertEqual(json.loads(client.communicate(timeout=4)[0]), "current")
                invalid = self.invoke("browser", "click", "https://example.test", check=False)
                self.assertIn(b"invalid link id", invalid.stderr)
                self.assertIn(b"link id", self.invoke("browser", "click", check=False).stderr)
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

    def test_broken_pipe_releases_socket(self):
        for data in (b"\x02", struct.pack("<I", 2_000_000)):
            failed = self.invoke("browser", self.origin, data=data, check=False)
            self.assertEqual(json.loads(failed.stdout[4:])["type"], "ready")
            self.assertNotEqual(failed.returncode, 0)
            self.assertFalse(self.socket.exists())

    def test_waiting_agent_can_cancel_without_interrupting_the_tab(self):
        def send(process, command):
            process.stdin.write(json.dumps(dict(jsonrpc='2.0', **command)).encode() + b'\n')
            process.stdin.flush()

        def read(process):
            self.assertTrue(select.select([process.stdout], [], [], 3)[0])
            return json.loads(process.stdout.readline())

        args = dict(stdin=subprocess.PIPE, stdout=subprocess.PIPE, env=self.env, bufsize=0)
        prefix = [self.run_tool, 'browser']
        with subprocess.Popen([*prefix,self.origin], **args) as host, \
             subprocess.Popen([*prefix,'mcp'], **args) as agent:
            try:
                self.assertIn('follow', command(host)['actions'])
                params = dict(name='shared_tab',arguments=dict(action='follow',target='e'*32))
                send(agent, dict(method='tools/call',id=7,params=params))
                first = command(host)
                self.assertEqual(first['action'], 'follow')
                self.assertIn(b'awaiting review', self.invoke('browser','snapshot',check=False).stderr)
                send(agent, dict(method='notifications/cancelled',params=dict(requestId='7')))
                send(agent, dict(method='ping',id=8))
                self.assertEqual(read(agent)['id'], 8)
                send(agent, dict(method='notifications/cancelled',params=dict(requestId=7)))
                self.assertEqual(command(host),dict(type='withdraw',id=first['id']))
                send(agent, dict(method='tools/call',id=9,params=params))
                second = command(host)
                self.assertNotEqual(first['id'],second['id'])
                for _ in range(6):
                    host.stdin.write(frame(dict(type='review',id=first['id'],result=dict(status='opened'))))
                host.stdin.write(frame(dict(type='review',id=second['id'],result=dict(status='denied'))))
                host.stdin.flush()
                self.assertEqual(command(host),dict(type='received',id=second['id']))
                result = read(agent)
                self.assertEqual(result['id'], 9)
                self.assertEqual(json.loads(result['result']['content'][0]['text']), {'status':'denied'})
                send(agent, dict(method='tools/call',id=10,params=params))
                old = command(host)
                host.stdin.write(frame(dict(id=old['id'],result=dict(untrustedPageContent={}))))
                host.stdin.flush()
                result = read(agent)['result']
                self.assertTrue(result['isError'])
                self.assertIn('reload', result['content'][0]['text'])
                send(agent, dict(method='tools/call',id=11,params=params))
                third = command(host)
                agent.stdin.close()
                self.assertEqual(command(host),dict(type='withdraw',id=third['id']))
            finally:
                host.stdin.close()
                agent.stdin.close()
                host.wait(timeout=5)
                agent.wait(timeout=5)

    def test_replacement_at_socket_path_survives_disconnect(self):
        with subprocess.Popen([self.run_tool, "browser", self.origin], env=self.env,
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE) as host:
            try:
                self.assertEqual(command(host)["type"], "ready")
                self.socket.rename(self.socket.with_suffix(".old"))
                self.socket.write_text("replacement")
            finally:
                host.stdin.close()
                host.wait(timeout=4)
        self.assertEqual(self.socket.read_text(), "replacement")
        self.assertNotEqual(self.invoke("browser", self.origin, check=False).returncode, 0)
        self.assertEqual(self.socket.read_text(), "replacement")

    def test_recover_after_bad_json(self):
        output = self.invoke("browser", "mcp", data=b'wrong\n{"jsonrpc":"2.0","id":5,"method":"ping"}\n')
        bad, good = map(json.loads, output.stdout.splitlines())
        self.assertEqual(bad["error"]["code"], -32700)
        self.assertEqual(good, {"jsonrpc": "2.0", "id": 5, "result": {}})

    def test_invalid_mcp_call(self):
        for args, error in (
            ({"action": "evaluate"}, "unsupported action"),
            ({"action": "snapshot", "target": 1}, "string target"),
            ({"action": "snapshot", "selector": "p"}, "unexpected argument"),
            ({"action": "up", "target": "a" * 32}, "does not accept a target"),
            ({"action": "click", "target": "A" * 32}, "invalid link id"),
            ({"action": "click"}, "link id from the latest snapshot"),
        ):
            with self.subTest(args=args):
                query = {"id": 3, "method": "tools/call", "jsonrpc": "2.0",
                         "params": {"name": "shared_tab", "arguments": args}}
                result = self.invoke("browser", "mcp", data=json.dumps(query).encode() + b"\n")
                response = json.loads(result.stdout)["result"]
                self.assertTrue(response["isError"])
                self.assertIn(error, response["content"][0]["text"])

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

    def test_chat_citations_and_private_messages(self):
        marker = "\ue200cite\ue201"
        reply = {"role":"assistant", "ct":"multimodal_text", "end":True,
                 "status":"finished_successfully", "parts":["See ", {"asset":"image"}, marker, " now"],
                 "refs":[{"matched":marker,"alt":"[1]"},{"matched":" ","alt":"wrong"}]}
        turn = [{"role":"user","id":"u"}, dict(reply, ch="analysis", parts=["private"]),
                dict(reply, recipient="tool", parts=["command"]), reply]
        result = self.invoke("chat","turn",data=json.dumps(turn).encode())
        self.assertEqual(json.loads(result.stdout), {"state":"done","answer":"See [1] now"})
        reply["end"] = False
        result = self.invoke("chat","turn",data=json.dumps(turn).encode())
        self.assertEqual(json.loads(result.stdout), {"state":"answering","answer":""})

    def test_chat_rejects_oversized_or_malformed_turns(self):
        marker = "\ue200a\ue201"
        expansion = [{"role":"user","id":1},
                     {"role":"assistant","ct":"text","parts":[marker * 300],"end":True,
                      "status":"finished_successfully","refs":[{"matched":marker,"alt":"x"*4096}]}]
        for data in [b"null", b"[null]", b"[]" + b" "*1048576, json.dumps(expansion).encode(),
                     json.dumps([{}]*2049).encode()]:
            result = self.invoke("chat","turn",data=data,check=False)
            self.assertNotEqual(result.returncode,0)
            self.assertEqual(result.stdout,b"")


if __name__ == "__main__":
    unittest.main()
