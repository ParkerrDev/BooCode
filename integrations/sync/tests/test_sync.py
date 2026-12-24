"""Two machines and a hub, each in its own temporary folder: what one machine
owns reaches the other, both ways, and nothing outside is touched."""

import json
import os
import subprocess
import sys
import tempfile
import tomllib
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "lib"))

from agentsync import core, mcp, toml_sections  # noqa: E402


def write(path: Path, text: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text)


class TwoMachines(unittest.TestCase):

    def setUp(self) -> None:
        directory = tempfile.TemporaryDirectory(prefix="agent-sync-test-")
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.hub = self.root / "hub.git"
        subprocess.run(["git", "init", "-q", "--bare", "-b", "master", str(self.hub)], check=True)
        self.a = self.machine("alpha", "linux")
        self.b = self.machine("beta", "macos")
        seed = self.root / "seed"
        write(seed / "skills.json", json.dumps({
            "writing": {"owner": "alpha", "path": "~/skills/writing"},
            "swift": {"owner": "beta", "path": "~/skills/swift"},
            "local-only": {"owner": "alpha", "path": "~/skills/local", "machines": ["alpha"]},
        }))
        write(seed / "projects.json", json.dumps({
            "tool": {"owner": "alpha", "path": "~/work/tool", "keep": [".venv"]}}))
        write(seed / "files.json", json.dumps({
            "theme": {"owner": "alpha", "path": "~/theme.conf", "to": {"beta": "~/.config/t/theme.conf"}}}))
        write(seed / "mcp.json", json.dumps({
            "shell": {"any": {"command": "/bin/sh", "args": ["{project:tool}/run.sh", "{agent}"]}},
            "web": {"any": {"url": "https://example.invalid/mcp",
                            "headers": {"Key": {"secret": "web"}}}},
            "linuxonly": {"linux": {"command": "/bin/sh"}},
        }))
        write(seed / "instructions" / "shared.md", "# Shared\n\nBe kind.\n")
        write(seed / "instructions" / "alpha.md", "Alpha's own.\n")
        write(seed / "instructions" / "beta.md", "Beta's own.\n")
        self.seed = seed
        write(self.a / "skills/writing/SKILL.md", "---\nname: writing\n---\nWrite.\n")
        write(self.a / "skills/local/SKILL.md", "---\nname: local-only\n---\n")
        write(self.b / "skills/swift/SKILL.md", "---\nname: swift\n---\nSwift.\n")
        write(self.a / "work/tool/run.sh", "echo hi\n")
        write(self.a / "work/tool/.venv/big", "not carried\n")
        write(self.a / "theme.conf", "background = #000000\n")

    def machine(self, name: str, os_name: str) -> Path:
        home = self.root / name
        for agent in (".codex", ".config/opencode", ".cursor", ".claude"):
            (home / agent).mkdir(parents=True)
        write(home / ".config/agent-sync/config.json",
              json.dumps({"machine": name, "remotes": {"hub": str(self.hub)}}))
        write(home / ".codex/config.toml", 'model = "x"\n\n[mcp_servers.mine]\ncommand = "keep"\n')
        return home

    def sync(self, home: Path, os_name: str) -> str:
        env = dict(os.environ, HOME=str(home), AGENT_SYNC_TEST_OS=os_name)
        env["OMARCHYCODE_SYNC_SEED"] = str(self.seed)
        done = subprocess.run([sys.executable, str(HERE / "drive.py"), "sync"], env=env,
                              capture_output=True, text=True, timeout=120)
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        return done.stdout

    def test_round_trip(self) -> None:
        write(self.a / ".config/agent-sync/secrets.json", json.dumps({"web": "alpha-key"}))
        self.sync(self.a, "linux")
        self.sync(self.b, "macos")
        self.sync(self.a, "linux")
        b = self.b
        # Skills: the owner's own folder there, the published copy here.
        self.assertEqual(os.readlink(self.a / ".codex/skills/writing"), str(self.a / "skills/writing"))
        self.assertTrue((b / ".claude/skills/writing/SKILL.md").is_file())
        self.assertTrue((self.a / ".codex/skills/swift/SKILL.md").is_file())
        self.assertFalse((b / ".claude/skills/local-only").exists())
        # Projects: copied without what is left out, and filled into MCP args.
        tool = b / "work/tool"
        self.assertTrue((tool / "run.sh").is_file())
        self.assertFalse((tool / ".venv").exists())
        # Files go where the other machine keeps them.
        self.assertEqual((b / ".config/t/theme.conf").read_text(), "background = #000000\n")
        # MCP: codex keeps its own server and gets the listed ones.
        codex = tomllib.loads((b / ".codex/config.toml").read_text())
        self.assertEqual(codex["mcp_servers"]["mine"]["command"], "keep")
        self.assertEqual(codex["mcp_servers"]["shell"]["args"], [f"{tool}/run.sh", "codex"])
        self.assertNotIn("linuxonly", codex["mcp_servers"])
        self.assertNotIn("web", codex["mcp_servers"])  # beta has no secret
        alpha = tomllib.loads((self.a / ".codex/config.toml").read_text())
        self.assertEqual(alpha["mcp_servers"]["web"]["http_headers"]["Key"], "alpha-key")
        opencode = json.loads((b / ".config/opencode/opencode.json").read_text())
        self.assertEqual(opencode["mcp"]["servers"]["shell"]["type"], "local")
        # The secret never reaches the hub.
        log = subprocess.run(["git", "--git-dir", str(self.hub), "log", "-p", "--all"],
                             capture_output=True, text=True, check=True).stdout
        self.assertNotIn("alpha-key", log)

    def test_unknown_local_rules_are_preserved(self) -> None:
        self.sync(self.a, "linux")
        instructions = self.a / ".codex/AGENTS.md"
        instructions.write_text("A version with no sync markers")
        self.assertIn("edited outside", self.sync(self.a, "linux"))
        self.assertEqual(instructions.read_text(), "A version with no sync markers")

    def test_seed_only_includes_manifest_files(self) -> None:
        write(self.seed / "secrets.json", "private")
        write(self.seed / "instructions/local.env", "private")
        self.sync(self.a, "linux")
        files = subprocess.check_output(["git", "--git-dir", str(self.hub), "ls-tree",
                                         "-r", "--name-only", "master"], text=True)
        self.assertNotIn("secrets.json", files)
        self.assertNotIn("local.env", files)
        self.assertIn("skills.json", files)

    def test_instructions_edit_travels(self) -> None:
        self.sync(self.a, "linux")
        self.sync(self.b, "macos")
        claude_b = self.b / ".claude/CLAUDE.md"
        self.assertIn("Be kind.", claude_b.read_text())
        self.assertIn("Beta's own.", claude_b.read_text())
        self.assertNotIn("Alpha's own.", claude_b.read_text())
        claude_b.write_text(claude_b.read_text().replace("Be kind.", "Be kind and brief."))
        self.sync(self.b, "macos")
        self.sync(self.a, "linux")
        for agent_file in (".claude/CLAUDE.md", ".codex/AGENTS.md"):
            text = (self.a / agent_file).read_text()
            self.assertIn("Be kind and brief.", text)
            self.assertIn("Alpha's own.", text)

    def test_every_agent_links_the_one_rules_file(self) -> None:
        (self.a / ".pi/agent").mkdir(parents=True)
        write(self.a / ".codex/AGENTS.md", "codex's old rules\n")
        app = self.a / ".t3/userdata/providers/antigravity/abc/config"
        app.mkdir(parents=True)
        (self.a / ".gemini/config").mkdir(parents=True)
        self.sync(self.a, "linux")
        canonical = self.a / ".agents/AGENTS.md"
        self.assertIn("Be kind.", canonical.read_text())
        for agent_file in (".claude/CLAUDE.md", ".codex/AGENTS.md", ".pi/agent/AGENTS.md",
                           ".gemini/config/AGENTS.md"):
            self.assertEqual(os.readlink(self.a / agent_file), str(canonical))
        self.assertEqual((self.a / ".codex/AGENTS.md.before-agent-sync").read_text(),
                         "codex's old rules\n")
        # The app's own folder reads the system's copy.
        self.assertEqual(os.path.realpath(app / "AGENTS.md"), str(canonical))
        self.assertEqual(os.readlink(app / "skills"), str(self.a / ".gemini/config/skills"))
        self.assertTrue((self.a / ".gemini/config/skills/writing/SKILL.md").is_file())

    def test_skill_removed_from_list_is_unlinked(self) -> None:
        self.sync(self.a, "linux")
        self.sync(self.b, "macos")
        self.assertTrue((self.b / ".codex/skills/writing").exists())
        skills = self.a / ".local/share/agent-sync/hub/skills.json"
        listed = json.loads(skills.read_text())
        del listed["writing"]
        skills.write_text(json.dumps(listed))
        self.sync(self.a, "linux")
        self.sync(self.b, "macos")
        self.assertFalse((self.b / ".codex/skills/writing").exists())
        self.assertTrue((self.a / "skills/writing/SKILL.md").is_file())  # the real one stays

    def test_something_already_there_is_kept_aside(self) -> None:
        write(self.b / ".codex/skills/writing/SKILL.md", "beta's own writing skill\n")
        self.sync(self.a, "linux")
        out = self.sync(self.b, "macos")
        self.assertIn("moved what was at", out)
        aside = list((self.b / ".local/share/agent-sync/displaced").rglob("SKILL.md"))
        self.assertEqual([p.read_text() for p in aside], ["beta's own writing skill\n"])


