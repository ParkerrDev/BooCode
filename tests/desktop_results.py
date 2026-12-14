"""Check the desktop release decision with synthetic, paired observations."""
from copy import deepcopy
import hashlib
import json
from pathlib import Path
import runpy
import shutil
import subprocess
import tempfile

module = runpy.run_path(str(Path(__file__).resolve().parents[1]/'bin/input-results'))
analyze = module['analyze']
build = dict(event='build', p3='1'*64, t3='2'*64, runner='3'*64,
             pairs=20, groups=2, size=[1580, 980], prompt='Measure this input', key='w')
rows = []
for group in (1, 2):
    for pair in range(1, 21):
        order = ('p3', 't3') if (group+pair) % 2 == 0 else ('t3', 'p3')
        for app in order:
            scale = 1 if app == 'p3' else 2
            rows.append(dict(event='trial', group=group, pair=pair, app=app,
                             blank_ms=40*scale, ready_ms=100*scale, type_ms=59*scale,
                             key_ms=20*scale, capture_ms=10, frames=4, idle_cpu=0,
                             pss_kib=32, rss_kib=64, load1=1, idle_seconds=1, processes=3))


def invalid(changed):
    try:
        analyze(build, changed)
    except ValueError:
        return
    raise AssertionError('Accepted invalid trial')


assert analyze(build, rows)['passed']
assert not analyze(dict(build, groups=1), rows[:40])['passed']
invalid(rows[:-1])
invalid([rows[1], rows[0], *rows[2:]])
for bad in [dict(key_ms=float('nan')), dict(event='failure'), dict(ready_ms=10),
            dict(pss_kib=90), dict(frames=1), dict(pair=7)]:
    invalid([dict(rows[0], **bad), *rows[1:]])

slower = deepcopy(rows)
second = [r for r in slower if r['group'] == 2 and r['app'] == 'p3']
second[0].update(key_ms=61, idle_cpu=None)
report = analyze(build, slower)
assert report['passed'] and report['groups'][1]['p3']['idle_cpu']['n'] == 19
second[1]['key_ms'] = 60
report = analyze(build, slower)
assert not report['passed'] and report['groups'][1]['p3']['key_ms']['p95'] == 60
assert report['pooled']['outcomes']['key_ms.p95'] == 'p3'
second[1]['key_ms'] = 40
report = analyze(build, slower)
assert not report['passed'] and report['groups'][1]['outcomes']['key_ms.p95'] == 'tie'
print('PASS desktop trial completeness, pairing, resource validity and repeated p95 criteria')


def fork_evidence():
    with tempfile.TemporaryDirectory() as folder:
        root = Path(folder)
        docs = root/'docs'
        docs.mkdir()
        tools = root/'bin'
        tools.mkdir()
        for name in ('bench-desktop', 'bench-fork', 'input-results'):
            shutil.copy(Path('bin')/name, tools)
        refs = docs/'comparison-builds.json'
        shutil.copy(Path('docs')/refs.name, refs)
        ref, = (r for r in json.loads(refs.read_text()) if r['id'] == 'F2-4')
        def digest(name):
            return hashlib.sha256((tools/name).read_bytes()).hexdigest()
        meta = dict(build, reference=ref['id'], source=ref['revision'], t3=ref['sha256'],
                    runner=digest('bench-fork'), engine=digest('bench-desktop'))
        observations = root/'fork.jsonl'
        observations.write_text(''.join(json.dumps(row)+'\n' for row in (meta, *rows)))
        evidence = dict(p3=meta['p3'], observations=hashlib.sha256(observations.read_bytes()).hexdigest())
        (docs/'t35-input-build.json').write_text(json.dumps(evidence))
        args = [tools/'input-results', observations, '--verify']
        refusal = subprocess.run(args, capture_output=True, timeout=5)
        assert refusal.returncode and b'Choose the reference' in refusal.stderr
        args.append('--t35')
        assert json.loads(subprocess.check_output(args, timeout=5))['passed']
        plots = subprocess.check_output([*args, '--plots'], timeout=5)
        assert plots.count(b'<span>T3.5 Code</span>') == 6
        for field, reason in [('t3', 'build'), ('source', 'build'), ('runner', 'runner'), ('engine', 'engine')]:
            changed = dict(meta)
            changed[field] = '0'*len(meta[field])
            observations.write_text(''.join(json.dumps(row)+'\n' for row in (changed, *rows)))
            p = subprocess.run(args, capture_output=True, text=True, timeout=5)
            assert p.returncode and reason in p.stderr


fork_evidence()
print('PASS desktop fork labels, source revision, build and timing scripts')


terminal = dict(build, size=[132, 38], query='ocprobe', key='λ', e3='4'*64, resources='5'*64, cli='6'*64)
terms = []
for g in (1, 2):
    for i in range(21):
        start = ('p3', 'e3') if (i+g) % 2 == 0 else ('e3', 'p3')
        for app in start:
            scale = 1 if app == 'p3' else 2
            terms.append(dict(rows[0], group=g, pair=i, app=app, event='trial' if i else 'warmup',
                              ready_ms=scale*8, palette_ms=scale, query_ms=scale, launch_ms=10*scale,
                              key_ms=scale if i else 99999))
report = analyze(terminal, terms, True)
assert report['passed'] and report['pooled']['p3']['key_ms']['maximum'] == 1
assert report['pooled']['e3']['launch_ms']['n'] == 40
for bad in [dict(event='trial'), dict(launch_ms=82), dict(query_ms=0), dict(key_ms=-1)]:
    try:
        analyze(terminal, [dict(terms[0], **bad), *terms[1:]], True)
    except ValueError:
        continue
    raise AssertionError('Accepted bad terminal calibration')
for i in (2, 5):
    terms[i].update(palette_ms=3, launch_ms=12)
report = analyze(terminal, terms, True)
assert not report['passed'] and report['groups'][0]['outcomes']['palette_ms.p95'] == 'e3'
print('PASS terminal warmup exclusion, complete search timing and palette p95 loss')
