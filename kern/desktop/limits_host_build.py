"""Build the persistent quota host using the checked batch reader and page codec."""
from pathlib import Path
import os
import re
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent


def source():
    batch, page, host = ((HERE / f"limits_{part}.kn").read_text()
                         for part in ("batch", "page", "host"))
    page = re.sub(r"\b(header|reading|size|end|stop|last)\b", r"lp_\1", page)

    def between(data, start, stop):
        if data.count(start) != 1 or data.count(stop) != 1:
            raise ValueError(f"missing or ambiguous limits fragment {start!r}")
        return data[data.index(start):data.index(stop)]

    def splice(text, marker, value):
        if text.count(marker) != 1:
            raise ValueError(f"missing or ambiguous limits hook {marker!r}")
        return text.replace(marker, value)

    batch = splice(batch, "    if fill(0,8)==0 { return 0; }", "")
    batch = splice(batch, " || fill(8,pin(rows))==0", "")
    batch = splice(batch, "var p=argument(3,0);",
                   'var p=end(put(spec,argument(1,0)-1,"/limits-live"));')
    page_code = between(page, "  proc reject()", "  proc main()")
    page_body = between(page, "    if used < 20", "    write(1,page,0,op);")
    fragments = {
        "# HOST_DECL": batch[:batch.index("  proc clock_ms()")] +
                       between(page, "  buf wire[", "  proc reject()"),
        "# HOST_READER": between(batch, "  proc clock_ms()", "  proc fill(") +
                         between(batch, "  proc pin(", "  proc current()") +
                         between(batch, "  proc reader(", "  proc publish("),
        "# HOST_PAGE": page_code,
        "# HOST_RENDER": page_body,
        "# HOST_PROBE": between(batch, "  proc probe(", "  proc main()"),
    }
    for marker, value in fragments.items():
        host = splice(host, marker, value)
    return host


def build(output):
    with tempfile.TemporaryDirectory() as tmp:
        task = Path(tmp) / "limits-host.kn"
        task.write_text(source())
        subprocess.run([os.environ["KERN"], "build", task, "--io", "--spawn", "--opt",
                        "-o", output], check=True, timeout=60)


if __name__ == "__main__":
    build(sys.argv[1])
