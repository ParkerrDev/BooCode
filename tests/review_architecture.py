"""Replay saved public commit samples through the local review model without changing decisions."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import sqlite3
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
SAMPLES = ('af958dc882ab', '20a59d354fc6', '1d416fab14b4', '89870612ff04',
           'd3a977ea515b', '522e9aa9cedf', '7cf168357d1b', 'e03dcba6b4d3')
HOLDOUT = ('54d36703da9c', '0d70732075ee', '08e44ce7e948', 'a9047b0d592f',
           '035c796c6288', 'bd8bcb17cf55', '06ae4927252f', 'fc0f99a5c54e')
FRAMEWORKS = re.compile(r'\b(Ghostty|Tauri|SwiftUI|React Native|Electron)\b', re.I)
FIELDS = ('change', 'rationale', 'risks', 'plan', 'tests')


def digest(body):
    return hashlib.sha256(body.encode()).hexdigest()


def local(endpoint, payload=None):
    args = ['curl', '--disable', '--noproxy', '*', '--silent', '--fail', '--max-time', '150',
            '--max-filesize', '1048576', '--header', 'Content-Type: application/json']
    if payload:
        args.extend(['--data-binary', '@-'])
    args.append('http://127.0.0.1:8082/v1/' + endpoint)
    data = json.dumps(payload) if payload else ''
    return json.loads(subprocess.check_output(args, input=data, text=True, timeout=155))


def replay(instructions, model, sample):
    body = dict(model=model, temperature=0, max_tokens=1200, stream=False,
                response_format={'type': 'json_object'}, chat_template_kwargs={'enable_thinking': False},
                messages=[{'role': 'system', 'content': instructions}, {'role': 'user', 'content': sample}])
    reply = local('chat/completions', body)
    review = json.loads(reply['choices'][0]['message']['content'])
    assert review['recommendation'] in ('port', 'adapt', 'skip')
    assert all(isinstance(review[key], str) and review[key].strip() for key in FIELDS)
    return review


def saved_reviews(prefixes=SAMPLES):
    keys = ('TASTO_HOME', 'PBRAINCODE_HOME', 'OMARCHYCODE_HOME')
    home = next((Path(os.environ[k]) for k in keys if os.environ.get(k)),
                Path.home() / '.local/share/omarchycode')
    db = sqlite3.connect((home/'state.db').resolve().as_uri() + '?mode=ro', uri=True)
    try:
        keys = ','.join('?' for _ in prefixes)
        rows = db.execute(f"""SELECT sha,model,analysis,sample FROM upstream_reviews
            WHERE substr(sha,1,12) IN ({keys}) AND analysis IS NOT NULL AND sample IS NOT NULL
            LIMIT 17""", prefixes)
        return {sha: (model, json.loads(review), sample) for sha, model, review, sample in rows}
    finally:
        db.close()


def prompts():
    source = (ROOT/'src/upstream/agent.rs').read_text()
    line, = re.findall(r'^const INSTRUCTIONS: &str = (".*");$', source, re.MULTILINE)
    return json.loads(line), (ROOT/'tests/review_platform.txt').read_text()


def assess(samples, prefixes=SAMPLES, baseline=False):
    original, context = prompts()
    model = local('models')['data'][0]['id']
    assert len(samples) == len(prefixes) and 0 < len(model) <= 128
    for prefix in prefixes:
        sha, = [s for s in samples if s.startswith(prefix)]
        old_model, stored, sample = samples[sha]
        assert len(sample.encode()) <= 100000 and old_model == model
        data = json.loads(sample)
        repo = 'herdrdev/herdr' if prefix == 'fc0f99a5c54e' else 'pingdotgg/t3code'
        assert data['repository'] == repo and data['commit']['sha'] == sha
        after = replay(original if baseline else original + '\n\n' + context, model, sample)
        yield dict(sha=sha, model=model, sample_sha256=digest(sample), facts_sha256=None if baseline else digest(context),
                   instructions_sha256=digest(original), prior=stored['recommendation'],
                   previous_mentions=FRAMEWORKS.findall(stored['rationale']),
                   current_mentions=FRAMEWORKS.findall(after['rationale']), review=after)


def compare(directory):
    """Retain observations and hashes, without copying private review data or patches."""
    original, context = prompts()
    result = dict(instructions_sha256=digest(original), facts_sha256=digest(context), cases=[])
    for group, prefixes in [('tuning', SAMPLES), ('holdout', HOLDOUT)]:
        def read(kind):
            lines = (directory/f'{group}-{kind}.jsonl').read_text().splitlines()
            assert len(lines) == len(prefixes)
            return [json.loads(line) for line in lines]
        for prefix, old, new in zip(prefixes, read('baseline'), read('candidate'), strict=True):
            for key in ('sha', 'model', 'sample_sha256', 'instructions_sha256', 'prior'):
                assert old[key] == new[key]
            assert new['sha'].startswith(prefix) and new['instructions_sha256'] == digest(original)
            assert new['facts_sha256'] == digest(context) and old['facts_sha256'] is None
            assert result.setdefault('model', new['model']) == old['model']
            item = dict(group=group, sha=new['sha'], sample_sha256=new['sample_sha256'], stored=new['prior'])
            for label, observation in [('baseline', old), ('candidate', new)]:
                review = observation['review']
                item[label] = review['recommendation']
                item[label+'_sha256'] = digest(json.dumps(review, sort_keys=True))
            result['cases'].append(item)
    return result


def validate(record, check_samples):
    original, context = prompts()
    assert record['instructions_sha256'] == digest(original)
    assert record['facts_sha256'] == digest(context)
    cases = record['cases']
    prefixes = SAMPLES + HOLDOUT
    saved = saved_reviews(prefixes) if check_samples else None
    for prefix, row in zip(prefixes, cases, strict=True):
        assert row['sha'].startswith(prefix) and re.fullmatch('[a-f0-9]{40}', row['sha'])
        assert row['group'] == ('tuning' if prefix in SAMPLES else 'holdout')
        for key in ('baseline', 'candidate', 'sample'):
            assert re.fullmatch('[a-f0-9]{64}', row[key+'_sha256'])
        for key in ('stored', 'baseline', 'candidate'):
            assert row[key] in ('skip', 'port', 'adapt')
        if saved is not None:
            model, review, sample = saved[row['sha']]
            assert model == record['model'] and review['recommendation'] == row['stored']
            assert digest(sample) == row['sample_sha256']


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    action = parser.add_mutually_exclusive_group(required=True)
    action.add_argument('--replay', action='store_true')
    action.add_argument('--compare', type=Path, metavar='DIRECTORY')
    action.add_argument('--check', action='store_true')
    action.add_argument('--verify-samples', action='store_true')
    parser.add_argument('--holdout', action='store_true')
    parser.add_argument('--baseline', action='store_true')
    args = parser.parse_args()
    if not __debug__:
        sys.exit('run without optimization to check the stored samples')
    if not args.replay and (args.holdout or args.baseline):
        parser.error('use --holdout and --baseline with --replay')
    if args.replay:
        prefixes = HOLDOUT if args.holdout else SAMPLES
        for row in assess(saved_reviews(prefixes), prefixes, args.baseline):
            print(json.dumps(row), flush=True)
    elif args.compare:
        report = compare(args.compare)
        validate(report, False)
        print(json.dumps(report, indent=2))
    else:
        report = json.loads((ROOT/'docs/upstream-replay.json').read_text())
        validate(report, args.verify_samples)
        print('PASS 16 paired reviews' + (' and saved commit samples' if args.verify_samples else ''))
