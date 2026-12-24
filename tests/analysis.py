"""Exercise the CLI's scores: one reading, the saved copy and a dead source."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

PAGE = '<script type="module" src="/assets/index-Fixture1.js"></script>'
SCRIPT = ('var a={fetchedAt:`2026-12-22T08:00:00Z`,models:[{id:`fixture-low`,name:`Fixture`,'
          'variant:`Fixture (low)`,labName:`Test`,open:!1,deprecated:!1,intelligence:21.55,'
          'cost:.03,inputPrice:.0002,speed:120}]};')


def curl():
    """What the site would answer, or a failure once `down` exists."""
    home = Path(os.environ['PBRAINCODE_HOME'])
    address = sys.argv[-1]
    with (home / 'calls').open('a') as log:
        log.write(address + '\n')
    if (home / 'down').exists():
        print('curl: (22) The requested URL returned error: 429', file=sys.stderr)
        sys.exit(22)
    answers = {
        'https://slopalytics.com/': PAGE,
        'https://slopalytics.com/assets/index-Fixture1.js': SCRIPT,
        'https://slopalytics.com/data/t3-usage.json': json.dumps({'schemaVersion': 4, 'models': [
            {'day': '2026-12-21', 'model': 'Fixture', 'turns': 5000}]}),
    }
    sys.stdout.write(answers[address])


def exercise(binary, home):
    env = dict(os.environ, TASTO_HOME=str(home), PBRAINCODE_HOME=str(home),
               OMARCHYCODE_HOME=str(home), PATH=str(home))

    def lookup(query='fixture', ok=True):
        run = subprocess.run([binary, 'models', query], timeout=8, env=env,
                             text=True, capture_output=True)
        assert (run.returncode == 0) == ok, run.stderr
        return run.stdout if ok else run.stderr

    calls = home / 'calls'
    (home / 'down').touch()
    assert 'No scores are saved' in lookup(ok=False)
    (home / 'down').unlink()
    calls.unlink()
    helper = home / 'curl'
    fresh = lookup()
    assert 'Fixture (low)' in fresh and '2026-12-22' in fresh and '21.55' in fresh, fresh
    assert 'not reported' in fresh and 'https://artificialanalysis.ai/models/fixture-low' in fresh
    read = calls.read_text().splitlines()
    assert len(read) == 3 and all(a.startswith('https://slopalytics.com/') for a in read), read
    helper.unlink()
    assert lookup() == fresh
    assert 'No measured models matched' in lookup('different')
    assert calls.read_text().splitlines() == read


if Path(sys.argv[0]).name == 'curl':
    curl()
else:
    with tempfile.TemporaryDirectory() as folder:
        fake = Path(folder) / 'curl'
        fake.write_text(f'#!{sys.executable}\n' + Path(__file__).read_text())
        fake.chmod(0o700)
        exercise(Path(sys.argv[1]).resolve(strict=True), Path(folder))
    print('PASS: scores read once without a key, exact saved copies and a source that is down')
