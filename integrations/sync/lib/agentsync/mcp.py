"""MCP servers: one list in the hub (mcp.json), each server with how it starts
on Linux and on macOS, written into every agent's own configuration on this
machine. Only the servers agent-sync lists are touched: an agent's other
servers are left as they are."""

from __future__ import annotations

import json
import os
import shutil
from pathlib import Path
from typing import Any

from .core import (HOME, PREFERENCES_FILE, Machine, Report, SyncError, expand, manifest, read_json,
                   run, secrets, write_json, write_text)
from . import toml_sections

# How each agent is found, and the name it gives itself to a server that
# wants to know (blackhole does).
AGENTS = {
    "claude": {"bins": ["claude"], "label": "claude-code"},
    "codex": {"bins": ["codex"], "label": "codex"},
    "opencode": {"bins": ["opencode"], "label": "opencode"},
    "grok": {"bins": ["grok"], "label": "grok"},
    "cursor": {"bins": ["cursor-agent"], "label": "cursor"},
}
# Older manifests implicitly target the original five clients. A server with
# agents set to "all" also reaches these clients without widening other grants.
LEGACY_AGENTS = frozenset(AGENTS)
JSON_CLIENTS = {
    "antigravity": ("agy", ".gemini/config/mcp_config.json", "mcpServers"),
    "copilot": ("copilot", ".copilot/mcp-config.json", "mcpServers"),
    "devin": ("devin", ".config/devin/mcp_config.json", "mcpServers"),
    "gemini": ("gemini", ".gemini/settings.json", "mcpServers"),
    "muse": ("muse", ".config/muse/settings.json", "mcpServers"),
    "pi": ("pi", ".pi/agent/mcp.json", "mcpServers"),
    "qwen": ("qwen", ".qwen/settings.json", "mcpServers"),
    "zed": ("zeditor", ".config/zed/settings.json", "context_servers"),
    "claude-desktop": ("claude-desktop", ".config/Claude/claude_desktop_config.json", "mcpServers"),
}
for client, (program, _, _) in JSON_CLIENTS.items():
    AGENTS[client] = {"bins": [program], "label": client}
AGENTS["zed"]["bins"].append("zed")
SEARCH = ["~/.local/bin", "/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin",
          "~/.local/share/mise/shims", "~/.local/share/mise/command-wrappers/bin",
          "~/.cargo/bin", "/run/current-system/sw/bin"]


def search_path() -> str:
    return os.pathsep.join(os.path.expanduser(p) for p in SEARCH)


def which(name: str) -> str | None:
    return shutil.which(name, path=search_path() + os.pathsep + os.environ.get("PATH", ""))


def present_agents() -> list[str]:
    found = []
    for agent, how in AGENTS.items():
        if any(which(b) for b in how["bins"]):
            found.append(agent)
    return found


def fill(value: Any, machine: Machine, agent: str, keys: dict[str, str]) -> Any:
    """A manifest value as this machine and agent have it: ~, {project:..},
    {agent} and {"secret": NAME} put in."""
    if isinstance(value, dict) and set(value) == {"secret"}:
        name = value["secret"]
        if name not in keys:
            raise SyncError(f"needs the secret {name}: agent-sync secret set {name}")
        return keys[name]
    if isinstance(value, dict):
        return {k: fill(v, machine, agent, keys) for k, v in value.items()}
    if isinstance(value, list):
        return [fill(v, machine, agent, keys) for v in value]
    if isinstance(value, str):
        text = machine.fill_projects(value.replace("{agent}", AGENTS[agent]["label"]))
        if "{project:" in text:
            raise SyncError(f"its project is not on this machine ({text})")
        return os.path.expanduser(text) if text.startswith("~") else text.replace("{home}", str(HOME))
    return value


