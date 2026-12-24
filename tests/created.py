"""Replay native provider events while racing unlink, cancellation and GitHub reads."""
import json
import os
from pathlib import Path
import sqlite3
import subprocess
import sys
import tempfile
import time

CODEX = '''
import json, sys, time
from pathlib import Path
root = Path.home()
url = "https://github.com/demo/repo/pull/7"

def send(**msg):
    print(json.dumps(msg),flush=True)

def event(number,turn="turn",status="completed",exit_code=0):
    item=dict(type="commandExecution",id=str(number),command="gh pr create --title private-example",
              aggregatedOutput=url,status=status,exitCode=exit_code)
    send(method="item/completed",params=dict(threadId="native",turnId=turn,item=item))

assert sys.argv[1] == "app-server"
assert all(a == "-c" or a.startswith(("mcp_servers.boocode.", "hooks.", "features.hooks=")) for a in sys.argv[2:])
for line in sys.stdin:
    request=json.loads(line)
    if request["method"]=="initialized": continue
    if request["method"]!="turn/start":
        send(id=request["id"],result=dict(thread=dict(id="native")))
        continue
    send(id=request["id"],result=dict(turn=dict(id="turn")))
    event(1,turn="earlier")
    event(2,status="declined")
    event(3,exit_code=1)
    mode=(root/"mode").read_text()
    if mode in ("ignored", "cancel"):
        def notice(stage, item):
            send(method="item/"+stage, params=dict(threadId="native",turnId="turn",item=item))
        first=dict(type="mcpToolCall",id="one",tool="lookup",server="library",status="inProgress",
                   arguments={"token":"private-example"})
        second=dict(first,id="two")
        notice("started", first)
        notice("started", second)
        notice("started", second)
        notice("completed", dict(second,status="failed",error="private-example",durationMs=3))
        notice("completed", dict(first,status="completed",result="private-example",durationMs=17))
        notice("completed", dict(first,status="completed",durationMs=999))
        edit=dict(type="fileChange",id="edit",status="inProgress",
                  changes=[dict(kind={"type":"update"},path="/private-example/lib.rs",diff="private-example")])
        notice("started",edit)
        if mode=="ignored":
            notice("completed",dict(edit,status="completed"))
    if mode!="ignored":
        event(4)
        event(4)
    if mode in ("manual","cancel","replay"):
        for _ in range(500):
            if (root/"continue").exists(): break
            time.sleep(.01)
        event(4)
        event(5)
    send(method="item/completed",params=dict(threadId="native",turnId="turn",
         item=dict(type="agentMessage",text="gh pr create "+url)))
    send(method="turn/completed",params=dict(threadId="native",turn=dict(id="turn",status="completed")))
    break
'''

GH = '''
import json,sys,time
from pathlib import Path
root=Path.home()
if "/actions/runs" in sys.argv[6]:
    print("[]")
    sys.exit()
assert sys.argv[1:7]==["api","--hostname","github.com","--method","GET","repos/demo/repo/pulls/7"]
mode=(root/"mode").read_text()
with (root/"seen").open("a") as f: print("GET",file=f)
if mode in ("manual","cancel"):
    for _ in range(300):
        if (root/"continue").exists(): break
        time.sleep(.01)
if mode=="retry" and (root/"seen").read_text().count("GET")==1:
    sys.exit(1)
print(json.dumps([dict(number=8 if mode=="wrong" else 7,title="test",status="open",head="a"*40,detail="")]))
'''


def wait_for(check):
    for _ in range(180):
        if check():
            return
        time.sleep(.01)
    raise AssertionError("Provider or verification did not reach the expected state")


def check_activity(db,thread,mode):
    rows=db.execute("""SELECT a.title,a.status,d.detail,d.elapsed_ms
        FROM activity a JOIN tool_details d ON a.id=d.activity
        WHERE a.thread=? ORDER BY a.id""",(thread,)).fetchall()
    assert "private-example" not in str(rows)
    assert [r[:2] for r in rows[:2]]==[("Shell","declined"),("Shell","failed")],rows
    assert rows[2:4]==[("lookup","completed","library",17),("lookup","failed","library",3)],rows
    cancelled=mode=="cancel"
    assert rows[4][:3]==("Edit file","interrupted" if cancelled else "completed","lib.rs"),rows
    assert len(rows)==(6 if cancelled else 5),rows
    summary=db.execute("""SELECT tools,problems FROM reply_turns t
        JOIN turn_issues i USING(turn) WHERE t.thread=?""",(thread,)).fetchone()
    assert summary==(len(rows),4 if cancelled else 3),summary


def exercise(root, app):
    project = root/"project"
    project.mkdir()
    data = root/"data"
    for name, stub in [("codex", CODEX), ("gh", GH)]:
        (root/name).write_text(f"#!{sys.executable}\n"+stub)
        (root/name).chmod(0o700)
    url = "https://github.com/demo/repo/pull/7"
    env = dict(HOME=str(root), PATH=f"{root}:/usr/bin:/bin", OMARCHYCODE_HOME=str(data))

    def launch(*args):
        return subprocess.Popen([app, *map(str,args)], cwd=project, env=env, stdout=subprocess.PIPE,
                                stderr=subprocess.PIPE, text=True)

    def cli(*args):
        child = launch(*args)
        out, err = child.communicate(timeout=8)
        assert child.returncode==0, (args, err)
        return json.loads(out)

    other = cli("new",1,"Codex")
    with sqlite3.connect(data/"state.db") as db:
        for mode, reads in [("ignored",0), ("wrong",2), ("retry",2), ("manual",1), ("cancel",1),
                            ("replay",1), ("conflict",1)]:
            (root/"mode").write_text(mode)
            (root/"continue").unlink(missing_ok=True)
            seen = root/"seen"
            seen.write_text("")
            thread = cli("new",1,"Codex")
            if mode=="manual":
                cli("alerts","enable",1,"demo/repo")
            if mode=="conflict":
                cli("alerts","link",other,"demo/repo","pr:7")
            child = launch("send",thread,"test")
            if mode in ("manual","cancel","replay"):
                wait_for(lambda:seen.read_text())
                if mode=="cancel":
                    cli("stop",thread,cli("inspect",thread)["turn"])
                else:
                    if mode=="replay":
                        wait_for(lambda:cli("github","links",thread))
                    cli("github","unlink",thread,url)
                    (root/"continue").touch()
            out,err = child.communicate(timeout=9)
            assert bool(child.returncode)==(mode=="cancel"),(mode,err,out)
            assert "private-example" not in out+err
            if mode in ("ignored","cancel"):
                check_activity(db,thread,mode)
            links = cli("github","links",thread)
            assert bool(links)==(mode in ("retry","conflict")), (mode, links)
            assert seen.read_text().count("GET")==reads, (mode,seen.read_text())
            assert db.execute("SELECT count(*) FROM github_creations").fetchone()==(0,)
            owner = db.execute("SELECT thread FROM ci_owners WHERE target='pr:7'").fetchone()
            if mode=="replay":
                assert owner==(thread,)
                db.execute("DELETE FROM ci_owners WHERE target='pr:7'")
                db.commit()
            else:
                assert owner==((other,) if mode=="conflict" else None), (mode,owner)
    print("PASS: verified PR links, declined and stale commands, retries, cancellation, unlink races, duplicate delivery and existing owners")


with tempfile.TemporaryDirectory() as tmp:
    exercise(Path(tmp), Path(sys.argv[1]).resolve(strict=True))
