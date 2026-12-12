"""Extract only completed answers from a normalized ChatGPT turn on stdin."""

import json
import re
import sys
from typing import Any

TERMINAL = {"finished_successfully", "finished_partial_completion", "finished_with_error", "error", "cancelled"}


def turn_state(chain: list[dict[str, Any]], baseline_user: str | None) -> str:
    """'waiting' (our message not saved yet), 'answering', or 'done'."""
    if not chain or chain[0].get("role") != "user" or chain[0].get("id") == baseline_user:
        return "waiting"
    last = chain[-1]
    if last.get("role") == "assistant" and last.get("end") is True and last.get("status") in TERMINAL:
        return "done"
    if last.get("status") in ("finished_with_error", "error", "cancelled"):
        return "done"
    return "answering"


INVISIBLE = re.compile(r"\ue200[^\ue200\ue201]{0,400}\ue201|[\ue200-\ue2ff]")


def clean_text(text: str, refs: list[dict[str, str]]) -> str:
    if len(refs) > 256:
        raise ValueError("too many citations")
    for r in sorted(refs, key=lambda r: -len(r.get("matched", ""))):
        # Only citation markers are replaced: a reference whose matched text is
        # ordinary text (seen: a single space) would otherwise rewrite the answer.
        matched = r.get("matched") or ""
        if matched.strip() and INVISIBLE.search(matched):
            alt = r.get("alt", "")
            if len(alt) > 4096 or len(text) + max(0, len(alt) - len(matched)) * text.count(matched) > 1048576:
                raise ValueError("citation expansion exceeds the text limit")
            text = text.replace(matched, alt)
    return INVISIBLE.sub("", text).strip()


def final_answer(chain: list[dict[str, Any]]) -> str:
    """Only what ChatGPT gave as its answer: final-channel text from the
    assistant, never thoughts, tool calls, tool output or commentary."""
    out = []
    total = 0
    for m in chain[1:]:
        if m.get("role") != "assistant" or m.get("recipient") not in (None, "all"):
            continue
        if m.get("ct") not in ("text", "multimodal_text"):
            continue
        final = m.get("ch") == "final" or (m.get("ch") is None and m.get("end") is True)
        if not final:
            continue
        text = "".join(p for p in m.get("parts", []) if isinstance(p, str))
        text = clean_text(text, m.get("refs") or [])
        total += len(text)
        if total > 1048576:
            raise ValueError("answer exceeds the limit")
        if text:
            out.append(text)
    return "\n\n".join(out)


def main() -> None:
    payload = sys.stdin.buffer.read(1048577)
    if len(payload) > 1048576:
        raise SystemExit("turn exceeds 1 MiB")
    try:
        turn = json.loads(payload)
        if not isinstance(turn, list) or len(turn) > 2048 or not all(isinstance(x, dict) for x in turn):
            raise ValueError
        state = turn_state(turn, None)
        answer = final_answer(turn) if state == "done" else ""
    except (ValueError, TypeError, AttributeError, RecursionError) as error:
        raise SystemExit("invalid turn data") from error
    print(json.dumps({"state": state, "answer": answer}))


if __name__ == "__main__":
    main()
