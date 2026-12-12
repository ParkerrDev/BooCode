"""Run agent-sync as one test machine: HOME is that machine's folder, and the
only agents are the ones whose files the test can read (codex, opencode,
cursor), so no real agent's configuration is ever touched."""

import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "lib"))

from agentsync import cli, core, mcp  # noqa: E402

core.this_os = lambda: os.environ["AGENT_SYNC_TEST_OS"]
mcp.present_agents = lambda: ["codex", "opencode", "cursor"]
mcp.which = lambda name: os.path.join("/bin", name) if os.path.exists(os.path.join("/bin", name)) else None
sys.exit(cli.main(["agent-sync", *sys.argv[1:]]))
