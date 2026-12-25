#!/usr/bin/env python3
"""Write serde/inputs.jsonl: texts for the serde_json syntax error check.

Each line is one JSON string holding one input text. The inputs cover every
error serde_json reports while reading a Value, the edges of its numbers,
escapes, nesting and positions, and seeded mutations of the event lines in
transcripts/. The results come from Rust, never from this script:
`P3_KERN_REFERENCE=write cargo test --lib kern_reference` writes them to
reference/serde.jsonl.
"""
import json
import pathlib
import random

HERE = pathlib.Path(__file__).resolve().parent
SEED = 20261216

HAND = [
    "", " ", "\t\r\n ", "\n\n  x", "\x0c1", "x", "N", "+1", "]", "}", ":", ",",
    "n", "nu", "nul", "nulx", "null", "nulll", "nul l", "tru", "true", "trux",
    "truex", "f", "fals", "false", "falsy", "falsee", "not json",
    "-", "--1", "-a", "- 1", "-0", "0", "01", "00", "-01", "0x1", "1x", "0.",
    "0.e1", "0.a", "-0.", "1.5", "1.5.5", "1..5", "1e", "1e+", "1e-", "1ea",
    "1e+a", "1E5", "1e05", "1.0e+5", ".5", "1.", "1.e", "-.5", "1e309",
    "-1e309", "1e308", "10e308", "0.1e310", "1e-400", "-1e-400", "4.9e-324",
    "2e-324", "1.7976931348623157e308", "1.7976931348623159e308",
    "17976931348623159e292", "0e999999999999", "1e2147483647",
    "1e2147483648", "1e999999999999", "1e-999999999999", "0e-99999999999",
    "-1e999999999999", "-0e999999999999", "1e214748364", "1e214748365",
    "1e-214748364", "0.0000001e2147483647", "18446744073709551615",
    "18446744073709551616", "184467440737095516150", "-9223372036854775808",
    "-9223372036854775809", "-18446744073709551616", "0.18446744073709551616",
    "18446744073709551615.9", "18446744073709551615.9e1",
    "1844674407370955161500000000000000000000000000.5e-30",
    "1" + "0" * 400, "1" + "0" * 310 + "e-5", "1" * 400 + ".5",
    "123456789012345678901234567890e-400", "0." + "0" * 400 + "1",
    "0." + "0" * 400 + "1e400", "9" * 30 + "e300", "9" * 30 + "e-350",
    "1e-2147483648", "1" + "0" * 30 + "e-2147483647",
    '"', '"abc', '"abc"', '"a\\', '"\\x"', '"\\u"', '"\\u12"', '"\\u123',
    '"\\u12g4"', '"\\uD834\\uDD1E"', '"\\ud800"', '"\\ud800\\"',
    '"\\ud800\\u"', '"\\ud800\\udc00"', '"\\ud800\\ud800"', '"\\udc00"',
    '"\\udfff"', '"\\ud800x"', '"\\ud800\\n"', '"\\ud800', '"\\ud800\\',
    '"\\ud800\\u12', '"\\ud800\\u12345"', '"\\ud800\\uzzzz"', '"\\dbff"',
    '"\\udbff\\udfff"', '"\\uDBFF\\uE000"', '"a\x00b"', '"\x1f"', '"\x7f"',
    '"tab\there"', '"é"', '"é" x', '["日本", x]',
    '"\\/\\b\\f\\n\\r\\t\\"\\\\"', '"\\a"', '"\\U0041"', '"\\u00411"',
    '"a\nb"', '"\n', '"\r"', '"\\\n"',
    "[", "[ ", "[1", "[1,", "[1,]", "[1 2]", "[]", "[ ]", "[,]", "[1,,2]",
    "[[]", "[]]", "[1}", '["a":1]', "[1,\n2,\n,3]", "[\n", "[ ,", "[1 ,",
    "[1, ", "[1,\t]", "[null,true,false,0,-1,1.5,\"s\",[],{}]",
    "{", "{ ", '{"a"', '{"a" ', '{"a":', '{"a":1', '{"a":1,', '{"a":1,}',
    '{"a" 1}', "{1:2}", '{"a":1 "b":2}', "{}", "{,}", '{"a":1}}',
    '{"a":1]', '{"a":}', "{'a':1}", '{"a":1,2}', '{"a":1,"a":2}',
    '{\n"a":\n}', '{"a"\n:', '{"a\\', '{"\\u', '{"a":1, ', '{"a":1 ,}',
    '{"a":[1,{"b":null}],"c":{"d":"e"}}', "{} x", "1 2", "nullx", '"a"b',
    "[] ]", "1 ", " 1 ", "[1] ,", "{} ,",
    "[" * 127 + "]" * 127, "[" * 128, "[" * 128 + "]" * 128,
    "[" * 127, "[" * 126 + "{", "[" * 126 + "{}" + "]" * 126,
    '{"a":' * 127 + "1" + "}" * 127, '{"a":' * 128 + "1" + "}" * 128,
    '{"a":' * 126 + "[" + "]" + "}" * 126, "[{" * 64,
    "[1,2,]", "[[],]", "[{},]", "[1,\n]", "[1, \t]", '{"a":1,"b":2,}',
    '{"a":{},}', '{"a":1 ,\n }', '[[1,],2]', '{"a":[1,]}', "[1 2", "[[1]2]",
    "[1:2]", '["a" "b"]', "[1,2 3]", "[true false]", "[{}{}]", "[[] []]",
    '{"a":[1 2]}', "[null]]", "[1]]", '{"a":1}]',
]

