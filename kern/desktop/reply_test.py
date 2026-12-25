"""Drive the native Reply pick, source check, edit and private handover offscreen."""
from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys
from struct import pack
from tempfile import TemporaryDirectory

from harness_test import draw, sample, text
from host import HERE, Workspace, connect, scene_file
from navigation_test import visual
from panes_test import click, editors, fixture, image, point, store
from reply import CHANGED, LIMIT, Reply
from forms.storage import decode, encode
from forms.table import Table


def write(scene, table, columns, rows):
    (scene.directory / (table+".ktb")).write_bytes(encode(Table(tuple(columns.split()), tuple(rows))))


def setup(root, name, body, version=1, message=7):
    scene = fixture(root, name)
    write(scene, "messages", "id thread role body source",
          [(message, 2, "assistant", body, None), (message+1, 11, "assistant", "second", None)])
    # An untouched message has no version row. Its first edit creates version 1.
    revisions = [] if version == 0 else [(message, version)]
    write(scene, "message_versions", "message version", revisions)
    return scene


def pick(scene, w, key="reply-7"):
    pending = Reply.pick(scene, w, *point(w, key))
    assert pending is not None, (key, point(w, key))
    return pending


def refuse(reason, operation, *args):
    try:
        operation(*args)
    except ValueError as err:
        assert str(err) == reason, err
        return
    raise AssertionError("accepted stale or oversized reply")


def snapshot(w):
    data = w.record()[1]
    assert next(n.text.encode() for n in w.tree if n.key == f"pane-{w.active}/prompt") == data
    return f"{w.anchor} {w.focus} {len(data)} {sha256(data).hexdigest()}"


def frozen():
    lines = (HERE / "reference/reply/actions.kn").read_text().split("\n")
    assert lines[:2] == ["table replies {", "  body repeat draft copies anchor focus version note changed snapshots"]
    decoder = json.JSONDecoder()
    for line in lines[2:-2]:
        row = []
        while line.strip():
            item, end = decoder.raw_decode(line.lstrip())
            line = line.lstrip()[end:]
            row.append(item)
        yield row


def replay(root):
    count = 0
    for body, times, draft, copies, a, b, version, note, changed, expected in frozen():
        scene = setup(root, f"case-{count}", body*times, version)
        before = image(scene)
        with connect(scene) as w:
            if draft:
                w.send(31, 1, a, b, draft*copies)
            assert (w.anchor, w.focus) == (a, b)
            prior = w.handover()
            pending = pick(scene, w)
            assert pending.target == (1, 2, 7, version)
            assert w.handover() == prior
            if version == 0:
                # A stored zero is invalid even though an absent row resolves to zero.
                write(scene, "message_versions", "message version", [(7, 0)])
                damaged = image(scene)
                refuse("store: invalid stored value", pending.check)
                assert not pending.checked and image(scene) == damaged
                # Rust sees a newer message in its current history.
                write(scene, "message_versions", "message version", [(7, 1)])
                before = image(scene)
                assert note == CHANGED and not changed
                refuse(note, pending.check)
            else:
                pending.check()
                if changed:
                    assert not note
                    pending.apply(w)
                else:
                    assert note == LIMIT
                    refuse(note, pending.apply, w)
            if not changed:
                assert w.handover() == prior
            results = [snapshot(w)]
            for mods in (2, 3):
                w.send(11, mods, value="z")
                results.append(snapshot(w))
            assert " ".join(results) == expected, (count, results, expected)
        assert image(scene) == before
        count += 1
    assert count == 11
    return count


