"""Pinned store link arguments through the Metal workspace and native clipboard."""
from hashlib import sha256
from pathlib import Path
import struct
import subprocess
import sys
import tempfile

from reference_window_test import SIZE, bind, copied, shortcut, window
from park_window_test import saved


def invoke(args, data=b"", good=True):
    result=subprocess.run(args, input=data, capture_output=True, timeout=14, env={})
    if not good:
        assert result.returncode==2 and not result.stdout, result
        return result.stderr
    assert result.returncode==0 and not result.stderr, result
    return result.stdout


def notice(frame, expected):
    banner=b"".join(frame[row*1420*4:(row*1420+780)*4] for row in range(26))
    digest=sha256(banner).hexdigest()
    assert digest==expected, ("notice",digest,expected)


def links_open_only_threads_of_this_workspace(program, root):
    db=root/"db"
    folder=root/"project"
    folder.mkdir()
    store=program.with_name("store")
    projects=program.with_name("projects")
    packet=struct.pack("<II",0,len(bytes(folder)))+bytes(folder)+b"\1"
    invoke([projects,db,"init"],packet)
    invoke([store,db,"compact"])
    assert invoke([store,db,"thread","1","Codex"])==b"id\n2\n"
    key=invoke([store,db,"workspace-id"]).strip()
    prefix=b"p3code://thread/"+key+b"/"
    own=prefix+b"2"
    foreign=b"p3code://thread/"+("%032x"%(int(key,16)^1)).encode()+b"/2"
    gone=prefix+b"102"
    args=["--workspace",db,"--recovery",root/"private"]
    with window(program,root,None,args=[*args,"--open",own],size=SIZE) as w:
        bind(w)
        shortcut(w)
        copied(w,92,own)
        w.key(30)
        w.close()
    old=saved(program,db,args)
    assert old.endswith(b"1 2 0 1 1 1 1\na"),old
    for fmt in (b"2", " \u2000+002\t".encode()):
        invoke([store,db,"save-layout","1"])
        with window(program,root,None,args=[*args,"--open",fmt],size=SIZE) as w:
            bind(w)
            shortcut(w)
            copied(w,92,own)
            w.close()
        assert saved(program,db,args).endswith(b"1 2 0 1 1 1 1\na")
    print("PASS numeric and local URL reopen Codex thread 2, preserve draft and copy exact URL")
    for url,digest in [
        (foreign,"108e54f6c9fed956488740f07d69e7f22d7ae7fc72ba11409a596752b4f457ef"),
        (gone,"9ddc079c32984ac779ff561080a39f66b976d8edb117829073735797378ce760"),
        (b"9223372036854775807","9ddc079c32984ac779ff561080a39f66b976d8edb117829073735797378ce760")]:
        before=invoke([store,db,"layout"])
        with window(program,root,None,args=[*args,"--open",url],size=SIZE) as w:
            notice(w.initial,digest)
            bind(w)
            shortcut(w)
            copied(w,92,own)
            w.close()
        assert invoke([store,db,"layout"])==before
        assert saved(program,db,args).endswith(b"1 2 0 1 1 1 1\na")
    assert b"Thread no longer exists" in invoke([projects,db,"thread-references","0"],
                                                key+struct.pack("<Q",102),False)
    for bad in ("p3code://thread/x","0","-1","++2","2z","9223372036854775808"," "):
        assert b"--open" in invoke([program,*args,"--open",bad],good=False)
    print("PASS src/thread_link/tests.rs:118 links_open_only_threads_of_this_workspace")


if __name__=="__main__":
    with tempfile.TemporaryDirectory() as folder:
        links_open_only_threads_of_this_workspace(Path(sys.argv[1]).resolve(), Path(folder))