TOKENS = list('{}[]:,"\\ 0123456789aeEnultrfs+-.') + ["\n", "\t", "\x00", "\\u", "\\ud800", "é"]


def sources():
    lines = []
    for path in sorted(HERE.glob("transcripts/**/*.jsonl")):
        for raw in path.read_bytes().split(b"\n"):
            try:
                text = raw.decode("utf-8")
            except UnicodeDecodeError:
                continue
            if text and not text.startswith("@") and len(text) <= 600:
                lines.append(text)
    return sorted(set(lines))


def mutate(rng, text):
    i = rng.randrange(len(text) + 1)
    kind = rng.randrange(4)
    if kind == 0:
        return text[:i]
    if kind == 1:
        return text[:i] + text[i + 1:]
    if kind == 2:
        return text[:i] + rng.choice(TOKENS) + text[i:]
    return text[:i] + rng.choice(TOKENS) + text[i + 1:]


def number(rng):
    parts = []
    if rng.random() < 0.4:
        parts.append(rng.choice(["-", "-", "+", "--"]))
    lead = rng.choice(["0", "00", "1", "9", "18446744073709551615", "184467440737095516159"])
    parts.append(lead + "".join(rng.choice("0123456789") for _ in range(rng.randrange(0, 25))))
    if rng.random() < 0.5:
        parts.append("." + "".join(rng.choice("0123456789") for _ in range(rng.randrange(0, 25))))
    if rng.random() < 0.5:
        parts.append(rng.choice("eE") + rng.choice(["", "+", "-", "+-"]))
        parts.append("".join(rng.choice("0123456789") for _ in range(rng.randrange(0, 13))))
    text = "".join(parts)
    return rng.choice([text, "[" + text + "]", '{"n":' + text + "}", text + " ", text + "x"])


def escape(rng):
    pieces = ["\\n", "\\u", "\\ud8", "\\ud800", "\\udc00", "\\udbff", "\\ue000", "\\u0041", "\\", "\\\\", "\\x", "a", "é", "\x01", "\\\"", "0", "f"]
    body = "".join(rng.choice(pieces) for _ in range(rng.randrange(1, 6)))
    return rng.choice(['"' + body + '"', '"' + body, '["' + body + '"]', '{"' + body + '":1}'])


def main():
    rng = random.Random(SEED)
    inputs = list(HAND)
    lines = sources()
    for text in rng.sample(lines, min(80, len(lines))):
        inputs.append(text)
        for _ in range(16):
            inputs.append(mutate(rng, text))
    for text in rng.sample(lines, min(3, len(lines))):
        inputs.extend(text[:i] for i in range(len(text)))
    inputs.extend(number(rng) for _ in range(500))
    inputs.extend(escape(rng) for _ in range(400))
    seen, unique = set(), []
    for text in inputs:
        if text not in seen:
            seen.add(text)
            unique.append(text)
    out = HERE / "serde" / "inputs.jsonl"
    out.parent.mkdir(exist_ok=True)
    out.write_text("".join(json.dumps(text) + "\n" for text in unique))
    print(f"{len(unique)} inputs in {out.relative_to(HERE)}")


if __name__ == "__main__":
    main()
