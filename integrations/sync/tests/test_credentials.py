import contextlib
import json
import http.server
import os
import select
import threading
from pathlib import Path
import shutil
import subprocess
import tempfile
import sys
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "lib"))

from agentsync import oauth, vault


@unittest.skipUnless(shutil.which("age") and shutil.which("age-keygen"), "requires age")
class SharedCredentials(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.git("init", "-q", "--bare", str(self.root / "primary"))
        recipients = []
        for machine in ("a", "b"):
            base = self.root / machine
            self.git("init", "-q", str(base))
            self.git("-C", str(base), "remote", "add", "hub", str(self.root / "primary"))
            self.cmd("age-keygen", "-o", str(base / "identity"))
            recipients.append(self.cmd("age-keygen", "-y", str(base / "identity")).decode().strip())
            (base / "config.json").write_text(json.dumps({"credential_remote": "hub", "remotes": {"hub": "local"}}))
        self.recipients = self.root / "recipients"
        self.recipients.write_text("\n".join(recipients) + "\n")

    def cmd(self, *args):
        return subprocess.run(args, check=True, capture_output=True).stdout

    def git(self, *args):
        return self.cmd("git", *args)

    @contextlib.contextmanager
    def machine(self, name):
        base = self.root / name
        with patch.multiple(vault, HUB=base, DATA_DIR=base, IDENTITY=base/"identity",
                            RECIPIENTS=self.recipients, MACHINE_FILE=base/"config.json"):
            yield

    def test_rotation_conflict_logout_and_encryption(self):
        with self.machine("a"):
            vault.set_value("key-example", "first-secret")
        with self.machine("b"):
            vault.fetch()
            old, record = vault.read("key-example")
            self.assertEqual(record["value"], "first-secret")
            self.assertNotIn(b"first-secret", self.git("--git-dir", str(self.root/"primary"),
                                                      "cat-file", "blob", old))
        with self.machine("a"):
            vault.set_value("key-example", "second-secret")
        with self.machine("b"):
            self.assertIsNone(vault.replace("key-example", old, {"value": "stale"}))
            self.assertEqual(vault.read("key-example")[1]["value"], "second-secret")
            vault.set_value("key-example", None)
        with self.machine("a"):
            vault.fetch()
            self.assertIsNone(vault.read("key-example")[1]["value"])

    def test_peer_uses_rotated_grant(self):
        url = "https://mcp.example.test"
        grant = {"url": url, "tokens": {"access_token": "expired", "expires_at": 1}}
        updated = {"url": url, "tokens": {"access_token": "fresh", "expires_at": 4102444800000}}
        with self.machine("a"):
            vault.set_value("oauth-test", grant)
        with patch.object(oauth, "endpoints", return_value={"test": url}):
            with self.machine("b"), patch.object(oauth, "CONFIG_DIR", self.root/"b"), \
                 patch.object(oauth, "refresh", return_value=updated) as renew:
                self.assertEqual(oauth.access("test")["access_token"], "fresh")
                renew.assert_called_once()
            with self.machine("a"), patch.object(oauth, "refresh", side_effect=AssertionError):
                self.assertEqual(oauth.access("test")["access_token"], "fresh")

    @unittest.skipUnless(shutil.which("node") and (oauth.BRIDGE / "node_modules").is_dir(),
                         "requires installed MCP bridge")
    def test_stdio_bridge_uses_shared_bearer(self):
        received = []
        class Handler(http.server.BaseHTTPRequestHandler):
            def log_message(self, *args):
                pass

            def do_POST(self):
                request = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
                received.append(self.headers.get("Authorization"))
                result = {"protocolVersion": "2025-06-18", "capabilities": {"tools": {}},
                          "serverInfo": {"name": "fixture", "version": "1"}}
                if request["method"] == "tools/list":
                    result = {"tools": [{"name": "hello", "inputSchema": {"type": "object"}}]}
                payload = json.dumps({"jsonrpc": "2.0", "id": request["id"], "result": result}).encode()
                self.send_response(200)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(payload)))
                self.end_headers()
                self.wfile.write(payload)

        server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        self.addCleanup(server.server_close)
        self.addCleanup(server.shutdown)
        url = f"http://127.0.0.1:{server.server_port}/mcp"
        with self.machine("a"):
            vault.set_value("oauth-demo", {"url": url, "tokens": {"access_token": "fixture-token"}})
        with self.machine("b"):
            vault.fetch()
        # The recipient runs the normal CLI with its own home and cached encrypted ref.
        home = self.root / "recipient"
        cfg = home / ".config/agent-sync"
        cfg.mkdir(parents=True)
        (cfg / "identity.age").symlink_to(self.root/"b/identity")
        (cfg / "recipients.txt").symlink_to(self.recipients)
        folder = home / ".local/share/agent-sync"
        folder.mkdir(parents=True)
        (folder/"hub").symlink_to(self.root/"b")
        (folder/"hub/mcp.json").write_text(json.dumps({"demo": {"shared_oauth": True, "any": {"url": url}}}))
        child = subprocess.Popen([sys.executable, str(oauth.PROGRAM), "serve", "demo"],
                                 env={**os.environ, "HOME": str(home)}, text=True,
                                 stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        try:
            for i, method in enumerate(("initialize", "tools/list"), 1):
                message = {"jsonrpc":"2.0", "method":method, "id":i, "params":{}}
                child.stdin.write(json.dumps(message) + "\n")
                child.stdin.flush()
                self.assertTrue(select.select([child.stdout], [], [], 15)[0], "MCP response timed out")
                result = json.loads(child.stdout.readline())["result"]
            self.assertEqual(result["tools"][0]["name"], "hello")
            self.assertEqual(received, ["Bearer fixture-token"] * 2)
        finally:
            child.terminate()
            child.communicate(timeout=5)