def resolve(name: str, entry: dict[str, Any], machine: Machine, agent: str,
            keys: dict[str, str]) -> dict[str, Any] | None:
    """How the server starts here for this agent, or None if it is not for
    this machine or agent. Raises if it is meant to be here and cannot be."""
    wanted = entry.get("agents")
    if wanted is None and agent not in LEGACY_AGENTS:
        return None
    if isinstance(wanted, list) and agent not in wanted:
        return None
    spec = entry.get(machine.os, entry.get("any"))
    if not isinstance(spec, dict):
        return None
    if entry.get("shared_oauth") and (HOME / ".config/agent-sync/recipients.txt").is_file():
        program = Path(__file__).resolve().parents[2] / "agent-sync"
        spec = {"command": which("python3") or "python3", "args": [str(program), "serve", name]}
    spec = fill(spec, machine, agent, keys)
    for field, mappings in (("env", "optional_env_secrets"), ("headers", "optional_header_secrets")):
        for key, secret in spec.pop(mappings, {}).items():
            if secret in keys:
                spec.setdefault(field, {})[key] = keys[secret]
    if "command" in spec:
        found = spec["command"] if os.path.isabs(spec["command"]) else which(spec["command"])
        if not found or not Path(found).exists():
            raise SyncError(f"{spec['command']} is not on this machine")
        # A system program stays a bare name; anything else is written out in
        # full, since an agent started from the desktop may not have its PATH.
        if os.path.dirname(found) not in {"/usr/bin", "/bin"}:
            spec["command"] = found
        # On macOS a Homebrew script (npx) finds its interpreter (node) on PATH.
        if machine.os == "macos" and found.startswith("/opt/homebrew/"):
            env = spec.setdefault("env", {})
            env.setdefault("PATH", "/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin")
    needs = spec.pop("requires", None)
    if needs and not Path(needs).exists():
        raise SyncError(f"{needs} is not on this machine")
    return lazy(name, entry, agent, spec)


# Agents that already start a stdio server only when one of its tools is
# first called; mcp-lazy would add nothing there.
NATIVE_LAZY = frozenset({"codex"})


def starts_lazily() -> bool:
    """Whether servers start only when they are used, as chosen on this machine."""
    return read_json(PREFERENCES_FILE, {}).get("lazy") is not False


def start_lazily(on: bool) -> None:
    PREFERENCES_FILE.parent.mkdir(parents=True, exist_ok=True)
    write_json(PREFERENCES_FILE, {**read_json(PREFERENCES_FILE, {}), "lazy": on})


def lazy(name: str, entry: dict[str, Any], agent: str, spec: dict[str, Any]) -> dict[str, Any]:
    """A stdio server started through mcp-lazy where it is installed: the
    agent's startup questions are answered from a cache and the real server
    starts only when the agent first needs it. `"lazy": false` in the
    manifest keeps a server eager."""
    # The command on PATH comes first, so every run writes the same line down.
    shim = which("mcp-lazy") or os.environ.get("OMARCHYCODE_LAZY")
    eager = entry.get("lazy") is False or agent in NATIVE_LAZY or not starts_lazily()
    if "command" not in spec or eager or not shim:
        return spec
    wrapped = dict(spec)
    wrapped["command"] = shim
    wrapped["args"] = ["--name", name, "--", spec["command"], *spec.get("args", [])]
    return wrapped


def desired(machine: Machine, agent: str, report: Report, quiet: set[str]) -> dict[str, dict[str, Any]]:
    """Every listed server this agent should have here."""
    keys = secrets()
    out = {}
    for name, entry in manifest("mcp").items():
        if not isinstance(entry, dict):
            continue
        try:
            spec = resolve(name, entry, machine, agent, keys)
        except SyncError as error:
            if entry.get("optional") and "is not on this machine" in str(error):
                continue
            if name not in quiet:
                report.problem(f"MCP {name} left out here: {error}")
                quiet.add(name)
            continue
        if spec is not None:
            out[name] = spec
    return out