class McpClients(unittest.TestCase):

    def test_lazy_wraps_stdio_servers_except_for_codex(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            shim = Path(tmp) / "mcp-lazy"
            shim.write_text("#!/bin/sh\n")
            shim.chmod(0o755)
            spec = {"command": "/bin/sh", "args": ["run.sh"]}
            old = mcp.which
            chosen = mcp.PREFERENCES_FILE
            mcp.PREFERENCES_FILE = Path(tmp) / "config" / "preferences.json"
            mcp.which = lambda name: str(shim) if name == "mcp-lazy" else old(name)
            try:
                wrapped = mcp.lazy("tool", {}, "claude", spec)
                self.assertEqual(wrapped["command"], str(shim))
                self.assertEqual(wrapped["args"], ["--name", "tool", "--", "/bin/sh", "run.sh"])
                self.assertEqual(mcp.lazy("tool", {}, "codex", spec), spec)
                self.assertEqual(mcp.lazy("tool", {"lazy": False}, "claude", spec), spec)
                remote = {"url": "https://example.invalid/mcp"}
                self.assertEqual(mcp.lazy("web", {}, "claude", remote), remote)
                mcp.start_lazily(False)
                self.assertEqual(mcp.lazy("tool", {}, "claude", spec), spec)
                mcp.start_lazily(True)
                self.assertEqual(mcp.lazy("tool", {}, "claude", spec), wrapped)
            finally:
                mcp.which = old
                mcp.PREFERENCES_FILE = chosen

    def test_registration_before_and_after_authentication(self):
        machine = core.Machine("test", "linux", {})
        entry = {"any": {"url": "https://example.org/mcp",
                         "optional_header_secrets": {"Key": "key"}}}
        self.assertIsNone(mcp.resolve("web", entry, machine, "pi", {}))
        entry["agents"] = "all"
        anonymous = mcp.resolve("web", entry, machine, "pi", {})
        self.assertEqual(anonymous, {"url": "https://example.org/mcp"})
        authenticated = mcp.resolve("web", entry, machine, "pi", {"key": "test-value"})
        for agent, field in (("antigravity", "serverUrl"), ("devin", "url"),
                             ("gemini", "httpUrl"), ("qwen", "httpUrl"),
                             ("pi", "url"), ("copilot", "url"), ("muse", "url"),
                             ("zed", "url")):
            with self.subTest(agent=agent):
                form = mcp.json_client_form(agent, authenticated)
                self.assertEqual(form[field], anonymous["url"])
                self.assertEqual(form["headers"], {"Key": "test-value"})


class Toml(unittest.TestCase):

    def test_replace_keeps_other_lines(self) -> None:
        text = '# top\nmodel = "x"\n\n[mcp_servers.a]\ncommand = "old"\n\n[mcp_servers.a.env]\nK = "v"\n\n[other]\nz = 1\n'
        text = toml_sections.drop(text, "mcp_servers", "a")
        block = toml_sections.render("mcp_servers", "a", {"command": "new", "env": {"K": "w"}})
        text = text.rstrip("\n") + "\n\n" + block
        parsed = tomllib.loads(text)
        self.assertEqual(parsed["mcp_servers"]["a"], {"command": "new", "env": {"K": "w"}})
        self.assertEqual(parsed["other"], {"z": 1})
        self.assertTrue(text.startswith("# top\n"))
        self.assertEqual(toml_sections.section(text, "mcp_servers", "a"), block)


if __name__ == "__main__":
    unittest.main()