def markdown(root):
    from paint import Pango, style_ranges
    from contextlib import closing
    from host import LINK, link_ranges
    from io import BytesIO
    from search import Search

    source = "**go** [$a*b*c$](u) $[fake](v)$\n\n$$\n=\n- x\n> y\n$$"
    patch = "~~~diff\n--- a\n+++ b\n-α\n+β\n\n~~~"
    scene = setup(root, "diff-source", patch)
    with connect(scene) as w:
        assert sum(n.kind in (32, 33) for n in w.tree) == 2
        pending = pick(scene, w)
        pending.check()
        pending.apply(w)
        assert w.record()[1] == b"> "+patch.encode().replace(b"\n", b"\n> ")+b"\n\n"

    scene = setup(root, "math-source", source)
    with connect(scene) as w:
        node, = [n for n in w.tree if n.links]
        assert node.text == "go $a*b*c$ $[fake](v)$" and node.spans == ((0, 2, 7),)
        assert node.links == ((3, 10, "u", 0),)
        assert any(n.text == "=\n- x\n> y" for n in w.tree)
        pending = pick(scene, w)
        pending.check()
        pending.apply(w)
        assert w.record()[1] == b"> "+source.encode().replace(b"\n", b"\n> ")+b"\n\n"

    source = ("[Before](/first) ![Drawn **diagram** &amp; 雪](<my pic.png> 'note')\n"
              "[After](/last)\n\n![More][ref]\n\n[ref]: /more '雪 &amp; hint'")
    scene = setup(root, "missing-images", source)
    with connect(scene) as w:
        assert [n.links for n in w.tree if n.links] == [
            ((0, 6, "/first", 0),), ((0, 5, "/last", 0),)]
        before, = [n for n in w.tree if n.text == "Before"]
        after, = [n for n in w.tree if n.text == "After"]
        alt, = [n for n in w.tree if n.text == "Drawn diagram & 雪"]
        icon, second = [n for n in w.tree if n.role == 3 and n.text == "missing"]
        assert icon.rect[2:] == (16, 16) and not alt.links and not alt.spans
        assert alt.parent == icon.parent and alt.rect[0]-icon.rect[0] == 22
        assert w.tree[alt.parent].role == 8
        assert icon.rect[1]-before.rect[1]-before.rect[3] == 24
        assert after.rect[1]-alt.rect[1]-alt.rect[3] == 24
        assert any(n.parent == second.parent and n.text == "More" for n in w.tree)
        draw(scene, w)
        pending = pick(scene, w)
        pending.check()
        pending.apply(w)
        assert w.record()[1] == b"> "+source.encode().replace(b"\n", b"\n> ")+b"\n\n"

    source = ("**![bold](a)** [![click](b)](/real) ![https://x.test]()\n\n"
              "# ![heading](c)\n\n| h | i |\n|---|---|\n| ![cell](d) | e |")
    with connect(setup(root, "inline-images", source)) as w:
        node, = [n for n in w.tree if n.links]
        assert node.text == "bold click https://x.test" and node.spans == ((0, 4, 7),)
        assert node.links == ((5, 10, "/real", 0),)
        assert any(n.heading == 1 and n.text == "heading" for n in w.tree)
        assert any(n.text == "cell" for n in w.tree)
        assert not any(n.text == "missing" for n in w.tree)

    source = ('Replace <name> with **it**.\n\n'
              'abc **red <b x="[fake](/z)">雪</b>** [<u>label</u>](/real)\n\n'
              'tail <span>html</span>\n\n'
              r'Keep \<literal> and `<code>`.')
    with connect(setup(root, "inline-html", source)) as w:
        assert any(n.text == "Replace  with it." and n.spans == ((14, 16, 7),) for n in w.tree)
        assert any(n.text == "tail html" for n in w.tree)
        assert any("Keep <literal> and" in n.text and "<code>" in n.text for n in w.tree)
        node, = [n for n in w.tree if n.links]
        assert node.text == "abc red 雪 label" and node.spans == ((4, 11, 7),)
        assert node.links == ((12, 17, "/real", 0),)

    source = ("before\n<div>\n[secret](/inside)\n</div>\n\n"
              "<!--\n[x]: /private\n\n# hidden\n-->\n"
              "after [x] [ok](/outside)\n\n~~~\n<div>\n~~~")
    scene = setup(root, "html-blocks", source)
    with connect(scene) as w:
        node, = [n for n in w.tree if n.links]
        assert node.text == "after [x] ok" and node.links == ((10, 12, "/outside", 0),)
        assert any(n.text == "before" for n in w.tree)
        assert any(n.text.strip() == "<div>" for n in w.tree)
        assert not any("secret" in n.text or "hidden" in n.text for n in w.tree)
        draw(scene, w)
        pending = pick(scene, w)
        pending.check()
        pending.apply(w)
        assert w.record()[1] == b"> " + source.encode().replace(b"\n", b"\n> ") + b"\n\n"

    source = ("See [**docs**][STRASSE] [two][] [two] [two][missing]\n\n"
              "[Straße]: <a b&amp;c> 'Title'\n[two]: /first\n[TWO]: /second")
    scene = setup(root, "ref-links", source)
    with connect(scene) as w:
        node, = [n for n in w.tree if n.links]
        assert node.text == "See docs two two [two][missing]", node.text
        assert node.links == ((4, 8, "a b&c", 0), (9, 12, "/first", 0), (13, 16, "/first", 0))
        assert node.spans == ((4, 8, 7),)
        assert all("/second" not in n.text for n in w.tree)
        draw(scene, w)
        pending = pick(scene, w)
        pending.check()
        pending.apply(w)
        assert w.record()[1] == b"> " + source.encode().replace(b"\n", b"\n> ") + b"\n\n"
    source = "[x] [y] [z]\n\n> [x]: /quote\n\n- [y]: /item\n\n```\n[z]: /code\n```"
    with connect(setup(root, "ref-scope", source)) as w:
        node, = [n for n in w.tree if n.links]
        assert node.text == "x y [z]" and node.links == ((0, 1, "/quote", 0), (2, 3, "/item", 0))
    source = "[x] "*70 + "[y](z)"*7000 + "\n\n[x]: " + "u"*4000
    with connect(setup(root, "ref-budget", source)) as w:
        node, = [n for n in w.tree if n.links]
        assert len(node.links) == 7000 + 262144//4020
        assert node.text.count("[x]") == 70 - 262144//4020
        assert node.links[-1][2] == "z"
        for i in (0, 1, 63, 64, 65, 66, 1023, 4095, len(node.links)-1):
            start, end, *_ = node.links[i]
            assert w.text_hit(node, start) == i
            assert w.text_hit(node, end-1) == i
        assert w.text_hit(node, len(node.text.encode())) == -1
        assert w.text_hit(node, 0, 1) == -1
    with connect(setup(root, "link-switch", "**雪** https://a.test [x](b)")) as w:
        for disabled in (False, True, False):
            w.markdown_dialect(autolink=not disabled)
            node, = [n for n in w.tree if n.links]
            assert len(node.links) == (1 if disabled else 2)
            for at in range(len(node.text.encode())+1):
                expected = next((i for i, (a, b, *_) in enumerate(node.links) if a <= at < b), -1)
                assert w.text_hit(node, at) == expected
    source = "Read [**雪** and *x*](https://a/b_(c)?a=1&amp;b=2 'Title') now"
    scene = setup(root, "link-label", source)
    with connect(scene) as w:
        painter = draw(scene, w)
        node, _, layout, top = painter.links[0]
        url = "https://a/b_(c)?a=1&b=2"
        assert node.text == "Read 雪 and x now"
        assert node.links == ((5, 14, url, 0),) and node.spans == ((5, 8, 7), (13, 14, 17))
        assert any(a.klass.type == Pango.AttrType.UNDERLINE and (a.start_index, a.end_index) == (5, 14)
                   for a in layout.get_attributes().get_attributes())

        def hit(offset):
            rect = layout.index_to_pos(offset)
            return painter.link_at(w, node.rect[0]+(rect.x+rect.width/2)/Pango.SCALE,
                                   top+(rect.y+rect.height/2)/Pango.SCALE)

        assert hit(0) is None and hit(5) == hit(9) == hit(13) == (url, 0) and hit(14) is None
        assert w.text_hit(node, 6) == w.text_hit(node, 7) == -1
        pending = pick(scene, w)
        pending.check()
        pending.apply(w)
        assert hit(5) is None and w.text_hit(node, 5) == -1
        assert w.record()[1] == b"> " + source.encode() + b"\n\n"
    scene = fixture(root, "thread-link")
    workspace = store(scene, "workspace-id").decode().strip()
    target = f"p3code://thread/{workspace}/"
    source = f"[open]({target}11) [other][thread] [zero]({target}01)\n\n[thread]: {target}60"
    # Switching threads validates the workspace, including existing message references.
    messages = decode((scene.directory / "messages.ktb").read_bytes())
    new_id = max(row[0] for row in messages.rows) + 1
    write(scene, "messages", "id thread role body source",
          [*messages.rows, (new_id, 2, "assistant", source, None)])
    with connect(scene) as w:
        node, = [n for n in w.tree if n.links]
        assert node.text == "open other zero"
        assert [r[3] for r in node.links] == [11, 60, 0]
        search = Search(scene)
        assert search.linked(w.action(60), *node.links[0][2:]) == (29, 2)
        change = search.linked(w.action(60), *node.links[1][2:])
        assert change == (6, 1, 60, 0, 1, 2, 11)
        try:
            search.linked(w.action(60), target.replace(workspace, "0"*32)+"60", 60)
        except ValueError as error:
            assert "another workspace" in str(error)
        else:
            raise AssertionError("foreign thread opened")
        with closing(search.switch(w.handover(), change, None)) as replacement:
            assert replacement.window.action(60) == ("find", (1, 60, 11))
    data = LINK.pack(0, 3, 1, 0) + b"a"
    for bad in (data[:-1], data+data, LINK.pack(0, 1, 1, 0)+b"a", LINK.pack(0, 3, 1, 1)+b"a"):
        try:
            link_ranges(BytesIO(bad), "雪".encode(), len(bad))
        except ValueError:
            continue
        raise AssertionError("bad desktop link accepted")
    source = "[&AElig; &NotEqualTilde; &#x1f600; &#0;](a&amp;b&#x2f;c)"
    with connect(setup(root, "link-entities", source)) as w:
        node, = [n for n in w.tree if n.links]
        assert node.text == "Æ ≂̸ 😀 �" and node.links == ((0, 17, "a&b/c", 0),)

    source = "看https://a.b/a_(x)。 www.c.d `https://skip.me` [https://label.com](dest) <x+y@a.b>"
    with connect(setup(root, "bare-links", source)) as w:
        node, = [n for n in w.tree if n.links]
        assert [(node.text.encode()[a:b].decode(), url) for a, b, url, _ in node.links] == [
            ("https://a.b/a_(x)", "https://a.b/a_(x)"), ("www.c.d", "http://www.c.d"),
            ("https://label.com", "dest"), ("x+y@a.b", "x+y@a.b")]
    source = "~~old **bold** *em* ***雪*** `x`~~ new"
    scene = setup(root, "strike", source)
    with connect(scene) as w:
        pad = "\u202f" * 2
        node, = [n for n in w.tree if n.text == f"old bold em 雪 {pad}x{pad} new"]
        assert node.spans == ((0, 4, 33), (4, 8, 39), (8, 9, 33), (9, 11, 49),
                              (11, 12, 33), (12, 15, 55), (15, 16, 33), (16, 22, 47),
                              (22, 23, 40), (23, 29, 47))
        attrs = Pango.AttrList()
        style_ranges(attrs, node.spans, 0, 0, w.code_size)
        strikes = [(a.start_index, a.end_index) for a in attrs.get_attributes()
                   if a.klass.type == Pango.AttrType.STRIKETHROUGH and a.as_int().value]
        assert strikes == [(start, end) for start, end, _ in node.spans]
        draw(scene, w)
        pending = pick(scene, w)
        pending.check()
        pending.apply(w)
        assert w.record()[1] == b"> " + source.encode() + b"\n\n"
    source = "- [~] a~\n- [~] ~~gone~~ kept"
    with connect(setup(root, "active-strike", source)) as w:
        assert any(n.text == "a" and not n.spans for n in w.tree)
        assert any(n.text == "gone kept" and n.spans == ((0, 4, 33),) for n in w.tree)
    source = r"**bold _and_** *ital* ***雪*** x_y_z \* **open"
    scene = setup(root, "emphasis", source)
    with connect(scene) as w:
        node, = [n for n in w.tree if n.text == "bold and ital 雪 x_y_z * **open"]
        assert node.spans == ((0, 5, 7), (5, 8, 23), (9, 13, 17), (14, 17, 23))
        draw(scene, w)
        pending = pick(scene, w)
        pending.check()
        pending.apply(w)
        assert w.record()[1] == b"> " + source.encode() + b"\n\n"
    source = "# first\rsecond\r---\r\r> **quoted**\r> body\r\r|a|b|\r|-|-|\r|x|y|"
    scene = setup(root, "cr-document", source)
    with connect(scene) as w:
        assert [(n.heading, n.text) for n in w.tree if n.heading] == [(1, "first"), (2, "second")]
        assert any(n.text == "quoted body" and n.spans == ((0, 6, 7),) for n in w.tree)
        assert [n.text for n in w.tree if 27 <= n.kind <= 29] == ["a", "b", "x", "y"]
        pending = pick(scene, w)
        pending.check()
        pending.apply(w)
        assert w.record()[1] == b"> " + source.encode() + b"\n\n"
    source = "**雪**  \n  hello\\\nworld"
    scene = setup(root, "hard-breaks", source)
    with connect(scene) as w:
        run, = [n for n in w.tree if n.text == "雪\nhello\nworld"]
        assert run.rect[3] == 66 and run.spans == ((0, 3, 7),)
        assert w.markdown_margins(paragraph=(0, 12))
        run, = [n for n in w.tree if n.text == "雪\nhello\nworld"]
        assert run.rect[3] == 67.203125 and run.spans == ((0, 3, 7),)
        assert w.markdown_margins()
        draw(scene, w)
        pending = pick(scene, w)
        pending.check()
        pending.apply(w)
        assert w.record()[1] == b"> " + source.encode().replace(b"\n", b"\n> ") + b"\n\n"
    source = "雪`code`字"
    scene = setup(root, "code-edges", source)
    with connect(scene) as w:
        pad = "\u202f"*2
        run, = [n for n in w.tree if n.text == f"雪\u200b{pad}code{pad}\u200b字"]
        assert run.spans == ((3, 12, 15), (12, 16, 8), (16, 25, 15))
        draw(scene, w)
        pending = pick(scene, w)
        pending.check()
        pending.apply(w)
        assert w.record()[1] == b"> " + source.encode() + b"\n\n"
    # The same letter runs stay glued beside Latin code. A CJK edge
    # supplies a real wrap opportunity before or after the padded span.
    for name, body, height in (
        ("before-code", "a"*45 + "雪`" + "b"*25 + "`", 45.796875),
        ("after-code", "`" + "b"*44 + "雪`" + "c"*35, 45.796875),
        ("latin-code", "a"*45 + "`" + "b"*25 + "`", 23.796875),
    ):
        with connect(setup(root, name, body)) as w:
            run, = [n for n in w.tree if n.spans]
            assert run.rect[2:] == (526, height), (name, run.rect)
            assert w.markdown_margins(paragraph=(0, 12))
            styled, = [n for n in w.tree if n.spans]
            assert styled.rect[2:] == (526, 22.40625 if name == "latin-code" else 44.796875)
            assert w.markdown_margins()
            w.send(16, 0, 1600, 960)
            w.send(16, 0, 1420, 900)
            restored, = [n for n in w.tree if n.spans]
            assert restored.text == run.text and restored.spans == run.spans
    source = r"use \`literal\` and \``code`"
    scene = setup(root, "escaped-code", source)
    with connect(scene) as w:
        pad = "\u202f" * 2
        assert any(n.text == f"use `literal` and `{pad}code{pad}" for n in w.tree)
        pending = pick(scene, w)
        pending.check()
        pending.apply(w)
        assert w.record()[1] == b"> " + source.encode() + b"\n\n"
    source = "name | value\n:-|-:\na\\|b | **long value**"
    scene = setup(root, "table", source)
    with connect(scene) as w:
        fields = [n for n in w.tree if 27 <= n.kind <= 29]
        assert [n.text for n in fields] == ["name", "value", "a|b", "long value"]
        assert fields[1].rect[2] == fields[3].rect[2] > fields[0].rect[2]
        pending = pick(scene, w)
        pending.check()
        pending.apply(w)
        assert w.record()[1] == b"> name | value\n> :-|-:\n> a\\|b | **long value**\n\n"
    source = "a|" * 128 + "\n" + "-|" * 128 + "\nx" * 18
    with connect(setup(root, "table-limit", source)) as w:
        assert any(n.text == source for n in w.tree)
        assert not any(n.kind == 24 for n in w.tree)
    # The 65,536-byte input produces more span records than fit in a pipe.
    source = "**雪** " * 8192
    with connect(setup(root, "large-styled", source)) as w:
        styled, = [n for n in w.tree if len(n.spans) == 8192]
        # Rune trims the paragraph end. Reply retains all original bytes.
        assert styled.text == "雪 " * 8191 + "雪"
        assert w.record(19)[1] == source.encode()
        assert styled.spans == tuple((i, i+3, 7) for i in range(0, 32768, 4))
    source = "# **Heading** ###\nbody\n---\nend"
    scene = setup(root, "headings", source)
    with connect(scene) as w:
        assert [(n.heading, n.text) for n in w.tree if n.heading] == [(1, "Heading"), (2, "body")]
        pending = pick(scene, w)
        pending.check()
        pending.apply(w)
        assert w.record()[1] == b"> # **Heading** ###\n> body\n> ---\n> end\n\n"
    source = "- first\n\n  **second**\n  ~~~\n  [literal](url)\n\t\tkeep\n  ~~~\n- next"
    scene = setup(root, "list-blocks", source)
    with connect(scene) as w:
        pending = pick(scene, w)
        pending.check()
        pending.apply(w)
        assert w.record()[1] == b"> "+source.encode().replace(b"\n", b"\n> ")+b"\n\n"
    source = "- <pre>\n  [id]: /hidden\n  [bad](url)\n  </pre>\n- [id]\n\n[id]: /shown"
    scene = setup(root, "list-html", source)
    with connect(scene) as w:
        assert [n.links for n in w.tree if n.links] == [((0, 2, "/shown", 0),)]
        assert not any("hidden" in n.text or "bad" in n.text for n in w.tree)
        pending = pick(scene, w)
        pending.check()
        pending.apply(w)
        assert w.record()[1] == b"> "+source.encode().replace(b"\n", b"\n> ")+b"\n\n"
    source = "- a\n"+"  <!-- -->\n"*4200+"- b"
    with connect(setup(root, "html-slot-limit", source)) as w:
        assert any(n.text == source for n in w.tree)
        assert not any(n.kind == 17 for n in w.tree)
    source = "- > - > [id]: /first\n  > - [id]: /second\n\n[id]"
    scene = setup(root, "deep-reference", source)
    with connect(scene) as w:
        assert next(n.links for n in w.tree if n.text == "id") == ((0, 2, "/first", 0),)
        pending = pick(scene, w)
        pending.check()
        pending.apply(w)
        assert w.record()[1] == b"> "+source.encode().replace(b"\n", b"\n> ")+b"\n\n"
    source = "- > "*1050+"end"
    with connect(setup(root, "alternating-limit", source)) as w:
        assert any(n.text == source for n in w.tree)
        assert not any(n.kind in (17, 23) for n in w.tree)
    source = "- > [id]: /foo\n  >\n  > [id]\n- next"
    scene = setup(root, "list-quote-reference", source)
    with connect(scene) as w:
        assert next(n.links for n in w.tree if n.text == "id") == ((0, 2, "/foo", 0),)
        pending = pick(scene, w)
        pending.check()
        pending.apply(w)
        assert w.record()[1] == b"> "+source.encode().replace(b"\n", b"\n> ")+b"\n\n"
    source = "- [id]: /foo\n  a|b\n  -|-\n  [id]|d\noutside\n- next"
    scene = setup(root, "list-table-reference", source)
    with connect(scene) as w:
        cells = [n for n in w.tree if 27 <= n.kind <= 29]
        assert [n.text for n in cells] == ["a", "b", "id", "d"]
        assert cells[2].links == ((0, 2, "/foo", 0),)
        assert any(n.text == "outside" for n in w.tree)
        pending = pick(scene, w)
        pending.check()
        pending.apply(w)
        assert w.record()[1] == b"> "+source.encode().replace(b"\n", b"\n> ")+b"\n\n"
    source = "- parent\n  - [id]: /foo\n    a|b\n    -|-\n    [id]|d\n  tail\n- next"
    with connect(setup(root, "nested-table-reference", source)) as w:
        cells = [n for n in w.tree if 27 <= n.kind <= 29]
        assert cells[2].links == ((0, 2, "/foo", 0),)
        x = {n.text: n.rect[0] for n in w.tree if n.text}
        assert x["tail"] == x["parent"] == x["next"] < x["id"]
    source = "- ~~~\n  raw\n  ~~~\n"*1200
    with connect(setup(root, "list-budget", source)) as w:
        assert any(n.text == source for n in w.tree)
        assert not any(n.kind == 17 for n in w.tree)
    source = "- [ ] open\n- [x] done\n- [~] active"
    scene = setup(root, "tasks", source)
    with connect(scene) as w:
        assert [n.kind for n in w.tree if 20 <= n.kind <= 22] == [20, 21, 22]
        pending = pick(scene, w)
        pending.check()
        pending.apply(w)
        assert w.record()[1] == b"> - [ ] open\n> - [x] done\n> - [~] active\n\n"
    source = "> **outer**\n>> inner\n>\n>     code"
    scene = setup(root, "quoted", source)
    with connect(scene) as w:
        assert len([n for n in w.tree if n.kind == 23]) == 2
        pending = pick(scene, w)
        pending.check()
        pending.apply(w)
        assert w.record()[1] == b"> > **outer**\n> >> inner\n> >\n> >     code\n\n"
    source = ">" * 4800 + " end"
    with connect(setup(root, "quote-limit", source)) as w:
        assert any(n.text == source for n in w.tree)
        assert not any(n.kind == 23 for n in w.tree)
    source = "+ " * 2000 + "end #"
    with connect(setup(root, "nested-list-limit", source)) as w:
        assert any(n.text == source for n in w.tree)
        assert not any(n.kind == 18 for n in w.tree)
    # A single saved message can contain more blocks than the entire tree.
    source = "# a\n" * 4200
    with connect(setup(root, "dense", source)) as w:
        assert any(n.text == source for n in w.tree)
        assert not any(n.heading for n in w.tree)


