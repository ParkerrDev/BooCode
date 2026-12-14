"""Check the offline goal inventory against small changes to the evidence."""
from pathlib import Path
import json
import runpy
import shutil
import subprocess
import tempfile


with tempfile.TemporaryDirectory() as directory:
    root = Path(directory)
    docs = root/'docs'
    docs.mkdir()
    (root/'bin').mkdir()
    script = root/'bin/goal'
    shutil.copy('bin/goal', script)
    for name in ('goal.md', 'progress.md', 't3-baseline.json', 't3-changes.json',
                 'desktop-phone-checks.json', 't3-review.json'):
        shutil.copy(Path('docs')/name, docs)
    shutil.copy('docs/preference-recovery-checks.json', docs)
    hooks = runpy.run_path('bin/goal')
    inputs = hooks['RECOVERY_INPUTS']
    phone = docs/'phone-recovery-checks.json'
    shutil.copy('docs/phone-recovery-checks.json', phone)
    for paths in [*inputs.values(), hooks['PHONE_INPUTS']]:
        for name in paths:
            (root/name).parent.mkdir(exist_ok=True, parents=True)
            shutil.copy(name, root/name)

    def check(*flags, ok=True):
        p = subprocess.run([script, *flags], capture_output=True, text=True, timeout=5)
        assert (p.returncode == 0) == ok, p.stderr
        return p.stdout if ok else p.stderr

    assert check('--command').strip() in (docs/'goal.md').read_text()
    data = json.loads(check('--json'))
    assert sum(data['states'].values()) == len(data['checks'])
    assert set(data['by_area']) == set('ABCDEF')
    assert set(data['workflows']) == set(data['daily'])
    assert set(data['phone_checks']) == set(hooks['PHONE_SUITES']) | {'D2-install','D2-reconnect'}
    changed = root/'remote/phone/src/recovery.rs'
    original = changed.read_bytes()
    changed.unlink()
    stale = json.loads(check('--json'))
    for key, row in data['phone_checks'].items():
        if row['state'] in {'Verified', 'Stale'}:
            assert stale['phone_checks'][key]['state'] == 'Stale'
            assert 'remote/phone/src/recovery.rs' in stale['phone_checks'][key]['changed_inputs']
            assert set(row.get('changed_inputs', ())) <= set(stale['phone_checks'][key]['changed_inputs'])
        else:
            assert stale['phone_checks'][key] == row
    assert stale['states'] == data['states']
    changed.write_bytes(original)
    install = root/'bin/apple-job'
    install.unlink()
    check_device = json.loads(check('--json'))['phone_checks']
    for key in hooks['PHONE_SUITES']:
        assert check_device[key] == data['phone_checks'][key]
    shutil.copy('bin/apple-job', install)
    original = phone.read_bytes()
    fixture = json.loads(original)
    fixture["checks"]["A1-phone-countdown"].update(
        state="Verified", result="PASS a competing desktop turn blocked the stale phone send and kept the draft")
    phone.write_text(json.dumps(fixture))
    assert 'Check both phone countdown results' in check('--json', ok=False)
    fixture = json.loads(original)
    fixture["checks"]["A1-phone-pending"].update(
        state="Verified", result="PASS the desktop won the race and no phone prompts or JPEGs were stored")
    phone.write_text(json.dumps(fixture))
    assert 'Check all three paused follow-up results' in check('--json', ok=False)
    if data['phone_checks']['B3-phone-sync']['state'] == 'Verified':
        for change, message in [('messages', 'Check the phone drafts'),
                                ('mac', 'Check phone sync on the installed clients')]:
            fixture = json.loads(original)
            result = fixture['checks']['B3-phone-sync']['result']
            result[change] = 1 if change == 'messages' else {}
            phone.write_text(json.dumps(fixture))
            assert message in check('--json', ok=False)
        phone.write_bytes(original)
        trio = root/'tests/phone_trio.py'
        trio.unlink()
        affected = json.loads(check('--json'))['phone_checks']
        assert affected['B3-phone-sync']['state'] == 'Stale'
        assert affected['A1-phone-pending'] == data['phone_checks']['A1-phone-pending']
        shutil.copy('tests/phone_trio.py', trio)
    if data['phone_checks']['A1-phone-agents']['state'] == 'Verified':
        for field, value, reason in [('swipes', 0, 'Check cancellation'),
                                     ('running_counts', [2, 1], 'Check cancellation'),
                                     ('linux', {}, 'Check phone agent navigation'),
                                     ('simulator_sha256', '', 'Check phone agent navigation')]:
            fixture = json.loads(original)
            item = fixture['checks']['A1-phone-agents']
            where = item if field == 'simulator_sha256' else item['result']
            where[field] = value
            phone.write_text(json.dumps(fixture))
            assert reason in check('--json', ok=False)
        phone.write_bytes(original)
        agents = root/'tests/phone_agents.py'
        agents.unlink()
        affected = json.loads(check('--json'))['phone_checks']
        assert affected['A1-phone-agents']['state'] == 'Stale'
        assert affected['B3-phone-sync'] == data['phone_checks']['B3-phone-sync']
        shutil.copy('tests/phone_agents.py', agents)
    fixture = json.loads(original)
    fixture['checks']['D2-install']['command'] = hooks['PHONE_SUITES']['A1-phone-agents']
    phone.write_text(json.dumps(fixture))
    assert 'Physical device evidence required' in check('--json', ok=False)
    fixture = json.loads(original)
    fixture['checks']['D2-install'] = fixture['checks']['B3-phone-recovery']
    phone.write_text(json.dumps(fixture))
    assert 'Physical device evidence required' in check('--json', ok=False)
    fixture = json.loads(original)
    fixture["checks"]["D2-install"].update(state="Verified", result="iPhone signature verified")
    phone.write_text(json.dumps(fixture))
    assert 'Confirm the installed app' in check('--json', ok=False)
    phone.write_bytes(original)
    progress = docs/'progress.md'
    current = progress.read_text()
    entry = next(s for s in current.split('## Daily workflow audit')[1].splitlines() if s.startswith('| Actions | '))
    if data['workflows']['Actions']['state'] != 'Verified':
        assert data['workflows']['Actions']['detail'] in check('--open')
    for replacement, error in [('', 'does not match'), (entry+'\n'+entry, 'Check daily workflow Actions')]:
        progress.write_text(current.replace(entry, replacement, 1))
        assert error in check('--json', ok=False)
    progress.write_text(current)
    assert len(data['changed_sources']) == len(set(data['changed_sources']))
    assert 'A1-method-issues.summaries' in data['reviews'] and 'A1-guide-updating' in data['reviews']
    assert 'A1-guide-keybindings' in check('--open')
    assert 'desktop-input.md' in data['checks']['F2-1']['evidence']
    assert 'terminal-repeat.jsonl' in check('--open')
    assert 'Verified rows by category' in check()
    for key, paths in inputs.items():
        if data['checks'][key]['state'] != 'Verified':
            continue
        changed = root/paths[0]
        changed.write_text(changed.read_text() + '\n')
        altered = json.loads(check('--json'))
        assert altered['checks'][key]['state'] == 'Stale'
        assert altered['checks'][key]['changed_inputs'] == [paths[0]]
        assert altered['states']['Verified'] == data['states']['Verified'] - 1
        shutil.copy(paths[0], changed)
    shutil.copy('bin/bench-fork', root/'bin')
    for name in ('input-build.json', 'interrupted.jsonl', 'connecting.png', 'fresh.png',
                 'reload.png', 'restart.png'):
        shutil.copy(Path('docs')/f't35-{name}', docs)
    shutil.copy('website/measurements.json', root/'website')
    uploads = docs/'phone-files-checks.json'
    shutil.copy('docs/phone-files-checks.json', uploads)
    for name in ('input-results', 'bench-desktop', 'bench-e3', 'bench-rewind', 'terminal_resources.py'):
        shutil.copy(Path('bin')/name, root/'bin')
    for name in ('desktop-input-build.json', 'rewind-checks.json', 'terminal-resources.jsonl', 'terminal-repeat.jsonl',
                 'pbraincode-terminal-loaded.jsonl', 'comparison-builds.json'):
        shutil.copy(Path('docs')/name, docs)
    shutil.copy('website/e3-original.jsonl', root/'website')
    trials = root/'website/desktop-input.jsonl'
    shutil.copy('website/desktop-input.jsonl', trials)
    shutil.copy('website/e3-terminal.jsonl', root/'website')
    shutil.copy('bin/paired-rewind', root/'bin')
    shutil.copy('bin/bench-history', root/'bin')
    shutil.copy('docs/history-search.json', docs)
    shutil.copy('docs/history-search-checks.json', docs)
    shutil.copy('docs/history-search-page.json', docs)
    shutil.copy('docs/history-search-pairs.json', docs)
    shutil.copy('docs/paired-rewind.json', docs)
    shutil.copy('docs/queue-rewind.json', docs)
    shutil.copy('docs/queue-rewind-busy.json', docs)
    for name in ('rewind-load.json', 'browser-grant-checks.json'):
        shutil.copy(Path('docs')/name, docs)
    for source in json.loads((docs/'rewind-load.json').read_bytes())['inputs']:
        (root/source).parent.mkdir(exist_ok=True, parents=True)
        shutil.copy(source, root/source)
    rewind = root/'website/rewind.json'
    shutil.copy('website/rewind.json', rewind)
    for name in ('structured.py', 'phone_review.py'):
        shutil.copy(Path('tests')/name, root/'tests')
    shutil.copy('docs/live-phone-checks.json', docs)
    shutil.copy('docs/action-learning-checks.json', docs)
    shutil.copy('tests/action_learning.py', root/'tests')
    shutil.copy("docs/naming-checks.json", docs)
    for name in ("action_naming.py", "naming_model.py"):
        shutil.copy(Path("tests")/name, root/"tests")
    shutil.copy("docs/branch-checks.json", docs)
    shutil.copy("bin/branch-results", root/"bin")
    branches = root/"website/branches.json"
    shutil.copy("website/branches.json", branches)
    names = root/"website/naming.json"
    shutil.copy("website/naming.json", names)
    learning = root/'website/learning.json'
    shutil.copy('website/learning.json', learning)
    sync = root/'website/sync.json'
    reviews = root/'website/tool-review.json'
    shutil.copy('website/tool-review.json', reviews)
    for name in ('bench-composer', 'desktop_cost.py', 'bench-local', 'bench-release', 'composer-results'):
        shutil.copy(Path('bin')/name, root/'bin')
    shutil.copy('docs/composer-checks.json', docs)
    for scene in Path('docs').glob('f2-*-scene.json'):
        shutil.copy(scene, docs)
    for sample in Path('website').glob('composer-f2-*.jsonl'):
        shutil.copy(sample, root/'website')
    for host in ('linux', 'mac'):
        shutil.copy(Path('docs')/f'choices-{host}.json', docs)
    for name in ('retries-linux', 'retries-mac', 'retry-first-paired', 'retry-repeat',
                 'retry-release-checks', 'skill-retries-mac', 'skill-retries-linux', 'paired-skills',
                 'skill-release-checks', 'effort-release-checks', 'catalog-release-checks',
                 'revision-release-checks', 'skill-revision', 'countdown-recovery', 'phone-delivery',
                 'countdown-release-checks', 'desktop-recovery', 'phone-release-checks', 'effort-live',
                 'choices-linux-retry', 'choices-mac-retry', 'retry-tuned-paired', 'action-retry-checks', 'pre-retry-checks', 'first-retry-checks'):
        shutil.copy(Path('docs')/f'{name}.json', docs)
    for filename in json.loads((docs/'effort-live.json').read_bytes())['sources']:
        shutil.copy(filename, root/filename)
    for tool in ('request-results','bench-actions','bench-routing','bench-requests',
                 'check-knowledge','bench-choices','retry-results','skill-results'):
        shutil.copy(Path('bin')/tool, root/'bin')
    shutil.copy('tests/action_requests.py', root/'tests')
    for manifest in ('request-checks.json', 'choice-checks.json', 'queue-edit-checks.json', 'installed-checks.json'):
        shutil.copy(Path('docs')/manifest, docs)
        for filename in json.loads((docs/manifest).read_text())['inputs']:
            (root/filename).parent.mkdir(parents=True, exist_ok=True)
            shutil.copy(filename, root/filename)
    for name in ['action-requests.json','paired-requests.json','retry-paired.json','skill-transfer-first.json','skill-transfer.json','skill-transfer-third.json', 'skill-transfer-fourth.json', 'skill-transfer-fifth.json']:
        shutil.copy(Path('website')/name, root/'website')
    output = check('--benchmarks')
    assert '800 timed branches' in output
    assert 'Release titles on Omarchy' in output
    titles = root/'website/titles.json'
    original = titles.read_bytes()
    for who, key, value, reason in [('model', 'text', 'Wrong', 'Incorrect title score'),
                                    ('action', 'calls', 1, 'Invalid title replay'),
                                    ('action', 'ms', -1, 'Invalid title timing')]:
        fixture = json.loads(original)
        fixture['runs'][0]['phases'][0]['results'][0][who][key] = value
        titles.write_text(json.dumps(fixture))
        assert reason in check('--benchmarks', ok=False)
    for key, value, reason in [('binary', '0'*64, 'Wrong title comparison build'),
                               ('provider_calls', 99, 'Unexpected title provider call'),
                               ('rollback', [], 'Wrong restored title convention')]:
        fixture = json.loads(original)
        fixture['runs'][1][key] = value
        titles.write_text(json.dumps(fixture))
        assert reason in check('--benchmarks', ok=False)
    titles.write_bytes(original)
    assert 'Phone agent tree on desktop CPUs' in output
    timings = docs/'phone-agent-timings.json'
    previous = timings.read_bytes()
    for number, reason in [(0, 'Check phone tree pairs'), (987654321, 'Phone tree timing samples changed')]:
        fixture = json.loads(previous)
        fixture['hosts']['mac']['pairs_us']['256'][4][1] = number
        timings.write_text(json.dumps(fixture))
        assert reason in check('--benchmarks', ok=False)
    timings.write_bytes(previous)
    assert 'Project skills before and after the output instructions' in output
    comparison = root/'website/skill-comparison.json'
    original_scores = comparison.read_bytes()
    for change, reason in [('stage', 'Wrong skill test order'),
                           ('binary', 'Wrong skill comparison build'),
                           ('answer', 'Different skill score'),
                           ('time', 'Changed skill comparison observations')]:
        cases = json.loads(original_scores)
        sample = cases[1]['skill_changes']
        trial = sample['runs'][0]['phases'][1]['trials'][0]['learned']
        if change == 'stage':
            cases[0], cases[1] = cases[1], cases[0]
        elif change == 'binary':
            sample['binary'] = cases[0]['skill_changes']['binary']
        elif change == 'answer':
            trial['correct'] = not trial['correct']
        else:
            trial['total_ms'] += 1
        comparison.write_text(json.dumps(cases))
        assert reason in check('--benchmarks', ok=False)
    comparison.write_bytes(original_scores)
    assert 'Original replies finished in 0/3 before, 3/3 after.' in output
    escape_trials = docs/'escape-draft.json'
    recorded = escape_trials.read_bytes()
    for key, value, reason in [('binary', '0' * 64, 'Wrong Escape build'),
                               ('finished', False, 'Check the original turn'),
                               ('provider_calls', 2, 'Check the original turn')]:
        altered = json.loads(recorded)
        altered['release']['linux_desktop'][key] = value
        escape_trials.write_text(json.dumps(altered))
        assert reason in check('--benchmarks', ok=False)
    escape_trials.write_bytes(recorded)
    assert '3/3 after a failed save' in output
    draft_trials = docs/'draft-restarts.json'
    draft_bytes = draft_trials.read_bytes()
    for key, value, reason in [('saved', False, 'Unexpected draft recovery'),
                               ('cleared', False, 'Unexpected draft recovery'),
                               ('provider_calls', 1, 'Drafts must stay private'),
                               ('binary', '0' * 64, 'Wrong draft restart build')]:
        altered = json.loads(draft_bytes)
        altered['retry']['mac_terminal'][key] = value
        draft_trials.write_text(json.dumps(altered))
        assert reason in check('--benchmarks', ok=False)
    altered = json.loads(draft_bytes)
    altered['typing']['checkpoints'] = [30]
    draft_trials.write_text(json.dumps(altered))
    assert 'Check the typing checkpoints' in check('--benchmarks', ok=False)
    draft_trials.write_bytes(draft_bytes)
    assert 'Seven learned counts, 164 synthetic requests per build' in output
    assert '123 predictions per case' in output
    assert '35 failed counts, explicit retries' in output
    assert 'Project skills on three fresh projects' in output
    assert '3/3 drafts recovered' in output
    assert '5/5 drafts restored without a message or provider call' in output
    path = docs/'first-send.json'
    original = path.read_bytes()
    for key, value, reason in [('provider_calls', 1, 'did not preserve a private draft'),
                               ('binary', '0' * 64, 'Wrong first send build'),
                               ('draft_restored', False, 'did not preserve a private draft')]:
        broken = json.loads(original)
        broken['release']['mac']['timer'][key] = value
        path.write_text(json.dumps(broken))
        assert reason in check('--benchmarks', ok=False)
    path.write_bytes(original)
    assert '20 races per installed host' in output
    assert 'Installed CLI with the Rune history test build' in output
    assert 'Ten unchanged syncs per route' in output
    for name, group, field, value, reason in [
            ('installed-sync', 'drafts', 'linux', {}, 'Wrong draft sync build'),
            ('installed-sync', 'settings', 'recovery_ms', 1, 'Installed observations changed'),
            ('installed-history', None, 'cli_sha256', '0' * 64, 'Wrong installed history CLI'),
            ('installed-history', 'inputs', 'Cargo.lock', '0' * 64, 'Installed history workload changed')]:
        path = docs / (name + '.json')
        original = path.read_bytes()
        bad = json.loads(original)
        row = bad[group] if group else bad
        row[field] = value
        path.write_text(json.dumps(bad))
        assert reason in check('--benchmarks', ok=False)
        path.write_bytes(original)
    delivery = docs/'phone-delivery.json'
    original = delivery.read_bytes()
    for field, value, reason in [('calls', 21, 'Check phone delivery counts'),
                                 ('lost_ack_rejections', 19, 'Check phone delivery counts'),
                                 ('rejected_edits', 0, 'Check stale phone delivery'),
                                 ('trials', [], 'Check phone delivery counts')]:
        bad = json.loads(original)
        bad['clients']['mac'][field] = value
        delivery.write_text(json.dumps(bad))
        assert reason in check('--benchmarks', ok=False)
    bad = json.loads(original)
    bad['clients']['linux']['trials'][0]['ack_us'] += 1
    delivery.write_text(json.dumps(bad))
    assert 'Changed phone delivery observations' in check('--benchmarks', ok=False)
    delivery.write_bytes(original)
    countdown = docs/'countdown-recovery.json'
    original = countdown.read_bytes()
    for field, value, reason in [('interrupt_ms', 3000, 'Invalid countdown build'),
                                 ('provider_calls', 1, 'reached the provider'),
                                 ('desktop_sha256', '0' * 64, 'Invalid countdown build'),
                                 ('interrupt_ms', 5, 'Changed countdown observations')]:
        bad = json.loads(original)
        bad['release'][1][field] = value
        countdown.write_text(json.dumps(bad))
        assert reason in check('--benchmarks', ok=False)
    countdown.write_bytes(original)
    latest = docs/'desktop-recovery.json'
    original = latest.read_bytes()
    for section, key, value, reason in [
        ('active_turn', 'same_process', False, 'Failed to withdraw'),
        ('active_turn', 'provider_calls', True, 'Failed to withdraw'),
        ('active_turn', 'withdrawn_in_catalog', True, 'Failed to withdraw'),
        ('active_turn', 'ticks_after', 0, 'Failed to withdraw'),
        ('release', 'desktop_sha256', '0' * 64, 'Invalid countdown build'),
        ('release', 'interrupt_ms', 4, 'Changed desktop recovery observations'),
    ]:
        bad = json.loads(original)
        trial = bad[section][0] if section == 'release' else bad[section]
        trial[key] = value
        latest.write_text(json.dumps(bad))
        assert reason in check('--benchmarks', ok=False)
    latest.write_bytes(original)
    effort = docs/'effort-live.json'
    original = effort.read_bytes()
    for field, value, reason in [('actual', 1, 'Wrong saved effort'),
                                 ('expected', 2, 'Invalid effort position'),
                                 ('key', 'Up', 'Changed effort key sequence')]:
        bad = json.loads(original)
        bad['release']['steps'][0][field] = value
        effort.write_text(json.dumps(bad))
        assert reason in check('--benchmarks', ok=False)
    effort.write_bytes(original)
    skills = root/'website/skill-transfer.json'
    original = skills.read_bytes()
    bad = json.loads(original)
    bad['runs'][0]['phases'][1]['trials'][0]['learned']['text'] = 'tampered'
    skills.write_text(json.dumps(bad))
    assert 'Skill measurements changed' in check('--benchmarks', ok=False)
    skills.write_bytes(original)
    replay = docs/'skill-revision.json'
    original = replay.read_bytes()
    bad = json.loads(original)
    bad['release']['replies'][0]['answer'] = 'wrong'
    replay.write_text(json.dumps(bad))
    assert 'Wrong revision total' in check('--benchmarks', ok=False)
    replay.write_bytes(original)
    paired_skills = docs/'paired-skills.json'
    original = paired_skills.read_bytes()
    bad = json.loads(original)
    bad['mac']['received']['sent'] = True
    paired_skills.write_text(json.dumps(bad))
    assert 'Paired skill results changed' in check('--benchmarks', ok=False)
    paired_skills.write_bytes(original)
    retries = docs/'retries-mac.json'
    original = retries.read_bytes()
    for key, value, reason in [('answer', 0, 'Wrong retry answer'),
                               ('retry_us', -1, 'Invalid retry time'),
                               ('retry_us', 1, 'Retry measurements changed')]:
        altered = json.loads(original)
        altered['trials'][0]['count lines in notes0.txt'][key] = value
        retries.write_text(json.dumps(altered))
        assert reason in check('--benchmarks', ok=False)
    retries.write_bytes(original)
    matched = root/'website/retry-paired.json'
    original = matched.read_bytes()
    altered = json.loads(original)
    altered['groups'][0][0]['linux'][0] = 0
    matched.write_text(json.dumps(altered))
    assert 'Different paired retry decision' in check('--benchmarks', ok=False)
    matched.write_bytes(original)
    assert 'Issue branch conventions' in output
    archived = branches.read_bytes()
    for variant, reason in [
        ('answer', 'Incorrect branch score'), ('rollback', 'Wrong restored branch rule'),
        ('tokens', 'Invalid branch token counts'), ('skip', 'Incorrect branch skip'),
        ('order', 'Wrong branch trial order'), ('edit', 'Branch measurements changed'),
        ('lesson', 'Wrong branch approval'), ('id', 'Different branch prompt or answer'),
    ]:
        altered = json.loads(archived)
        run = altered['runs'][1]
        phase = run['phases'][1]
        case = phase['results'][0]
        if variant == 'answer':
            case['model']['correct'] = not case['model']['correct']
        elif variant == 'rollback':
            run['rollback'].pop()
        elif variant == 'tokens':
            case['model']['input_tokens'] = 0
        elif variant == 'skip':
            phase['skipped'][0]['inference'] = 1
        elif variant == 'order':
            case['action'] = case.pop('action')
        elif variant == 'lesson':
            phase['teaching'][-1]['accepted'] = False
        elif variant == 'id':
            case['phrase'] = 'WEB-100 Change Me'
        else:
            case['action']['ms'] += 1
        branches.write_text(json.dumps(altered))
        result = subprocess.run([root/'bin/branch-results'], capture_output=True, text=True, timeout=5)
        assert result.returncode and reason in result.stderr, result.stderr
    branches.write_bytes(archived)
    assert '4,096 messages each' in output
    history = docs/'history-search.json'
    record = history.read_bytes()
    for value, reason in [(None, 'Incomplete or reordered history searches'),
                          (0, 'Invalid history timing'), (1, 'History search measurements changed')]:
        different = json.loads(record)
        rows = different['groups'][1]['samples_us']
        if value is None:
            rows.pop()
        else:
            rows[1][1] = value
        history.write_text(json.dumps(different))
        assert reason in check('--benchmarks', ok=False)
    history.write_bytes(record)
    paired_history = docs/'history-search-pairs.json'
    pair_bytes = paired_history.read_bytes()
    for change, reason in [('build', 'Wrong history comparison build'),
                           ('order', 'Wrong history comparison order'),
                           ('sample', 'Paired history samples changed')]:
        altered = json.loads(pair_bytes)
        if change == 'build':
            altered['binaries']['before'] = altered['binaries']['page']
        elif change == 'order':
            altered['groups'].reverse()
        else:
            altered['groups'][0]['page']['samples_us'][1][1] += 1
        paired_history.write_text(json.dumps(altered))
        assert reason in check('--benchmarks', ok=False)
    paired_history.write_bytes(pair_bytes)
    samples = docs/'choices-mac.json'
    original = samples.read_bytes()
    for field, value, reason in [('estimates', [None] * 128, 'Invalid choice prediction'),
                                  ('estimates', [None], 'Incomplete choice sequence'),
                                  ('responses', '0' * 128, 'Wrong decision sequence')]:
        changed = json.loads(original)
        changed['cases']['switch'][field] = value
        samples.write_text(json.dumps(changed))
        assert reason in check('--benchmarks', ok=False)
    samples.write_bytes(original)
    previous = subprocess.run([root/'bin/request-results', '--installed', root/'bin/bench-routing'],
                              text=True, capture_output=True, timeout=30)
    assert previous.returncode == 1 and 'Installed CLI differs' in previous.stderr
    for changed in ('tests/terminal.py', 'src/provider/grok/reply.rs', 'tests/provider-fixture.py'):
        path = root/changed
        path.write_text('# different input')
        outdated = subprocess.run([root/'bin/request-results', '--installed', root/'bin/bench-routing'],
                                  text=True, capture_output=True, timeout=30)
        assert outdated.returncode == 1 and f'changed at {changed}' in outdated.stderr
        shutil.copy(changed, path)
    choice_test = root/'tests/action_choices.py'
    choice_test.write_text('# different fixture')
    stale = subprocess.run([root/'bin/request-results', '--installed', root/'bin/bench-routing'],
                           text=True, capture_output=True, timeout=30)
    assert stale.returncode == 1 and 'Choice checks changed' in stale.stderr
    shutil.copy('tests/action_choices.py', choice_test)
    requests = root/'website/action-requests.json'
    raw = requests.read_text()
    bad = json.loads(raw)
    bad['linux']['trials']['development'][0]['result'] = '999'
    requests.write_text(json.dumps(bad))
    assert 'Wrong Action or bound arguments' in check('--benchmarks', ok=False)
    requests.write_text(raw)
    pairs = root/'website/paired-requests.json'
    raw = pairs.read_text()
    bad = json.loads(raw)
    bad['groups'][0][0] = dict(reversed(list(bad['groups'][0][0].items())))
    pairs.write_text(json.dumps(bad))
    assert 'Wrong request order' in check('--benchmarks', ok=False)
    pairs.write_text(raw)
    assert 'Visible edits against T3 Code' in output
    edits = root/'website/composer-f2-1.jsonl'
    records = edits.read_text()
    for field, change, reason in [
        ('edits', lambda r: r.pop(), 'Incomplete edit sequence'),
        ('edits', lambda r: r[2].update(key='Return'), 'Incomplete edit sequence'),
        ('activity', lambda r: r.update(cpu=0.001), 'Changed desktop observations'),
    ]:
        lines = records.splitlines()
        row = json.loads(lines[1])
        change(row[field])
        lines[1] = json.dumps(row)
        edits.write_text('\n'.join(lines)+'\n')
        assert reason in check('--benchmarks', ok=False)
    edits.write_text(records)
    runner = root/'bin/desktop_cost.py'
    runner.write_text(runner.read_text()+'\n')
    assert 'Measurement scripts changed' in check('--benchmarks', ok=False)
    shutil.copy('bin/desktop_cost.py', runner)
    assert 'Action learning in 20 fresh projects' in output
    for key, change, message in [
        ('build', {}, 'Unexpected Action learning build'),
        ('second_turn_ms', [], 'Invalid Action learning trial'),
        ('replay_ms', [0]*20, 'Invalid Action learning trial'),
        ('approve_ms', [1]*20, 'Action learning evidence changed'),
    ]:
        altered = json.loads(Path('website/learning.json').read_text())
        altered['runs']['mac'][key] = change
        learning.write_text(json.dumps(altered))
        assert message in check('--benchmarks', ok=False)
    shutil.copy('website/learning.json', learning)
    assert "Project naming conventions" in output
    original = names.read_text()
    bad = json.loads(original)
    bad["runs"]["linux"]["samples"]["program_ns"].pop()
    names.write_text(json.dumps(bad))
    assert "Incomplete naming measurements" in check("--benchmarks", ok=False)
    bad = json.loads(original)
    bad["live"]["comparison"][0]["model"]["correct"] = not bad["live"]["comparison"][0]["model"]["correct"]
    names.write_text(json.dumps(bad))
    assert "Incorrect naming score" in check("--benchmarks", ok=False)
    bad = json.loads(original)
    bad["runs"]["mac"]["samples"]["dispatch_ms"][0] += 1
    names.write_text(json.dumps(bad))
    assert "Naming evidence changed" in check("--benchmarks", ok=False)
    names.write_text(original)
    assert 'First retry after restart' in output
    assert 'Offline project drafts' in output
    choice = docs/'choice-sync.json'
    saved_choices = choice.read_bytes()
    for field, value, problem in [('mac', {}, 'Wrong choice sync build'),
                                   ('race_ms', 1, 'Choice sync samples changed')]:
        changed = json.loads(saved_choices)
        changed['drafts'][field] = value
        choice.write_text(json.dumps(changed))
        assert problem in check('--benchmarks', ok=False)
    choice.write_bytes(saved_choices)
    draft_trials = root/'website/drafts.json'
    source = draft_trials.read_bytes()
    for field, value, message in [('undo_ms', 0, 'Invalid draft sync observation'),
                                  ('mac', {}, 'Wrong draft sync build'),
                                  ('race_ms', 1, 'Draft measurements changed')]:
        changed = json.loads(source)
        changed['sequential'][1][field] = value
        draft_trials.write_text(json.dumps(changed))
        assert message in check('--benchmarks', ok=False)
    changed = json.loads(source)
    changed["gateway_comparison"]["median_ms"]["current"]["retry"] = 1
    draft_trials.write_text(json.dumps(changed))
    assert 'Incorrect gateway median' in check('--benchmarks', ok=False)
    draft_trials.write_bytes(source)
    for field, value, message in [('recovery_ms', 0, 'Invalid sync time'),
                                  ('linux', {}, 'Wrong sync build')]:
        changed = json.loads(Path('website/sync.json').read_text())
        changed['runs'][0][field] = value
        sync.write_text(json.dumps(changed))
        assert message in check('--benchmarks', ok=False)
    changed = json.loads(Path('website/sync.json').read_text())
    changed['runs'][0]['fallback']['median_ms'] = 0
    sync.write_text(json.dumps(changed))
    assert 'Stale sync median' in check('--benchmarks', ok=False)
    changed = json.loads(Path('website/sync.json').read_text())
    changed['runs'][1]['primary']['samples_ms'].pop()
    sync.write_text(json.dumps(changed))
    assert 'Incomplete sync observations' in check('--benchmarks', ok=False)
    shutil.copy('website/sync.json', sync)
    assert 'Tool decisions over loopback' in output
    for field, change, message in [('allow', True, 'Invalid tool decision observation'),
                                   ('observed_ms', -1, 'Invalid tool decision observation')]:
        altered = json.loads(Path('website/tool-review.json').read_text())
        altered['hosts']['mac']['trials'][0][field] = change
        reviews.write_text(json.dumps(altered))
        assert message in check('--benchmarks', ok=False)
    altered = json.loads(Path('website/tool-review.json').read_text())
    altered['hosts']['linux']['median_ack_ms'] = 0
    reviews.write_text(json.dumps(altered))
    assert 'Stale tool decision summary' in check('--benchmarks', ok=False)
    shutil.copy('website/tool-review.json', reviews)
    compared = len(json.loads((docs/'composer-checks.json').read_text())['runs'])
    assert 'Phoenix was faster in group 1 for repeated edits (p95).' in output
    assert 'Phoenix was faster in group 1 for adding one letter (p95).' in output
    assert output.count('Repeated edits') == 2 * compared
    assert output.count('Launch to prompt') == 2 * (1 + compared)
    assert output.count('Launch to search') == 2
    assert '16/30 for T1' in output and 'T3Libre' in output
    assert output.count('Launch to query') == 2 and 'linux-x86_64' in output
    assert 'Rewind in P3 Code' in output
    assert '20 measured pairs per group' in output
    pairs = docs/'paired-rewind.json'
    original_pairs = json.loads(pairs.read_text())
    for field, value, reason in [('warmup', False, 'Invalid paired Rewind observation'),
                                 ('build', 'queue', 'Invalid paired Rewind observation'),
                                 ('ms', 0, 'Invalid paired Rewind observation'),
                                 ('ms', 100, 'Paired Rewind samples changed')]:
        sample = json.loads(json.dumps(original_pairs))
        sample['rows'][0][field] = value
        pairs.write_text(json.dumps(sample))
        assert reason in check('--benchmarks', ok=False)
    shutil.copy('docs/paired-rewind.json', pairs)
    assert 'Physical iPhone timing is open' in output
    assert 'No paired timings or winner' in output
    screen = docs/'t35-reload.png'
    screen.write_bytes(b'changed')
    assert 'Invalid T3.5 setup evidence' in check('--benchmarks', ok=False)
    shutil.copy('docs/t35-reload.png', screen)
    release = json.loads(uploads.read_text())
    for field in ('median_ms', 'verified', 'duplicates_rejected'):
        altered = dict(release, transfer=dict(release['transfer'], **{field: 0}))
        uploads.write_text(json.dumps(altered))
        assert 'Invalid upload timing' in check('--benchmarks', ok=False)
    uploads.write_text(json.dumps(release))
    runner = root/'bin/check-lan'
    runner.write_text(runner.read_text()+'\n')
    assert 'Upload test changed' in check('--benchmarks', ok=False)
    shutil.copy('bin/check-lan', runner)
    runs = json.loads(rewind.read_text())
    runs['mac']['groups'][1]['samples'][0]['warmup'] = False
    rewind.write_text(json.dumps(runs))
    assert 'Invalid rewind observation' in check('--benchmarks', ok=False)
    runs['mac']['groups'][1]['samples'][0]['warmup'] = True
    runs['linux']['groups'][0]['summary'][1]['p95'] = 0
    rewind.write_text(json.dumps(runs))
    assert 'Stale rewind summary' in check('--benchmarks', ok=False)
    shutil.copy('website/rewind.json', rewind)
    current = docs/'queue-rewind.json'
    fresh = json.loads(current.read_text())
    fresh['mac']['sha256'] = '0'*64
    current.write_text(json.dumps(fresh))
    assert 'Wrong rewind release' in check('--benchmarks', ok=False)
    shutil.copy('docs/queue-rewind.json', current)
    loaded = docs/'queue-rewind-busy.json'
    checked = json.loads(loaded.read_text())
    checked['linux']['groups'][1]['summary'][1]['p95'] = 0
    loaded.write_text(json.dumps(checked))
    assert 'Stale rewind summary' in check('--benchmarks', ok=False)
    shutil.copy('docs/queue-rewind-busy.json', loaded)
    trial = docs/'rewind-load.json'
    saved = trial.read_bytes()
    for item, key, value, reason in (
        ('queue1','simulator',False,'Wrong concurrent Rewind workload'),
        ('current2','request_ns',0,'Wrong inference coverage'),
        ('live','harness','0'*64,'Wrong Rewind workload script'),
        ('model','requests',[],'Wrong inference coverage'),
    ):
        data = json.loads(saved)
        data['runs'][item][key] = value
        trial.write_text(json.dumps(data))
        assert reason in check('--benchmarks', ok=False)
    data = json.loads(saved)
    data['runs']['current1']['requests'][1]['start'] = -10**12
    trial.write_text(json.dumps(data))
    assert 'Invalid inference interval' in check('--benchmarks', ok=False)
    trial.write_bytes(saved)
    new_trial = root/'website/e3-terminal.jsonl'
    shutil.copy(root/'website/e3-original.jsonl', new_trial)
    assert 'Different P3 Code release' in check('--benchmarks', ok=False)
    shutil.copy('website/e3-terminal.jsonl', new_trial)
    manifest = docs/'comparison-builds.json'
    saved = manifest.read_text()
    manifest.write_text(json.dumps(json.loads(saved)[:-1]))
    assert 'missing or duplicate IDs' in check('--benchmarks', ok=False)
    manifest.write_text(saved)
    e3 = root/'website/e3-original.jsonl'
    terminal = e3.read_text()
    records = list(map(json.loads, terminal.splitlines()))
    records[0]['source'] = '0'*40
    e3.write_text('\n'.join(map(json.dumps, records)))
    assert 'Different E3 Code source' in check('--benchmarks', ok=False)
    e3.write_text(terminal)
    original = trials.read_bytes()
    merged = trials.read_text().splitlines()
    trials.write_text('\n'.join(merged[:-1]))
    assert 'Incomplete comparison' in check('--benchmarks', ok=False)
    change = json.loads(merged[1])
    change['load1'] += 1
    trials.write_text('\n'.join([merged[0], json.dumps(change), *merged[2:]]))
    assert 'Observations changed' in check('--benchmarks', ok=False)
    trials.write_bytes(original)
    second = docs/'terminal-repeat.jsonl'
    records = list(map(json.loads, second.read_text().splitlines()))
    records[0]['median'] += 1
    second.write_text('\n'.join(map(json.dumps, records)))
    assert 'Stale timing' in check('--benchmarks', ok=False)
    second.write_text('\n'.join(map(json.dumps, records[1:])))
    assert 'Incomplete comparison' in check('--benchmarks', ok=False)
    progress = docs/'progress.md'
    text = progress.read_text()
    row = next(line for line in text.split('## Product\n')[1].splitlines() if line.startswith('| A1 |'))
    orig = next(line for line in text.splitlines() if line.startswith('| F2-1 |'))
    progress.write_text(text.replace(orig, '| F2-1 | Original T3 | Partial |'))
    assert 'Missing comparison evidence' in check('--json', ok=False)
    progress.write_text(text.replace(row, row+'\n'+row))
    assert 'duplicate' in check(ok=False)
    progress.write_text(text.replace(row, ''))
    assert 'inventory count' in check(ok=False)
    progress.write_text(text.replace('A1-guide-keybindings', 'A1-guide-missing'))
    assert 'guide reviews' in check(ok=False)
    progress.write_text(text.replace('A1-method-issues.summaries', 'A1-method-wrong'))
    assert 'new method reviews' in check(ok=False)
    progress.write_text(text)
    first = docs/'t3-changes.json'
    changes = json.loads(first.read_text())
    first.write_text(json.dumps(dict(changes, installed_archive_sha256='0'*64)))
    assert 'archive digest' in check('--json', ok=False)
    first.write_text(json.dumps(dict(changes, transitions=changes['transitions'][:-1])))
    assert 'reference snapshot' in check('--open', ok=False)
    last = changes['transitions'][-1]
    tip = last['to']
    last['to'] = '0'*40
    first.write_text(json.dumps(changes))
    assert 'reference changed' in check('--json', ok=False)
    last['to'] = tip
    changes['transitions'][0]['to'] = '0'*40
    first.write_text(json.dumps(changes))
    assert 'reference changed' in check('--open', ok=False)
    changes['transitions'][0]['to'] = changes['transitions'][1]['from']
    changes['union']['methods'] += 1
    first.write_text(json.dumps(changes))
    assert 'totals disagree' in check('--json', ok=False)
    print('PASS goal command, benchmark evidence, incomplete trials, stale references and totals')
