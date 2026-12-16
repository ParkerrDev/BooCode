"""Check that repeated paths and bad rows cannot disappear in a lookup."""
from pathlib import Path

from compare import parse_kern, parse_rune


def reject(parser, data, reason):
    try:
        parser(data)
    except ValueError as error:
        if reason not in str(error):
            raise
    else:
        raise SystemExit(f"accepted {reason}")


rune = Path("reference/chat-black.boxes.kn").read_text()
reject(parse_rune, rune.replace('"workspace/main"', '"workspace"', 1), "duplicate Rune path")
reject(parse_rune, rune.replace('  0 "workspace"', '  bad "workspace"', 1), "invalid reference row")
text = rune.split("table texts {")[1].splitlines()[2]
reject(parse_rune, rune.replace(text, text + "\n" + text, 1), "duplicate Rune text")
root = "-1\t0\troot\t0\t0\t10\t10\t-1\n"
child = "0\t1\tbutton\t0\t0\t4\t4\t-1\n"
reject(parse_kern, root + child + child, "duplicate Kern path")
reject(parse_kern, root + root, "invalid parent")

# The missing-image placeholder owns an icon and a separately measured alt label.
image = "0\t8\tb0\t0\t0\t51840\t1408\t-1\n"
icon = "1\t3\t~\t0\t0\t1024\t1024\t-1\n"
label = "1\t2\t~\t1408\t0\t3542\t1408\t3542\n"
boxes, widths = parse_kern(root + image + icon + label)
assert boxes["root/b0"] == ("image", 0, 0, 810000, 22000)
assert boxes["root/b0/#0"][0] == "icon"
assert boxes["root/b0/#1"][0] == "text"
assert widths == {"root/b0/#1": 55344}
for role in ("-1", "9"):
    reject(parse_kern, root + image.replace("\t8\t", f"\t{role}\t"), "invalid parent or role")
print("desktop comparison: image children and widths passed, invalid paths, roles and rows rejected")