def prefixes(root):
    # Legacy Rust evidence only. A single untrimmed excerpt with no comment
    # agrees with Reply when its edges already have no whitespace.
    count = 0
    for line in (HERE.parent / "core/reference/quote_prefix.jsonl").read_text().split("\n"):
        if not line:
            continue
        row = json.loads(line)
        number, body, comment = row["in"][:3]
        expected = row["out"]
        if (number != "1" or comment or not isinstance(expected, str) or
                not expected.startswith("=ok\n") or body != body.strip() or len(body) > 600):
            continue
        scene = setup(root, f"prefix-{count}", body)
        with connect(scene) as w:
            pending = pick(scene, w)
            pending.check()
            pending.apply(w)
            assert w.record()[1] == expected[4:].encode(), row["case"]
        count += 1
    assert count == 17


def first_context(root):
    scene = sample(root, "first", 1, 2)
    before = image(scene)
    with connect(scene) as w:
        painter = draw(scene, w)
        assert painter.pointer_event(w, *point(w, "reply-3"))[0] == 13
        caption = text(w, "first-request-3")
        switch = click(w, "harness-switch-3")
        assert switch[0] == "set-harness" and "42 tokens" in caption
        assert click(w, "reply-3") == ("pass", ())
        pending = pick(scene, w, "reply-3")
        assert pending.target == (2, 2, 3, 0)
        pending.check()
        pending.apply(w)
        assert w.active == 2 and editors(w)[1].startswith("> ")
        assert caption not in editors(w)[1] and text(w, "first-request-3") == caption
        assert click(w, "harness-switch-3") == switch
        draw(scene, w)
    assert image(scene) == before


