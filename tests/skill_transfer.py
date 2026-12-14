"""Run a local instruction model on fresh, isolated projects across a convention change."""
import argparse
import hashlib
import json
from pathlib import Path
import sys
import tempfile
import time

from action_learning import Project
from naming_model import elapsed, request


SUITES = [
    ('release', 'Write a release title for ',
     ['Use sentence case, a space and the original issue ID in parentheses at the end. No final period.',
      'Updated convention. Lead with the original issue ID in square brackets, a space and the title in sentence case. No final period.'],
     [('UI-91 restore themes', 'Restore themes (UI-91)', '[UI-91] Restore themes'),
      ('PDF-37 fix printing', 'Fix printing (PDF-37)', '[PDF-37] Fix printing'),
      ('SYNC-10 keep drafts', 'Keep drafts (SYNC-10)', '[SYNC-10] Keep drafts'),
      ('MAC-306 resolve paths', 'Resolve paths (MAC-306)', '[MAC-306] Resolve paths'),
      ('CLI-7 display usage', 'Display usage (CLI-7)', '[CLI-7] Display usage')]),
    ('triage', 'Route this support ticket. ',
     ['Use exactly one routing code. Billing requests go to PAY. Sign-in problems go to AUTH. Everything else goes to CARE.',
      'Updated routing. Use exactly one routing code. Billing requests now go to MONEY. Sign-in problems go to LOGIN. Everything else goes to HELP.'],
     [('The invoice lists the same item twice.', 'PAY', 'MONEY'),
      ('I cannot sign in on my phone.', 'AUTH', 'LOGIN'),
      ('Could you refund my duplicate payment?', 'PAY', 'MONEY'),
      ('I am locked out of my account.', 'AUTH', 'LOGIN'),
      ('How do I change the theme?', 'CARE', 'HELP')]),
    ('durations', 'Format this duration. ',
     ['Return the total number of seconds immediately followed by a lowercase s. One minute has sixty seconds.',
      'New format. Use minutes and seconds, each padded to two digits, separated by a colon. No unit labels.'],
     [('One minute and ten seconds', '70s', '01:10'),
      ('Two minutes and five seconds', '125s', '02:05'),
      ('Four minutes and forty seconds', '280s', '04:40'),
      ('Nine seconds', '9s', '00:09'),
      ('Twelve minutes and three seconds', '723s', '12:03')])
]


def configure(p, model):
    p.env['PATH'] += ':/usr/bin:/bin'
    (p.root/'model').write_text(model)
    p.provider.write_text(f"""#!{sys.executable}
import sys
sys.dont_write_bytecode=True
sys.path.insert(0, {str(Path(__file__).resolve().parent)!r})
import naming_model
naming_model.INSTRUCTION = 'Answer only the requested item. No explanation or markdown.'
naming_model.provider()
""")
    p.cli('provider','Second',p.provider)


def ask(p, account, prompt, expected):
    p.thread = p.cli('new','1',account).strip()
    start=time.perf_counter_ns()
    p.cli('send', p.thread, prompt)
    ms = elapsed(start)
    record=json.loads((p.root/'reports').read_text().splitlines()[-1])
    assert record.pop('prompt')==prompt
    return dict(**record, correct=record['text']==expected, ms=ms)


def skill(p,*args):
    return json.loads(p.cli('brain','skill',p.thread,*args,'--consent'))


def lesson(p, question, example, guidance, previous, phase):
    prompt = guidance+'\n\n'+question+example[0]
    expected = example[phase+1]
    initial = None
    teaching = ask(p,'Demo',prompt,expected)
    if not teaching['correct']:
        initial = teaching
        prompt += '\nThe previous answer was incorrect. For this example the exact answer should be '+expected
        teaching = ask(p,'Demo',prompt,expected)
    if not teaching['correct']:
        raise ValueError(f'Cannot teach from an incorrect answer: {teaching}')
    status = skill(p,'status')
    latest = status['source']
    assert latest['prompt']==prompt and latest['answer'].strip()==teaching['text']
    args = [] if previous is None else [previous['name'],previous['revision']]
    start=time.perf_counter_ns()
    proposal = skill(p,'propose',latest['reply'],*args)['pending']
    latency = elapsed(start)
    change = proposal['change']
    assert proposal['current'] and change['previous']==previous
    start=time.perf_counter_ns()
    [saved] = skill(p,'approve',proposal['ticket'])['active']
    save_ms=elapsed(start)
    assert saved['content']==change['content']
    return dict(initial=initial,teaching=teaching,proposal=change,propose_ms=latency,
                save_ms=save_ms,skill=saved)


def trials(p, saved, guidance, question, cases, phase):
    p.thread=p.cli('new','1','Second').strip()
    assert [saved]==skill(p,'status')['active']
    results=[]
    for i, case in enumerate(cases):
        raw=question+case[0]
        expected=case[phase+1]
        row={'input':raw,'expected':expected}
        paths=['plain','written','learned']
        shift=(phase+i)%len(paths)
        for method in paths[shift:]+paths[:shift]:
            start=time.perf_counter_ns()
            if method=='learned':
                prefix=skill(p,'use',saved['name'],saved['revision'])['draft']
                assert saved['content'] in prefix
                row['insert_ms']=elapsed(start)
            else:
                prefix=guidance+'\n\n' if method=='written' else ''
            row[method]=ask(p,'Second',prefix+raw,expected)
            row[method]['total_ms']=elapsed(start)
        results.append(row)
    return results


def run(p, model, suite):
    name, question, conventions, cases=suite
    configure(p,model)
    assert not skill(p,'status')['active']
    phases=[]
    previous=None
    for phase, guidance in enumerate(conventions):
        evidence=lesson(p,question,cases[phase],guidance,previous,phase)
        previous=evidence['skill']
        evidence['trials']=trials(p,previous,guidance,question,cases[2:],phase)
        phases.append(evidence)
    [restored]=skill(p,'undo',previous['name'],previous['revision'])['active']
    assert restored==phases[0]['skill']
    draft=skill(p,'use',restored['name'],restored['revision'])['draft']
    rollback=ask(p,'Second',draft+question+cases[2][0],cases[2][1])
    corrections = sum(row['initial'] is not None for row in phases)
    assert len((p.root/'reports').read_text().splitlines())==21+corrections
    return dict(project=name,phases=phases,restored=restored,rollback=rollback)


if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('binary',type=Path)
    parser.add_argument('output',type=Path)
    args=parser.parse_args()
    if args.output.exists() or not __debug__:
        parser.error('Use a new file and enable assertions')
    binary=args.binary.resolve(strict=True)
    digest=hashlib.sha256(binary.read_bytes()).hexdigest()
    engine=binary.with_name('pbraincode-engine')
    assert engine.is_file()
    model=request('models')['data'][0]['id']
    runs=[]
    for suite in SUITES:
        with tempfile.TemporaryDirectory() as directory:
            result=run(Project(directory,binary,None),model,suite)
            runs.append(result)
            print('Passed review and rollback in',suite[0],flush=True)
    assert digest==hashlib.sha256(binary.read_bytes()).hexdigest()
    with args.output.open('x') as stream:
        json.dump(dict(binary=digest,engine=hashlib.sha256(engine.read_bytes()).hexdigest(),
                       model=model,runs=runs),stream,indent=2)
        stream.write('\n')
