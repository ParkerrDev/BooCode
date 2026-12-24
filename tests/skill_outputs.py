"""Exercise review and revision boundaries without sending any data to a model."""
import json
from pathlib import Path
import sys
import tempfile

from project_skills import NAME, program, setup, teach


FORMAT = 'Preserve words and identifiers. Output only the result without Markdown. '
EXACT = 'Only the answer. No Markdown or explanation. '
RULE = 'Keep the title in sentence case without a final period.'


def reply(home, mode, rule):
    (home/'response').write_text(json.dumps(dict(name=NAME, mode=mode, content=rule)))


def exercise(home, app):
    p = setup(home, app)
    program(home/'curl', """import json, sys
from pathlib import Path
root = Path(__file__).parent
if sys.argv[-1].endswith('/models'):
    print(json.dumps(dict(data=[dict(id='local-test')])))
else:
    req = json.load(sys.stdin)
    schema = req['response_format']['json_schema']['schema']
    assert set(schema['required']) == {'mode','name','content'}
    assert set(schema['properties']['mode']['enum']) == {'general','format','exact'}
    with (root/'samples').open('a') as out:
        print(req['messages'][1]['content'], file=out)
    text = (root/'response').read_text()
    print(json.dumps(dict(choices=[dict(message=dict(content=text))])))
""")
    row = teach(p, 'Return the number of seconds as minutes and seconds. Input is 125.', '02:05')
    for mode, rule, problem in [
        ('exact', 'Express the time as 02:05 for every request.', 'copied'),
        ('exact', '', 'No reusable skill'),
        ('format', FORMAT, 'No reusable skill'),
        ('format', 'A'*1199, 'too long'),
        ('arbitrary', RULE, 'did not return a skill'),
    ]:
        reply(home, mode, rule)
        assert problem in p.brain('skill', 'propose', row, fail=True)
        page = p.brain('skill', 'status')
        assert page['pending'] is None and not page['active']
    row = teach(p, 'Make the title shorter. Add settings', 'Add settings')
    reply(home, 'format', RULE)
    pending = p.brain('skill', 'propose', row)['pending']
    assert pending['change']['content'] == FORMAT+RULE
    [saved] = p.brain('skill', 'approve', pending['ticket'])['active']
    row = teach(p, 'Also give a rationale for the title.', 'Add settings\nThe summary fits.')
    reply(home, 'general', FORMAT+RULE+' Explain the title.')
    pending = p.brain('skill', 'propose', row, NAME, saved['revision'])['pending']
    assert pending['change']['calls'] == 2
    assert pending['change']['content'] == RULE+' Explain the title.'
    assert p.brain('skill', 'discard', pending['ticket'])['active'] == [saved]
    row = teach(p, 'Classify a missing record using label 404.', '404')
    reply(home, 'exact', EXACT+'Use 404 for missing records.')
    pending = p.brain('skill', 'propose', row, NAME, saved['revision'])['pending']
    assert pending['change']['content'] == EXACT+'Use 404 for missing records.'
    [new] = p.brain('skill', 'approve', pending['ticket'])['active']
    draft = p.brain('skill', 'use', NAME, new['revision'])['draft']
    assert new['content'] in draft and FORMAT not in draft
    assert p.brain('skill', 'undo', NAME, new['revision'])['active'] == [saved]
    assert (p.root/'calls').read_text().splitlines() == ['provider']*4


if __name__ == '__main__':
    if not __debug__:
        raise SystemExit('Enable assertions')
    with tempfile.TemporaryDirectory() as directory:
        exercise(Path(directory), Path(sys.argv[1]).resolve(strict=True))
    print('PASS output modes, short answers, fixed labels, approval, discard and rollback')
