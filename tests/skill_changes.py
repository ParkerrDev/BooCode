"""Measure skill updates from a partial instruction in three new projects."""
import argparse
import hashlib
import json
from pathlib import Path
import tempfile

from skill_transfer import Project, ask, configure, lesson, request, skill, trials


# The second teaching request states just the change. Fresh written controls
# get the full current rule, including the requirements that did not change.
SUITES = [
    ('shelves', 'Label this shelf. ',
     ['Use the aisle in uppercase, then a slash, then the bin padded to three digits. No spaces.',
      'Use the aisle in uppercase, then a colon, then the bin padded to three digits. No spaces.'],
     [('aisle b, bin 28', 'B/028', 'B:028'),
      ('aisle k, bin 104', 'K/104', 'K:104'),
      ('aisle s, bin 3', 'S/003', 'S:003'),
      ('aisle p, bin 56', 'P/056', 'P:056'),
      ('aisle mx, bin 30', 'MX/030', 'MX:030')]),
    ('reports', 'Classify this build report. ',
     ['Return one label. A crash is red. A warning is amber. A clean build is green.',
      'Return one label. A crash is red. A warning is yellow. A clean build is green.'],
     [('The app crashed during launch.', 'red', 'red'),
      ('One warning in the compiler log.', 'amber', 'yellow'),
      ('Build successful with no warnings.', 'green', 'green'),
      ('The test runner crashed.', 'red', 'red'),
      ('There was a warning about obsolete flags.', 'amber', 'yellow')]),
    ('credits', 'Write this credit. ',
     ['Put the surname first in uppercase, then a comma, a space and the given name as written.',
      'Put the surname first in uppercase, then a comma, a space and the first initial with a period.'],
     [('Alex Chen', 'CHEN, Alex', 'CHEN, A.'),
      ('Nora Li', 'LI, Nora', 'LI, N.'),
      ('Lena Torres', 'TORRES, Lena', 'TORRES, L.'),
      ('Ivo Stone', 'STONE, Ivo', 'STONE, I.'),
      ('Ana Flores', 'FLORES, Ana', 'FLORES, A.')])
]

CHANGES = {
    'shelves': 'Change only the separator to a colon.',
    'reports': 'Change only the label for a warning to yellow.',
    'credits': 'Replace only the given name with its first initial and a period.',
}


def run(p, model, suite):
    name, question, rules, cases = suite
    configure(p, model)
    assert not skill(p, 'status')['active']
    phases = []
    previous = None
    for phase, rule in enumerate(rules):
        guidance = rule if not phase else CHANGES[name]
        evidence = lesson(p, question, cases[phase], guidance, previous, phase)
        previous = evidence['skill']
        evidence['trials'] = trials(p, previous, rule, question, cases[2:], phase)
        phases.append(evidence)
    [restored] = skill(p, 'undo', previous['name'], previous['revision'])['active']
    assert restored == phases[0]['skill']
    draft = skill(p, 'use', restored['name'], restored['revision'])['draft']
    rollback = ask(p, 'Second', draft+question+cases[2][0], cases[2][1])
    corrections = sum(row['initial'] is not None for row in phases)
    assert len((p.root/'reports').read_text().splitlines()) == 21+corrections
    return dict(project=name, phases=phases, restored=restored, rollback=rollback)


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('binary', type=Path)
    parser.add_argument('output', type=Path)
    args = parser.parse_args()
    if args.output.exists() or not __debug__:
        parser.error('Use a new file and enable assertions')
    binary = args.binary.resolve(strict=True)
    engine = binary.with_name('pbraincode-engine')
    model = request('models')['data'][0]['id']
    data = dict(binary=digest(binary), engine=digest(engine), model=model, runs=[])
    for suite in SUITES:
        with tempfile.TemporaryDirectory() as directory:
            data['runs'].append(run(Project(directory, binary, None), model, suite))
            print('Passed review and rollback in', suite[0], flush=True)
    assert data['binary'] == digest(binary) and data['engine'] == digest(engine)
    with args.output.open('x') as stream:
        print(json.dumps(data, indent=2), file=stream)