def panes(root):
    scene = setup(root, "panes", "First\nAnswer")
    before = image(scene)
    with connect(scene) as w:
        w.send(14, value="My question")
        w.send(0, 1)
        w.send(29, 2)
        w.send(14, value="one\nx\none")
        w.send(2, 1)
        other = visual(w)
        assert other[3] > 0
        pending = pick(scene, w)
        pending.check()
        pending.apply(w)
        quote = "> First\n> Answer\n\n"
        assert w.active == 1 and editors(w) == [quote+"My question", "one\nx\none"]
        assert visual(w)[2:4] == (0, -1)
        assert w.action(12) == ("draft", ()) and click(w, "pane-1/close") == ("draft", ())
        assert (quote+"My question").encode() in w.editors()
        assert w.record(19)[1] == b"First\nAnswer"
        w.send(29, 2)
        assert visual(w) == other
        pending = pick(scene, w, "reply-8")
        pending.check()
        pending.apply(w)
        assert editors(w)[1] == "> second\n\none\nx\none"
        state = w.handover()
        assert image(scene) == before
        store(scene, "save-layout", 11, 2)
        before = image(scene)
    with connect(scene, state=state) as w:
        assert w.active == 1 and editors(w)[1] == quote+"My question"
        w.send(11, 2, value="z")
        assert editors(w)[0] == "one\nx\none" and w.anchor == w.focus == 0
        w.send(29, 2)
        w.send(11, 2, value="z")
        assert editors(w)[1] == "My question" and w.anchor == w.focus == 0
        w.send(11, 3, value="z")
        assert w.anchor == w.focus == len(quote) and editors(w)[1] == quote+"My question"
        pending = pick(scene, w)
        pending.check()
        pending.apply(w)
        assert editors(w)[1] == quote*2+"My question"
        w.send(12, value="!")
        w.send(11, 2, value="z")
        assert editors(w)[1] == quote*2+"My question"
        w.send(11, 2, value="z")
        assert editors(w)[1] == quote+"My question"
    assert image(scene) == before


