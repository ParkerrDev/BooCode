#!/usr/bin/env python3
"""Simulate the P3 Code and Omarchy processes used by the widget."""
import datetime
import json
from pathlib import Path
import sys

now = datetime.datetime.now(datetime.timezone.utc)
log = Path(__file__).with_name("events")
proof = "123." + "a" * 64


def row(label, used, hours):
    end = now + datetime.timedelta(hours=hours)
    return dict(label=label, used=used, credit=False, resets_at=end.isoformat())


def profile(icon, name, tier, *limits):
    return dict(icon=icon, name=name, tier=tier, limits=limits, peak=limits[0]["used"],
                canReset=icon == "codex")


args = sys.argv[1:]
if args == ["panel"]:
    profiles = [
        profile("agy", "Gemini", "", row("Weekly", 100, 45.1)),
        profile("claude", "Claude", "Max 5x", row("Session (5-hour)", 16, 3.71),
                row("Weekly (7-day)", 38, 107.1), row("Fable Weekly", 34, 107.1)),
        profile("codex", "Codex", "Pro 100", row("Weekly", 5, 167.1)),
        profile("grok", "Grok", "SuperGrok", row("Weekly", 28, 62.1))
    ]
    profiles[2]["today"] = dict(tokens=427400000, stamp=now.isoformat())
    print(json.dumps(dict(profiles=profiles, files=[])))
else:
    with log.open("a") as events:
        print(json.dumps(args), file=events)
    if args == ["reset-credit", "Codex"]:
        print(json.dumps(dict(outcome="review", account="pat@example.org", available=2,
                              expires=int(now.timestamp()) + 75600, review=proof)))
    elif args == ["reset-credit", "Codex", "--confirm", proof]:
        print(json.dumps(dict(outcome="reset")))
