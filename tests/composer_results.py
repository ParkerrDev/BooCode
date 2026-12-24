"""Fail closed on incomplete editing trials and resource readings."""
from copy import deepcopy
from pathlib import Path
import runpy
import sys

root = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(root/'bin'))
import desktop_cost as cost

results = runpy.run_path(str(root/'bin/composer-results'))
analyze = results['analyze']
sample = """drm-client-id: 4
drm-driver: i915
drm-pdev: 0000:01:00.0
drm-engine-render: 42 ns
drm-engine-capacity-render: 2
drm-engine-copy: 0 ns
"""
one = cost.parse_drm(sample)
two = cost.parse_drm(sample.replace('42 ns','58 ns'))
assert cost.gpu_cost(one,two) == {'i915/render':16, 'i915/copy':0}
assert cost.gpu_cost(two,one) is None and cost.gpu_cost({}, {}) is None
assert len({**one,**two}) == 2
assert len({**one,**cost.parse_drm(sample.replace('01:', '02:'))}) == 4
assert cost.gpu_cost(one,{}) is None and results['render'](None) is None
assert results['render']({'other/render': 400}) is None
assert cost.parse_drm('drm-engine-render: 5 ns') == {}
assert cost.report(({'1':(0,1,2)}, {}, 1), ({'2':(0,1,2)}, {}, 10))['cpu'] is None

build = dict(event='build', groups=2, pairs=20, p3='a'*64, t3='b'*64,
             runner='c'*64, size=[1580,980], prompt='Measure this input', key='w')
rows = []
for group,pair,app in results['base']['expected_order'](2,20):
    scale = 1 if app=='p3' else 2
    keys = [dict(key=k,ms=10*scale,capture_ms=2) for k in ('BackSpace','w')*4]
    active = dict(seconds=.3, processes=7, pss_kib=30, rss_kib=44, cpu=8,
                  engines_ns={'i915/render': 1000000})
    rows.append(dict(group=group,pair=pair,app=app, event='trial', ready_ms=100*scale,
                     type_ms=50*scale, key_ms=45*scale, blank_ms=47*scale, capture_ms=8, frames=3,
                     pss_kib=30,rss_kib=44,processors=4,load1=2,idle_cpu=0,processes=7,
                     idle_seconds=1.1, idle_engines_ns=None, edits=keys, activity=active))
report = analyze(build,rows)
assert report['passed'] and report['pooled']['p3']['edit_ms']['n']==320
assert report['pooled']['p3']['idle_render_ms']=={'n':0}
assert report['pooled']['p3']['edit_render_ms']['median']==1


def invalid(change):
    copy = deepcopy(rows)
    change(copy[0])
    try:
        analyze(build,copy)
    except ValueError:
        return
    raise AssertionError('Accepted invalid active samples')


invalid(lambda r:r['edits'].pop())
invalid(lambda r:r['edits'][0].update(key='w'))
invalid(lambda r:r['activity'].update(cpu=-1))
invalid(lambda r:r['activity'].update(seconds=.01))
invalid(lambda r:r['activity'].update(engines_ns={'i915/render':-1}))
invalid(lambda r:r['activity'].update(pss_kib=float('inf')))
invalid(lambda r:r['edits'][2].update(capture_ms=11))
invalid(lambda r:r['edits'][2].update(ms=float('nan')))
slow = [row for row in rows if row['group']==2 and row['app']=='p3']
for row in slow[:2]:
    for edit in row['edits']:
        edit['ms'] = 20
report = analyze(build,rows)
assert report['pooled']['outcomes']['edit_ms.p95']=='p3'
assert report['groups'][1]['outcomes']['edit_ms.p95']=='tie' and not report['passed']
assert list(results['missed_timings']('Orca', 2, report['groups'][1])) == [
    'Both apps tied in group 2 for repeated edits (p95).']
print('PASS repeated edits, missing readings, device identity, counter changes and group p95 loss')