def source_check(root):
    # Split a UTF-8 scalar across the reader boundary. The last byte is
    # outside the quote even when the first 600 scalars are identical.
    body = "a" * 16383 + "界" + "b" * 65536 + "x"
    scene = setup(root, "source-check", body)
    raw = body.encode()
    before = image(scene)
    for data in (raw, raw[:-1], raw + b"x", raw[:-1] + b"y", b""):
        with scene_file(scene) as (path, handles):
            command = [HERE/"build/desktop", path, "--reply-check", "1", "2", "7", "1"]
            result = subprocess.run(command, input=data, capture_output=True, pass_fds=handles, timeout=15)
        if data == raw:
            assert result.returncode == 0 and result.stdout == b"match" and not result.stderr
        else:
            assert result.returncode == 2 and not result.stdout and b"response changed" in result.stderr
    assert image(scene) == before


def stale(root):
    scene = setup(root, "stale", "original")
    with connect(scene) as w:
        w.send(14, value="untouched")
        w.send(0, 1)
        initial = w.handover()
        pending = pick(scene, w)
        refuse(CHANGED, pending.apply, w)
        pending.check()
        pending.cancel(w)
        w.send(40, pending.ticket)
        assert w.action(19) == ("warning", (5,)) and initial == w.handover()
        pending = pick(scene, w)
        pending.check()
        w.send(25, 1, 7, 0, "stream replacement")
        refuse(CHANGED, pending.apply, w)
        w.send(40, pending.ticket)
        assert w.action(19) == ("warning", (5,)) and initial == w.handover()
        refuse(CHANGED, pick(scene, w).check)
        w.send(25, 1, 7, 0, "original")
        pending = pick(scene, w)
        pending.check()
        with connect(scene, state=initial) as fresh:
            refuse(CHANGED, pending.apply, fresh)
            fresh.send(40, pending.ticket)
            assert fresh.action(19) == ("warning", (5,)) and fresh.handover() == initial
        for rows in [[], [(7, 2, "user", "original", None)], [(7, 11, "assistant", "original", None)],
                     [(7, 2, "assistant", "changed", None)], [(7, 2, "assistant", "  ", None)]]:
            write(scene, "messages", "id thread role body source", rows)
            refuse(CHANGED, pick(scene, w).check)
        assert initial == w.handover()


