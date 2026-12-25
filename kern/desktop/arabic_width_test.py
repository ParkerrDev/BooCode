"""Check RTL body shaping with explicit Markdown widths on the bundled scene."""

from pixel_test import render
from pathlib import Path
from tempfile import TemporaryDirectory
import sys
BODY="مرحبا بالعالم و `dir_rtl = true`."
def scene(exe,w,text=BODY,anywhere=False):
    s=exe.with_suffix('.scene').read_text()
    s=s[:s.index('table panes')] + '''table panes {
  number project thread provider draft scroll parent
  1 1 7 "Codex" "" ~ ~
}

table messages {
  thread id role body
  7 202 "assistant" "BODY"
}

table markdown_dialect {
 html_as_text hard_breaks autolink autolink_code math_allow_suffix missing_image stream_tables table_tabular_figures table_widest_first table_full_width table_column_rules table_flush_left table_column_align table_pad_x table_pad_y table_head_pad_x table_head_pad_y table_row_hover scroll_wide table_fade table_text_width prose_width prose_center dir_tentative wrap_anywhere wrap_code wide_fade shortcut_keycaps inline_code_pad
 0 0 1 0 0 0 1 1 0 0 -1 0 1 10000 6000 10000 6000 -1 1 24000 0 WIDTH 0 0 ANYWHERE 0 12000 1 6000
}
'''
    return s.replace('0 0 0 "black" 2 0 0','0 0 0 "black" 1 0 0').replace('BODY',text).replace('WIDTH',str(round(w*1000))).replace('ANYWHERE',str(int(anywhere)))
def data(exe,w,text=BODY,anywhere=False):
    with TemporaryDirectory() as d:
        f=Path(d)/'input.kn'
        f.write_text(scene(exe,w,text,anywhere))
        return render(exe,f,720,480)

def band(frame, y):
    surface, text, signal = set(), set(), set()
    for row in range(y, y+22):
        for x in range(400, 692):
            i = 4*(720*row+x)
            b, g, r = frame[i:i+3]
            if b == g == r == 24:
                surface.add(x)
            if b == g == r and r >= 80:
                text.add(x)
            if r > 80 and r > 2*g and b < r:
                signal.add(x)
    return surface, text, signal


def check(exe):
    # A six-point code inset and a 196-point measure split the pill
    # across two lines. The period belongs to the RTL prose on its left.
    frame = data(exe, 196)
    first, _, code = band(frame, 111)
    last, dot, tail = band(frame, 133)
    assert first and code and last and dot and tail, "missing wrapped code"
    assert max(dot) < min(last), "trailing punctuation crossed the pill"
    assert max(last) >= max(tail)+3, "right-side code padding lost"
    print("PASS Arabic code wrap, period and right pad")
    url = "مرحبا بالعالم https://example.org/" + "pathsegment"*8
    off = data(exe, 240, url)
    on = data(exe, 240, url, True)
    assert not band(off, 155)[2] and not band(off, 177)[2]
    for row in (133, 155, 177, 199):
        signal = band(on, row)[2]
        assert signal and min(signal) >= 452, "wrapped link escaped the column"
    print("PASS Arabic link wraps into 240-point column")


if __name__ == "__main__":
    check(Path(sys.argv[1]).resolve())
