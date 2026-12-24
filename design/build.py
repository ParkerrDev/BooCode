"""Builds the design page's data from the audit and the groups.

    python3 -B design/build.py OUT_DIR
"""

import json
import pathlib
import shutil
import sys

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import checklist  # noqa: E402
import groups  # noqa: E402

PULL = "https://github.com/pingdotgg/t3code/pull/"
SIDE = {"match": "t3", "keep": "ours", "decide": "you"}
SIZES = "SML"


def audit():
    rows = {}
    for path in sorted((HERE / "audit").glob("*.json")):
        for row in json.loads(path.read_text()):
            assert row["id"] not in rows, row["id"]
            rows[row["id"]] = row
    return rows


def why(row):
    if row["why"]:
        return row["why"]
    if row["kind"] == "missing":
        return ""
    return "" if not row["deliberate"] else "On purpose."


def item(row):
    return {
        "id": row["id"],
        "title": row["title"],
        "kind": {"missing": "missing", "different": "different", "extra": "ours"}[row["kind"]],
        "t3": row["t3"],
        "ours": row["ours"],
        "why": why(row),
        "suggest": SIDE[row["advice"]],
        "reason": row["reason"],
        "size": row["size"],
        "purpose": row["deliberate"],
        "done": row["id"] in groups.DONE,
    }


def kind(items):
    """What most rows are. A mix reads as different, so its buttons fit both."""
    names = [one["kind"] for one in items]
    for name in ("missing", "ours"):
        if names.count(name) * 4 >= len(names) * 3:
            return name
    return "different"


def audited(rows, used):
    used |= groups.TWICE
    for area, listed in groups.GROUPS.items():
        for name, title, line, suggest, ids in listed:
            items = []
            for one in ids.split():
                assert one not in used, one
                used.add(one)
                items.append(item(rows[one]))
            size = max(items, key=lambda one: SIZES.index(one["size"]))["size"]
            yield {"id": name, "area": area, "title": title, "line": line, "suggest": suggest,
                   "kind": kind(items), "size": size, "done": all(one["done"] for one in items), "items": items}


def ours(rows, used):
    for area, name, title, line, suggest, listed in groups.OURS:
        items = [{"id": f"{name}-{at}", "title": row[0], "kind": "ours", "t3": row[1], "ours": row[2],
                  "why": row[3], "suggest": suggest, "purpose": True} for at, row in enumerate(listed)]
        for one in groups.OURS_ITEMS.get(name, []):
            used.add(one)
        yield {"id": name, "area": area, "title": title, "line": line, "suggest": suggest, "kind": "ours", "items": items}


def new():
    for area, name, title, line, suggest, listed in groups.NEW:
        items = [{"id": f"{name}-{pull}", "title": text, "kind": "new", "suggest": suggest, "link": f"{PULL}{pull}"}
                 for text, pull in listed]
        yield {"id": name, "area": area, "title": title, "line": line, "suggest": suggest, "kind": "new", "items": items}


def main():
    out = pathlib.Path(sys.argv[1])
    out.mkdir(parents=True, exist_ok=True)
    rows, used = audit(), set()
    cards = [*audited(rows, used), *ours(rows, used), *new()]
    missing = sorted(set(rows) - used)
    assert not missing, missing
    names = [card["id"] for card in cards]
    assert len(names) == len(set(names))
    order = [name for name, _ in groups.AREAS]
    cards.sort(key=lambda card: order.index(card["area"]))
    text = json.dumps(cards, ensure_ascii=False)
    assert "\u2014" not in text and "\u2013" not in text, "a dash"
    lines = ",\n".join(json.dumps(card, ensure_ascii=False, separators=(",", ":")) for card in cards)
    (out / "cards.json").write_text(f"[\n{lines}\n]\n")
    asked = [{"topic": topic, "rows": [dict(zip(("title", "state", "how"), row)) for row in rows]}
             for topic, rows in checklist.CHECKLIST]
    assert all(row["state"] in ("done", "part", "you", "no") for one in asked for row in one["rows"])
    (out / "checklist.json").write_text(json.dumps(asked, ensure_ascii=False, indent=1) + "\n")
    shutil.copy(HERE / "page.html", out / "index.html")
    open_cards = [card for card in cards if not card.get("done")]
    print(len(cards), "cards,", len(open_cards), "open,", sum(len(card["items"]) for card in cards), "rows")


main()