def revision(root):
    scene = fixture(root, "revision")
    with connect(scene) as w:
        w.send(16, 0, 1600, 1500)
        w.send(14, value="unsent 雪")
        w.send(0, 1)
        pending = pick(scene, w, "reply-1126")
        initial = w.handover()
        store(scene, "edit", 1126, 0, data=b"changed by a second editor")
        before = image(scene)
        refuse(CHANGED, pending.check)
        assert w.handover() == initial
        with connect(scene, state=initial) as fresh:
            current = pick(scene, fresh, "reply-1126")
            assert current.target == (1, 2, 1126, 1)
            current.check()
            current.apply(fresh)
            assert fresh.record()[1].decode() == "> changed by a second editor\n\nunsent 雪"
            fresh.send(11, 2, value="z")
            assert fresh.record()[1].decode() == "unsent 雪"
        assert image(scene) == before


def capacity(root):
    scene = setup(root, "capacity", "x")
    with connect(scene) as w:
        w.send(31, 1, 0, 0, "a"*131067)
        w.send(31, 2, 0, 0, "b"*131073)
        prior = w.handover()
        pending = pick(scene, w)
        pending.check()
        refuse(LIMIT, pending.apply, w)
        assert w.handover() == prior


def edges(root):
    scene = setup(root, "edges", "unused")
    rows = [(1, 2, "user", "prompt", None), (2, 2, "error", "error", None),
            (3, 2, "assistant", "\u2003\t\r\n\u3000", None)]
    write(scene, "messages", "id thread role body source", rows)
    with connect(scene) as w:
        assert not any(n.key.startswith("reply-") for n in w.tree)
        assert Reply.pick(scene, w, *point(w, "copy-1")) is None
        assert click(w, "copy-1") == ("copy-message", (19,))
    scene = setup(root, "wide", "界" * 601, 2**36, 2**40)
    with connect(Workspace(scene.directory)) as w:
        assert w.action(40, *point(w, f"reply-{2**40}")) == ("pass", ())
    with connect(scene) as w:
        pending = pick(scene, w, f"reply-{2**40}")
        pending.check()
        pending.apply(w)
        assert w.record()[1] == ("> " + "界"*600 + "…\n\n").encode()
        saved = w.handover()
        w.send(40, pending.ticket)
        assert w.action(19) == ("warning", (5,)) and saved == w.handover()
    result = subprocess.run([HERE / "build/desktop", HERE / "reference/compact-black.kn", "--live"],
                            input=pack("<5I", 40, 1, 0, 0, 1)+b"x", capture_output=True, timeout=5)
    assert result.returncode == 2 and result.stderr


if __name__ == "__main__":
    with TemporaryDirectory() as directory:
        root = Path(directory)
        if sys.argv[1:] == ["--markdown"]:
            import preview_test
            markdown(root)
            preview_test.markdown(preview_test.workspace(root, "streamed"))
            print("desktop Markdown: saved and streamed runs, hard breaks, code pads and original quotations")
            sys.exit(0)
        count = replay(root)
        markdown(root)
        prefixes(root)
        first_context(root)
        panes(root)
        source_check(root)
        stale(root)
        revision(root)
        capacity(root)
        edges(root)
    print(f"desktop reply: {count} Rust traces, 17 prefixes, first context, undo, handover, cancellation and stale picks passed")
