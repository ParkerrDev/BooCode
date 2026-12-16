"""Read Rune's grapheme scanner for both private application builds."""


def scanner(rune):
    # Rune's own include root is rune/. P3 also needs forms/ and text/
    # and the terminal extracts only the forward scan from this source.
    source = (rune / "grapheme/scan.kn").read_text()
    for part in ("lookup", "segments", "delete"):
        path = f"grapheme/{part}.kn"
        marker = f'  include "{path}"'
        if marker in source:
            source = source.replace(marker, (rune / path).read_text())
    return source
