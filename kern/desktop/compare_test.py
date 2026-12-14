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
print("desktop comparison: duplicate paths, text ids, bad rows and multiple roots rejected")
