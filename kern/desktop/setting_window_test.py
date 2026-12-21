from profile_window_test import *

def pref(db, body):
    path = db/"settings.ktb"
    path.write_bytes(encode(Table(("id", "body"), ((1, body),))))

def check(program, root):
    db, args = profiles(program, root)
    for body, ids in (
        ('{"provider":null,"theme":"black"}', [2, 1, 4, 3]),
        ('{"theme":"light"}', [2, 1, 4, 3]),
        ('{"provider":"Other","theme":"dark"}', [2, 1, 4, 3]),
        ('{"provider":"claude","theme":"black"}', [2, 1, 4, 3]),
        ('{"theme":"black","provider":"OpenCode"}', [4, 2, 1, 3]),
        (r'{"provider":"Cl\u0061ude","theme":"system"}', [1, 2, 4, 3]),
    ):
        pref(db, body)
        actual = options(program, db)
        assert actual == bytes(ids), (body, actual)
    with window(program, root, None, args=args) as w:
        w.key(49,4)
        w.key(30)
        w.close()
    assert provider(program,db,args)==b"Claude"
    disable(db,"Claude")
    assert options(program, db)==bytes([2,4,3,0])
    with window(program, root, None, args=args) as w:
        w.key(28)
        w.key(1)
        w.close()
    assert provider(program,db,args)==b"Claude"
    assert saved(program,db,args).endswith(b"\na")
    print("ok   nullable, missing, unavailable, wrong case, exact or escaped preferred provider and hidden fallback")

if __name__=="__main__":
    with tempfile.TemporaryDirectory() as d:
        check(Path(sys.argv[1]).resolve(),Path(d))
