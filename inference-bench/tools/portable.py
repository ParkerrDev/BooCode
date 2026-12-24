"""Create a standalone offline copy, including assets and their license notices."""

import base64
import json
import re
from pathlib import Path

root = Path(__file__).resolve().parents[1]


def uri(path):
    mime = "font/woff2" if path.suffix == ".woff2" else "image/svg+xml"
    return f"data:{mime};base64," + base64.b64encode(path.read_bytes()).decode()


html = (root / "index.html").read_text()
css = (root / "style.css").read_text()
for font in (root / "fonts").glob("*.woff2"):
    css = css.replace("fonts/" + font.name, uri(font))
html = re.sub(
    r'<link rel="stylesheet" href="style.css"\s*/?>',
    lambda _: "<style>" + css + "</style>",
    html,
)
scripts = re.findall(r'<script defer src="(.*?)"></script>', html)
assert scripts and "app.js" in scripts and "data/runs.js" in scripts
html = re.sub(r'<script defer src=".*?"></script>', "", html)
marks = {f.stem: uri(f) for f in (root / "marks").glob("*.svg")}
code = "const inlineMarks = " + json.dumps(marks) + ";\n"
for name in scripts:
    code += (root / name).read_text() + "\n;\n"
code = code.replace("marks/${markFiles[a.id]}.svg", "${inlineMarks[markFiles[a.id]]}")
notices = "\n".join(f.read_text() for f in sorted(root.glob("*/*license.txt")))
assert "</script" not in code.lower()
html = html.replace(
    "</body>",
    '<script type="text/plain" id="licenses">'
    + notices
    + "</script><script>"
    + code
    + "</script></body>",
)
html = html.replace("mark.svg", uri(root / "mark.svg"))
(root / "InferBench.html").write_text(html)
