"""Run the installed OpenCode against a loopback model in an isolated home."""
from http.server import BaseHTTPRequestHandler, HTTPServer
import json
import os
from pathlib import Path
import sqlite3
import subprocess
import sys
import tempfile
import threading
import time


class Reply(BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def do_POST(self):
        size = int(self.headers.get('Content-Length', '0'))
        if not 1 <= size <= 2_000_000 or self.path != '/v1/chat/completions':
            self.send_error(400)
            return
        request = json.loads(self.rfile.read(size))
        effort = request.get("reasoning_effort")
        messages = request.get("messages", [])
        title = any(m.get("role") == "system" and "name conversations" in str(m.get("content"))
                    for m in messages)
        self.server.readings.append(("title" if title else "agent", request.get("model"), effort))
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.end_headers()
        for delta, finish in [({"role": "assistant", "content": f"received {effort}"}, None),
                              ({}, "stop")]:
            part = dict(id="test", object="chat.completion.chunk", model="neon", created=1,
                        choices=[dict(index=0, delta=delta, finish_reason=finish)])
            self.wfile.write(f"data: {json.dumps(part)}\n\n".encode())
        self.wfile.write(b"data: [DONE]\n\n")


def configure(home, port):
    variants = [dict(id=e, body={"reasoning_effort": e}) for e in ("low", "high")]
    base = f"http://127.0.0.1:{port}/v1"
    provider = dict(package="@opencode/ai/providers/openai-compatible", settings=dict(baseURL=base),
                    models={"neon": dict(variants=variants)})
    root = home/".config/opencode"
    root.mkdir(parents=True, exist_ok=True)
    with (root/'opencode.jsonc').open('x') as config:
        json.dump(dict(providers=dict(test=provider)), config)


def dispatch(home, tid, effort):
    env = dict(HOME=str(home), PBRAINCODE_HOME=str(home/'state'), PATH='/usr/bin:/bin',
               LANG='C.UTF-8', XDG_STATE_HOME=str(home/'xdg'))

    def run(*args):
        return subprocess.check_output(args, cwd=home/'project', env=env, timeout=30, text=True).strip()

    with HTTPServer(('127.0.0.1', 0), Reply) as server:
        server.readings = []
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            configure(home, server.server_port)
            version = run('opencode', '--version')
            model = json.loads(run('/omarchycode', 'model', tid))
            assert model == 'test/neon#'+effort
            answer = run('/omarchycode', 'send', tid, 'read this effort')
            calls = server.readings
            print(version, model, calls, answer, flush=True)
            assert [(m, e) for role, m, e in calls if role == 'agent'] == [('neon', effort)]
            assert all(m == 'neon' for _, m, _ in calls)
            assert answer == 'received '+effort
        finally:
            server.shutdown()
            thread.join(timeout=2)


def pick(home, cli, effort, dest):
    from countdown_desktop import start, wait_for, workspace
    from effort_desktop import DRAFT, open_picker, prepare

    project = prepare(home, cli)
    model = 'test/neon#'+effort
    with sqlite3.connect(home/'state/state.db') as db:
        data = json.loads(db.execute('SELECT body FROM interface WHERE id=1').fetchone()[0])
        data['models']['presets'][3] = dict(provider='OpenCode', model=model)
        db.execute('UPDATE interface SET body=? WHERE id=1', [json.dumps(data)])
    db.close()
    desk = workspace('new', 'variant-'+effort+'-'+str(os.getpid()))
    try:
        start(desk, project, cli.with_name('omarchycode-desktop'))
        open_picker(desk, dest)
        workspace('key', desk, 'Down')
        wait_for(lambda: json.loads(project.cli('model', project.tid)) == model)
        time.sleep(.4)
        workspace('shot', desk, dest/'selected.png')
        workspace('key', desk, 'Escape')
        workspace('key', desk, 'ctrl+q')
        wait_for(lambda: 'size 1580x980' not in workspace('windows', desk))
    finally:
        workspace('close', desk)
    session = json.loads((home/'state/desktop-1.json').read_bytes())
    assert session['open'][0]['draft'] == DRAFT
    assert not json.loads(project.cli('messages', project.tid))
    assert not (project.root/'calls').exists()
    return project.tid


def exercise(cli, home, effort, dest):
    tid = pick(home, cli, effort, dest)
    script = Path(__file__).resolve()
    subprocess.run([
        'bwrap', '--unshare-all', '--die-with-parent', '--ro-bind', '/usr', '/usr',
        '--symlink', 'usr/bin', '/bin', '--symlink', 'usr/lib', '/lib',
        '--symlink', 'usr/lib', '/lib64', '--proc', '/proc', '--dev', '/dev',
        '--tmpfs', '/tmp', '--bind', str(home), str(home), '--clearenv',
        '--setenv', 'PATH', '/usr/bin:/bin', '--setenv', 'HOME', str(home),
        '--ro-bind', str(cli), '/omarchycode', '--ro-bind', str(script), '/variant.py',
        '--chdir', str(home), '/usr/bin/python3', '-B', '/variant.py', 'inside', tid, effort,
    ], check=True, timeout=55)


def main():
    cli = Path(sys.argv[1]).resolve(strict=True)
    root = Path(sys.argv[2]).resolve()
    root.mkdir(parents=True, exist_ok=False)
    for effort in ('high', 'low'):
        dest = root/effort
        dest.mkdir()
        with tempfile.TemporaryDirectory() as tmp:
            exercise(cli, Path(tmp), effort, dest)


if __name__ == '__main__':
    if Path(__file__) == Path('/variant.py') and sys.argv[1:2] == ['inside']:
        dispatch(Path.home(), sys.argv[2], sys.argv[3])
    else:
        main()