# Each agent's way of writing one server down.

def claude_form(spec: dict[str, Any]) -> dict[str, Any]:
    if "url" in spec:
        form: dict[str, Any] = {"type": "http", "url": spec["url"]}
        if spec.get("headers"):
            form["headers"] = spec["headers"]
        return form
    return {"type": "stdio", "command": spec["command"], "args": spec.get("args", []),
            "env": spec.get("env", {})}


def opencode_form(spec: dict[str, Any]) -> dict[str, Any]:
    if "url" in spec:
        return {"type": "remote", "url": spec["url"], "headers": spec.get("headers", {})}
    form: dict[str, Any] = {"type": "local", "command": [spec["command"], *spec.get("args", [])]}
    if spec.get("env"):
        form["environment"] = spec["env"]
    if spec.get("timeout"):
        form["timeout"] = {"execution": int(spec["timeout"]) * 1000}
    return form


def cursor_form(spec: dict[str, Any]) -> dict[str, Any]:
    if "url" in spec:
        return {"url": spec["url"], "headers": spec.get("headers", {})}
    form: dict[str, Any] = {"command": spec["command"], "args": spec.get("args", [])}
    if spec.get("env"):
        form["env"] = spec["env"]
    return form


def json_client_form(agent: str, spec: dict[str, Any]) -> dict[str, Any]:
    form = cursor_form(spec)
    if agent == "copilot":
        form.update(type="http" if "url" in spec else "local", tools=["*"])
    elif agent == "muse":
        form["type"] = "streamable-http" if "url" in spec else "stdio"
    elif "url" in form:
        if agent == "antigravity":
            form["serverUrl"] = form.pop("url")
        elif agent in {"gemini", "qwen"}:
            form["httpUrl"] = form.pop("url")
        elif agent == "claude-desktop":
            npx = which("npx")
            if not npx:
                raise SyncError("Claude Desktop needs npx for remote MCP servers")
            args = ["-y", "mcp-remote@0.17.2", spec["url"]]
            env = {"PATH": search_path()}
            for i, (header, value) in enumerate(spec.get("headers", {}).items()):
                variable = f"MCP_HEADER_{i}"
                args.extend(["--header", header + ":${" + variable + "}"])
                env[variable] = value
            return {"command": npx, "args": args, "env": env}
    return form


def toml_form(spec: dict[str, Any], headers_key: str) -> dict[str, Any]:
    if "url" in spec:
        form: dict[str, Any] = {"url": spec["url"]}
        if spec.get("headers"):
            form[headers_key] = spec["headers"]
        return form
    form = {"command": spec["command"], "args": spec.get("args", [])}
    if spec.get("startup_timeout"):
        form["startup_timeout_sec"] = float(spec["startup_timeout"])
    if spec.get("timeout"):
        form["tool_timeout_sec"] = float(spec["timeout"])
    if spec.get("env"):
        form["env"] = spec["env"]
    if spec.get("env_vars"):
        form["env_vars"] = spec["env_vars"]
    return form


def same_for_claude(have: dict[str, Any] | None, form: dict[str, Any]) -> bool:
    """Claude writes a server without its type, or with empty tables, as it likes."""
    if not isinstance(have, dict):
        return False
    def plain(entry: dict[str, Any]) -> dict[str, Any]:
        out = {k: v for k, v in entry.items() if v not in ({}, [], None)}
        out.setdefault("type", "http" if "url" in entry else "stdio")
        return out
    return plain(have) == plain(form)


