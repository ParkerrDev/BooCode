"""Repeat both skill workloads in opposite build orders with one local model."""
import argparse
import json
from pathlib import Path
import subprocess
import sys
import tempfile

ORDER = ('before', 'release', 'release', 'before')
SUITES = ('skill_transfer', 'skill_changes')


def run(binary, suite):
    with tempfile.TemporaryDirectory() as directory:
        output = Path(directory)/'observations.json'
        script = Path(__file__).with_name(suite+'.py')
        subprocess.run([sys.executable, '-B', script, binary, output], check=True, timeout=300)
        return json.loads(output.read_bytes())


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('before', type=Path)
    parser.add_argument('release', type=Path)
    parser.add_argument('output', type=Path)
    args = parser.parse_args()
    if not __debug__ or args.output.exists():
        parser.error('Enable assertions and use a new file')
    data = []
    model = None
    for stage in ORDER:
        entry = dict(stage=stage)
        for suite in SUITES:
            print(stage, suite, flush=True)
            sample = run(getattr(args, stage), suite)
            model = model or sample['model']
            assert sample['model'] == model
            entry[suite] = sample
        data.append(entry)
    with args.output.open('x') as stream:
        print(json.dumps(data, indent=2), file=stream)
