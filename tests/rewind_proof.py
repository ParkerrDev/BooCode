"""Check that each invalid rewind reaches and fails the intended law."""
from pathlib import Path
import subprocess
import tempfile


def verdict(file):
    return subprocess.run(['bend', file, '--verdict'], timeout=30, text=True,
                          stdout=subprocess.PIPE, stderr=subprocess.STDOUT)


source = Path(__file__).resolve().parents[1]/'proofs/workspace.bend'
verdict(source).check_returncode()
body, laws = source.read_text().split('law changed_turn_prevents_rewind:')
cases = [
    ('Refused{log, phase}', 'before_prompt(log, phase, queue)',
     'changed_turn_prevents_rewind'),
    ('Refused{log, Running{Closed{}}}', 'before_prompt(log, Running{Stopping{}}, queue)',
     'unowned_live_turn_prevents_rewind'),
    ('phase, prior, hold_queue(queue)', 'phase, prompt <> prior, hold_queue(queue)',
     'finished_rewind_keeps_exact_prefix'),
    ('before_prompt(log, Running{Stopping{}}, queue)', 'before_prompt(log, Running{Allowed{}}, queue)',
     'live_rewind_stops_and_parks_original_queue'),
    ('phase, prior, hold_queue(queue)', 'phase, prior, queue',
     'finished_rewind_keeps_exact_prefix'),
]
with tempfile.TemporaryDirectory() as root:
    file = Path(root)/source.name
    for old, new, law in cases:
        if body.count(old) != 1:
            raise RuntimeError(f'Expected one place to change {old}')
        changed = body.replace(old, new)
        if 'prompt <> prior' in new:
            changed = changed.replace('case History{+prior, prompt, tail}', 'case History{+prior, +prompt, tail}')
        file.write_text(changed + 'law changed_turn_prevents_rewind:' + laws)
        result = verdict(file)
        if not result.returncode or f'Location: {law}' not in result.stdout:
            raise RuntimeError(f'Expected rejection by {law}, got {result.stdout}')
        print('PASS', law, 'rejected', new)
