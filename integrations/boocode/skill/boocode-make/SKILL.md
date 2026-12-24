---
name: boocode-make
description: Write a new skill or MCP server that BooCode's agents can use, and share it. Use when the person wants agents to learn a way of working or to reach a program or service.
---

# Make a skill or an MCP server

Pick the smallest that works. Knowledge or steps: a skill. Something agents must call: an MCP server. Something that reacts, runs by the clock or shows in the window: the `boocode-extensions` skill.

## A skill

`~/.claude/skills/NAME/SKILL.md` for one agent. For all of them, keep one real folder and link it into `~/.claude/skills`, `~/.codex/skills` and `~/.agents/skills`.

```markdown
---
name: release-notes
description: What it does and when to use it, in words the person would say. This line alone decides whether it loads.
---

1. Steps, in order, only what an agent would not do by itself.
```

- Under 80 lines. Long tables and scripts go in files next to it that are read when needed.
- Commands that were run and work, not guesses.
- Try it: open a new thread, ask for the thing in plain words, see that it loads.

## An MCP server

A program that speaks JSON-RPC 2.0, one message a line, on its input and output. Log to stderr only. Answer `initialize`, `tools/list` and `tools/call`, or use the official SDK of its language.

- Few tools, named by what they do, one line each: their descriptions cost tokens in every thread.
- Answers short and structured. Errors say what to do next.
- Ask before what cannot be undone. Read keys from the environment.

Add it for every agent as an extension: `extensions` create, then in `extension.json`:

```json
{"name": "Notes", "about": "Search my notes",
 "settings": [{"key": "token", "title": "Token", "start": ""}],
 "servers": {"notes": {"command": "python3", "args": ["server.py"], "env": {"TOKEN": "$token"}}}}
```

Turn it on with `extensions` on, open a new thread and call a tool once.

## Share

A public GitHub repo with the topic `boocode-skill`, `boocode-mcp` or `boocode-extension`.
