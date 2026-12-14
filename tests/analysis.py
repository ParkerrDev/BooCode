"""Exercise the CLI's MCP transport, cached measurements and retry deadline."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile


def serve():
    request = json.loads(input())
    assert request['method'] == 'initialize'
    print(json.dumps({'id': request['id'], 'result': {}}), flush=True)
    assert json.loads(input())['method'] == 'notifications/initialized'
    request = json.loads(input())
    params = request['params']
    assert params['name'] == 'query_models'
    arguments = params['arguments']
    assert arguments['text'] == 'fixture' and arguments['order'] == 'desc'
    assert arguments['sort_by'] == 'evaluations.artificial_analysis_intelligence_index'
    assert {'evaluations.frontiercode-2-0', 'evaluations.terminalbench-4-1'} <= set(arguments['fields'])
    directory = Path(os.environ['PBRAINCODE_HOME'])
    with (directory / 'calls').open('a') as log:
        log.write('query\n')
    if (directory / 'backoff').exists():
        result = {'isError': True, 'content': [{'text': 'HTTP 429. Retry after 120 seconds.'}]}
    else:
        result = {'structuredContent': {
            'source': 'https://example.test/fixture', 'retrieved_at': 'original time',
            'models': [{'name': 'Fixture Low', 'id': 'low', 'values': {
                'evaluations.frontiercode-2-0': 0.57,
                'evaluations.terminalbench-4-1': None,
                'pricing.price_1m_input_tokens': 0.0002,
                'performance_v3.mean_time_to_first_token_seconds': 0.03,
                'evaluations.artificial_analysis_intelligence_index': 21.55}}]}}
    print(json.dumps({'id': request['id'], 'result': result}), flush=True)


def exercise(binary, home):
    env = dict(os.environ, TASTO_HOME=str(home), PBRAINCODE_HOME=str(home), OMARCHYCODE_HOME=str(home), PATH=str(home))

    def lookup(query='fixture', ok=True):
        run = subprocess.run([binary, 'models', query], timeout=8, env=env,
                             text=True, capture_output=True)
        assert (run.returncode == 0) == ok, run.stderr
        return run.stdout if ok else run.stderr

    helper = home / 'artificial-analysis-mcp'
    helper.write_text(f'#!{sys.executable}\n' + Path(__file__).read_text())
    helper.chmod(0o700)
    fresh = lookup()
    assert 'Fixture Low' in fresh and 'original time' in fresh
    assert 'input 0.0002 / output n/a' in fresh and 'first token 0.03 s' in fresh
    assert 'FrontierCode 2.0 57.0% · Terminal-Bench 4.1 n/a' in fresh
    helper.rename(home / 'disabled')
    offline = lookup()
    assert fresh in offline and 'Saved results' in offline
    assert 'Cannot launch' in lookup('different', ok=False)
    (home / 'disabled').rename(helper)
    (home / 'backoff').touch()
    assert 'Retry after 120 seconds' in lookup()
    assert 'rate limit' in lookup('different', ok=False)
    assert fresh in lookup()
    assert (home / 'calls').read_text().splitlines() == ['query', 'query']


if Path(sys.argv[0]).name == 'artificial-analysis-mcp':
    serve()
else:
    with tempfile.TemporaryDirectory() as folder:
        exercise(Path(sys.argv[1]).resolve(strict=True), Path(folder))
    print('PASS: measured prices, unavailable server, exact cache hits and persisted rate limit')
