"""Just enough TOML to keep one table of a configuration file in step: find
[mcp_servers.NAME] with its sub-tables, take it out, or write a new one, and
leave every other line of the file (comments included) exactly as it was."""

from __future__ import annotations

import json
import re
from typing import Any

HEADER = re.compile(r"^\s*\[(?!\[)(.+?)\]\s*(#.*)?$")
BARE = re.compile(r"^[A-Za-z0-9_-]+$")


def split_key(key: str) -> list[str]:
    """a."b.c".d is ["a", "b.c", "d"]."""
    parts: list[str] = []
    current = ""
    quote = ""
    for char in key.strip():
        if quote:
            if char == quote:
                quote = ""
            else:
                current += char
        elif char in "\"'":
            quote = char
        elif char == ".":
            parts.append(current.strip())
            current = ""
        else:
            current += char
    parts.append(current.strip())
    return parts


def key(name: str) -> str:
    return name if BARE.match(name) else json.dumps(name)


def owner(line: str, table: str) -> str | None:
    """The NAME of [table.NAME] or [table.NAME.sub] on a header line, None
    for any other header, and "" for a line that is not a header."""
    found = HEADER.match(line)
    if not found:
        return ""
    parts = split_key(found.group(1))
    if len(parts) >= 2 and parts[0] == table:
        return parts[1]
    return None


def spans(text: str, table: str, name: str) -> list[tuple[int, int]]:
    """Where [table.NAME] and its sub-tables are, as line ranges."""
    lines = text.split("\n")
    found = []
    start = -1
    for index, line in enumerate(lines):
        who = owner(line, table)
        if who == "":
            continue
        if start >= 0 and who != name:
            found.append((start, index))
            start = -1
        if who == name and start < 0:
            start = index
    if start >= 0:
        found.append((start, len(lines)))
    return found


def drop(text: str, table: str, name: str) -> str:
    """The file without [table.NAME] and its sub-tables."""
    lines = text.split("\n")
    for start, end in reversed(spans(text, table, name)):
        while end > start and lines[end - 1].strip() == "":
            end -= 1
        del lines[start:end]
        while start < len(lines) and start > 0 and lines[start].strip() == "" and lines[start - 1].strip() == "":
            del lines[start]
    return "\n".join(lines)


def section(text: str, table: str, name: str) -> str:
    """The text of [table.NAME] with its sub-tables, as render would write it."""
    lines = text.split("\n")
    chunks = []
    for start, end in spans(text, table, name):
        chunk = lines[start:end]
        while chunk and chunk[-1].strip() == "":
            chunk.pop()
        chunks.append("\n".join(chunk))
    return "\n\n".join(chunks) + "\n" if chunks else ""


def names(text: str, table: str) -> list[str]:
    return sorted({who for who in (owner(line, table) for line in text.split("\n")) if who})


def value(item: Any) -> str:
    if isinstance(item, bool):
        return "true" if item else "false"
    if isinstance(item, (int, float)):
        return repr(item)
    if isinstance(item, str):
        return json.dumps(item)
    if isinstance(item, list):
        return "[" + ", ".join(value(v) for v in item) + "]"
    if isinstance(item, dict):
        return "{ " + ", ".join(f"{key(k)} = {value(v)}" for k, v in item.items()) + " }"
    raise TypeError(f"cannot write {type(item).__name__} as TOML")


def render(table: str, name: str, fields: dict[str, Any]) -> str:
    """[table.NAME] with its plain fields, and each table field as its own
    sub-table after it (the layout codex and grok write themselves)."""
    head = f"[{table}.{key(name)}]"
    plain = [f"{key(k)} = {value(v)}" for k, v in fields.items() if not isinstance(v, dict)]
    out = [head, *plain]
    for k, v in fields.items():
        if isinstance(v, dict):
            out += ["", f"[{table}.{key(name)}.{key(k)}]"]
            out += [f"{key(kk)} = {value(vv)}" for kk, vv in v.items()]
    return "\n".join(out) + "\n"