def write_claude(want: dict[str, dict[str, Any]], drop: set[str], report: Report) -> None:
    """Claude Code keeps rewriting ~/.claude.json, so its own command changes it."""
    have = read_json(HOME / ".claude.json", {}).get("mcpServers", {})
    claude = which("claude") or "claude"
    installed = HOME / ".local/share/mise/installs/claude/latest/claude"
    if "/mise/shims/" in claude and os.access(installed, os.X_OK):
        claude = str(installed)
    for name in sorted(drop):
        if name in have:
            run([claude, "mcp", "remove", "-s", "user", name], check=False)
            report.did(f"claude: removed {name}")
    for name, spec in want.items():
        form = claude_form(spec)
        if same_for_claude(have.get(name), form):
            continue
        if name in have:
            run([claude, "mcp", "remove", "-s", "user", name], check=False)
        run([claude, "mcp", "add-json", "-s", "user", name, json.dumps(form)])
        report.did(f"claude: {name}")


def write_json_servers(path: Path, keys: list[str], want: dict[str, dict[str, Any]],
                       drop: set[str], form, agent: str, report: Report) -> None:
    """An agent whose servers are a table in a JSON file."""
    config = read_json(path, {})
    table = config
    for key in keys:
        table = table.setdefault(key, {})
    changed = False
    for name in drop:
        if table.pop(name, None) is not None:
            changed = True
            report.did(f"{agent}: removed {name}")
    for name, spec in want.items():
        new = form(spec)
        if table.get(name) != new:
            table[name] = new
            changed = True
            report.did(f"{agent}: {name}")
    if changed:
        write_json(path, config, mode=0o600)


def write_toml_servers(path: Path, want: dict[str, dict[str, Any]], drop: set[str],
                       headers_key: str, agent: str, report: Report) -> None:
    """An agent whose servers are [mcp_servers.NAME] tables in a TOML file."""
    text = path.read_text() if path.is_file() else ""
    new = text
    for name in drop:
        new = toml_sections.drop(new, "mcp_servers", name)
    for name, spec in want.items():
        block = toml_sections.render("mcp_servers", name, toml_form(spec, headers_key))
        if toml_sections.section(new, "mcp_servers", name) == block:
            continue
        new = toml_sections.drop(new, "mcp_servers", name)
        new = new.rstrip("\n") + ("\n\n" if new.strip() else "") + block
        report.did(f"{agent}: {name}")
    if new != text:
        write_text(path, new, mode=0o600)
        if drop & set(toml_sections.names(text, "mcp_servers")):
            report.did(f"{agent}: removed {', '.join(sorted(drop))}")


def write_agent(agent: str, want: dict[str, dict[str, Any]], drop: set[str], report: Report) -> None:
    if agent == "claude":
        write_claude(want, drop, report)
    elif agent == "codex":
        write_toml_servers(HOME / ".codex" / "config.toml", want, drop, "http_headers", agent, report)
    elif agent == "grok":
        write_toml_servers(HOME / ".grok" / "config.toml", want, drop, "headers", agent, report)
    elif agent == "opencode":
        write_json_servers(HOME / ".config" / "opencode" / "opencode.json", ["mcp", "servers"],
                           want, drop, opencode_form, agent, report)
    elif agent == "cursor":
        write_json_servers(HOME / ".cursor" / "mcp.json", ["mcpServers"], want, drop,
                           cursor_form, agent, report)
    elif agent in JSON_CLIENTS:
        _, file, key = JSON_CLIENTS[agent]
        write_json_servers(HOME / file, [key], want, drop,
                           lambda spec: json_client_form(agent, spec), agent, report)


def register_all(machine: Machine, state: dict[str, Any], report: Report) -> None:
    """Every agent here gets every listed server meant for it, and loses the
    ones an earlier run gave it that are no longer listed for it."""
    managed: dict[str, list[str]] = dict(state.get("mcp", {}))
    quiet: set[str] = set()
    for agent in present_agents():
        want = desired(machine, agent, report, quiet)
        drop = set(managed.get(agent, [])) - set(want)
        try:
            write_agent(agent, want, drop, report)
        except (SyncError, OSError) as error:
            report.problem(f"{agent}: could not write its MCP servers: {error}")
            continue
        managed[agent] = sorted(want)
    state["mcp"] = managed
