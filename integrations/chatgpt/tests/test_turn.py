"""Offline tests of how chatgpt-agent reads a ChatGPT turn.

The chain below has the shape the conversation API returned for a real
turn on 2026-12-07 (thinking, tool calls, commentary, then the final answer).
"""

import importlib.machinery
import importlib.util
import sys
import unittest
from pathlib import Path

BIN = Path(__file__).resolve().parent.parent / "bin" / "chatgpt-agent"
loader = importlib.machinery.SourceFileLoader("chatgpt_agent", str(BIN))
spec = importlib.util.spec_from_loader("chatgpt_agent", loader)
ca = importlib.util.module_from_spec(spec)
sys.modules["chatgpt_agent"] = ca
loader.exec_module(ca)


def msg(i, role, ct, ch=None, recipient="all", end=False, status="finished_successfully", parts=(), refs=(), name=None):
    return {"id": i, "role": role, "name": name, "ct": ct, "ch": ch, "recipient": recipient, "end": end,
            "status": status, "parts": list(parts), "refs": list(refs), "error": None}


FINAL = ("The secret word is **marmalade**.\n\nDownload it: "
         "[red-square.png](sandbox:/workspace/scratch/e0cc/red-square.png) and "
         "[the wallpaper](https://chatgpt.com/library?file_id=libfile_fde3_f-009e_8fb4&account_id=personal)")

CHAIN = [
    msg("u1", "user", "text", parts=["Reply with the secret word"]),
    msg("a1", "assistant", "thoughts", parts=[]),
    msg("a2", "assistant", "text", ch="commentary", parts=["Let me check the file first."]),
    msg("a3", "assistant", "code", recipient="container.exec", parts=["ls /mnt/data"]),
    msg("t1", "tool", "execution_output", name="container.exec", parts=["secret.txt"]),
    msg("t2", "tool", "multimodal_text", ch="commentary", name="image_gen",
        parts=[{"type": "image_asset_pointer", "asset": "sediment://file_00000000d4b4", "name": None}]),
    msg("a4", "assistant", "reasoning_recap", parts=["Thought for 21s"]),
    msg("a5", "assistant", "text", ch="final", end=True, parts=[FINAL]),
]


class TurnTests(unittest.TestCase):
    def test_final_answer_only(self):
        text = ca.final_answer(CHAIN)
        self.assertTrue(text.startswith("The secret word is **marmalade**."))
        self.assertNotIn("Let me check", text)
        self.assertNotIn("Thought for", text)
        self.assertNotIn("ls /mnt/data", text)

    def test_state(self):
        self.assertEqual(ca.turn_state(CHAIN, None), "done")
        self.assertEqual(ca.turn_state(CHAIN, "u1"), "waiting")
        self.assertEqual(ca.turn_state(CHAIN[:4], None), "answering")
        self.assertEqual(ca.turn_state([], None), "waiting")
        streaming = CHAIN[:-1] + [dict(CHAIN[-1], status="in_progress")]
        self.assertEqual(ca.turn_state(streaming, None), "answering")

    def test_files(self):
        got = ca.wanted_files(CHAIN)
        kinds = [(w["kind"], w["ref"]) for w in got]
        self.assertIn(("file", "file_00000000d4b4"), kinds)
        self.assertIn(("library", "libfile_fde3_f-009e_8fb4"), kinds)
        self.assertIn(("sandbox", "/workspace/scratch/e0cc/red-square.png"), kinds)
        sandbox = next(w for w in got if w["kind"] == "sandbox")
        self.assertEqual(sandbox["message"], "a5")

    def test_user_files_are_not_answers(self):
        chain = [msg("u1", "user", "multimodal_text",
                     parts=[{"type": "image_asset_pointer", "asset": "sediment://file_user", "name": None}])]
        self.assertEqual(ca.wanted_files(chain), [])

    def test_citations_cleaned(self):
        raw = "Fact \ue200cite\ue202turn0search1\ue201 here."
        self.assertEqual(ca.clean_text(raw, []), "Fact  here.")
        refs = [{"matched": "\ue200cite\ue202turn0search1\ue201", "alt": "([site](https://x.test))"}]
        self.assertEqual(ca.clean_text(raw, refs), "Fact ([site](https://x.test)) here.")

    def test_names(self):
        ca.check_name("review-1")
        for bad in ("", "../x", "a b", "-x", "x" * 65):
            with self.assertRaises(ca.Fail):
                ca.check_name(bad)

    def test_safe_name(self):
        self.assertEqual(ca.safe_name("../../etc/passwd", "", 1), "passwd")
        self.assertEqual(ca.safe_name("", "image/png", 3), "file-3.png")
        self.assertEqual(ca.safe_name("a/b/Cabin in Winter.jpg", "image/jpeg", 1), "Cabin in Winter.jpg")


class LimitTests(unittest.TestCase):
    def test_at_most_twenty_answering(self):
        import json
        import tempfile
        old = ca.STATE
        with tempfile.TemporaryDirectory() as d:
            ca.STATE = Path(d)
            try:
                (ca.STATE / "chats").mkdir()
                for i in range(ca.MAX_ACTIVE):
                    (ca.STATE / "chats" / f"s{i}.json").write_text(json.dumps({"name": f"s{i}", "pending": {"sent": 1}}))
                (ca.STATE / "chats" / "idle.json").write_text(json.dumps({"name": "idle", "pending": None}))
                self.assertEqual(len(ca.answering("new")), ca.MAX_ACTIVE)
                self.assertEqual(len(ca.answering("s0")), ca.MAX_ACTIVE - 1)
                with self.assertRaises(ca.Fail) as e:
                    ca.send(ca.Chat(name="new"), "hi", [], None)
                self.assertIn("limit is 20", str(e.exception))
            finally:
                ca.STATE = old


class GcTests(unittest.TestCase):
    def test_gc_deletes_only_old_idle_unkept(self):
        import json
        import tempfile
        import time
        old_state, old_js, old_close = ca.STATE, ca.js, ca.close_tab
        deleted = []
        with tempfile.TemporaryDirectory() as d:
            ca.STATE = Path(d)
            ca.js = lambda tab, body, **v: deleted.append(v.get("CID")) or True
            ca.close_tab = lambda tab: None
            try:
                (ca.STATE / "chats").mkdir()
                now = time.time()
                chats = {
                    "old": {"conversation": "c-old", "created": now - 90000},
                    "kept": {"conversation": "c-kept", "created": now - 90000, "keep": True},
                    "busy": {"conversation": "c-busy", "created": now - 90000, "pending": {"sent": now}},
                    "fresh": {"conversation": "c-fresh", "created": now - 90000,
                              "turns": [{"finished": now - 60}]},
                }
                for name, extra in chats.items():
                    (ca.STATE / "chats" / f"{name}.json").write_text(json.dumps({"name": name, **extra}))
                gone = ca.gc(ca.Home(1, 2, "a@b"), 6 * 3600)
                self.assertEqual(gone, ["old"])
                self.assertEqual(deleted, ["c-old"])
                left = sorted(p.stem for p in (ca.STATE / "chats").glob("*.json"))
                self.assertEqual(left, ["busy", "fresh", "kept"])
                self.assertEqual(sorted(ca.gc(ca.Home(1, 2, "a@b"), 0)), ["fresh"])
            finally:
                ca.STATE, ca.js, ca.close_tab = old_state, old_js, old_close


if __name__ == "__main__":
    unittest.main()
