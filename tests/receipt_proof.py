"""Each fault must violate its named law, not just fail to parse."""
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory


def verdict(path):
    return subprocess.run(["bend", path, "--verdict"], text=True, timeout=30,
                          stdout=subprocess.PIPE, stderr=subprocess.STDOUT)


source = Path(__file__).resolve().parents[1] / "proofs/workspace.bend"
verdict(source).check_returncode()
text = source.read_text()
faults = [
    ("      Retired{retired_value}", "      Committed{proposal}",
     "cancellation_fences_late_delivery"),
    ("      Committed{accepted}", "      Retired{accepted}",
     "recovery_acknowledges_the_committed_value"),
    ("      Committed{saved_value}", "      Committed{proposal}",
     "replay_preserves_intervening_edits"),
    ("merge_favorite(agreed, merge_favorite(", "merge_favorite(Missing{}, merge_favorite(",
     "recovery_respects_a_later_deletion"),
    ("merge_favorite(earlier, local, agreed)", "agreed",
     "recovery_keeps_a_new_local_favorite"),
]
with TemporaryDirectory() as folder:
    candidate = Path(folder) / source.name
    for before, after, law in faults:
        if text.count(before) != 1:
            raise RuntimeError(f"Missing unique mutation point for {law}")
        candidate.write_text(text.replace(before, after))
        result = verdict(candidate)
        if not result.returncode or f"Location: {law}" not in result.stdout:
            raise RuntimeError(f"Expected rejection by {law}, got {result.stdout}")
        print("PASS", law, "rejected", after.strip())
