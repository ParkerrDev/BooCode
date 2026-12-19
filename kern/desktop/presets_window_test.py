from profile_window_test import *

def configure(db, names):
    profiles, args = [], []
    for i, (name, command, argv) in enumerate(names):
        profiles.append((i + 1, 1, name, command, len(argv), None, None, None))
        args.extend((64*i + j + 1, text) for j, text in enumerate(argv))
    columns = tuple("id version name command argc home usage_file usage_account".split())
    (db/"provider_profiles.ktb").write_bytes(encode(Table(columns, tuple(profiles))))
    (db/"provider_args.ktb").write_bytes(encode(Table(("id", "value"), tuple(args))))

def exact(program, root):
    db, args = profiles(program, root)
    claude = ("Claude", "claude", ["-p"])
    codex = ("Codex", "codex", ["exec", "--skip-git-repo-check", "--sandbox", "workspace-write", "-"])
    grok = ("Grok", "grok", [])
    open_code = ("OpenCode", "opencode", ["run"])
    configure(db, [claude, open_code, codex])
    assert options(program, db) == bytes([1, 4, 2, 3])
    with window(program, root, None, args=args) as w:
        w.key(49, 4)
        w.key(30)
        w.close()
    assert provider(program, db, args) == b"Claude"
    before = (db/"log.ktl").read_bytes()
    configure(db, [("Claude", "echo", ["-p"]), ("OpenCode", "opencode", ["other"]), codex, grok])
    assert options(program, db) == bytes([2, 0, 0, 0])
    with window(program, root, None, args=args) as w:
        w.key(28)
        w.close()
    assert provider(program, db, args) == b"Claude"
    assert saved(program, db, args).endswith(b"\na")
    assert (db/"log.ktl").read_bytes() == before
    print("ok   reordered profiles, changed executable, changed arguments, unsupported Grok and stale send")

if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as d:
        exact(Path(sys.argv[1]).resolve(), Path(d))
