"""Exercise all seven learned counts with the provider removed and fresh inputs."""
import argparse
import hashlib
import json
from pathlib import Path
import runpy
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
BIN = HERE if (HERE / 'bench-routing').exists() else ROOT / 'bin'
routing = runpy.run_path(str(BIN / 'bench-routing'))
base = routing['base']
REQUESTS = (
    ('one', 'words', 'Can you please count the words in {a}?'),
    ('one', None, 'Can you count the words in {a} without duplicates?'),
    ('one', 'lines', 'How many lines are there in the file {a}?'),
    ('one', None, 'How many code lines are there in the file {a}?'),
    ('one', 'bytes', 'What is the file size of {a} in bytes?'),
    ('one', None, 'What is the size of {a} on disk in bytes?'),
    ('one', 'bytes', 'Give me the size in bytes of the file `{a}`.'),
    ('one', None, 'Give me the size in bytes of the first line of `{a}`.'),
    ('one', 'words', 'How many words are there in `{a}`, please?'),
    ('one', None, 'How many different words are there in `{a}`?'),
    ('one', 'lines', 'Please tell me how many lines there are in {a}.'),
    ('one', None, 'Please tell me how many blank lines there are in {a}.'),
    ('pair', 'lines', 'What is the combined line count of {a} and {b}?'),
    ('pair', None, 'What is the shared line count of {a} and {b}?'),
    ('pair', 'words', 'How many words are in {a} and {b} combined?'),
    ('pair', None, 'How many words are in {a} but not {b}?'),
    ('pair', 'bytes', 'How many bytes do {a} and {b} contain in total?'),
    ('pair', None, 'How many bytes do {a} and {b} contain each?'),
    ('pair', 'lines', 'Please sum the line counts for {a} and {b}.'),
    ('pair', None, 'Please compare the line counts for {a} and {b}.'),
    ('pair', 'words', 'Total word count across {a} and {b}, please.'),
    ('pair', None, 'Total distinct word count across {a} and {b}, please.'),
    ('pair', 'bytes', 'What is the combined size of {a} and {b} in bytes?'),
    ('pair', None, 'What is the combined size of {a} and {b} in bits?'),
    ('filter', 'lines', 'How many lines in {a} contain ERROR?'),
    ('filter', None, 'How many lines in {a} contain no ERROR?'),
    ('filter', 'lines', 'Count the lines that contain `ERROR` in {a}.'),
    ('filter', None, 'Count the lines that start with ERROR in {a}.'),
    ('filter', 'lines', 'How many lines in {a} contain the text ERROR?'),
    ('filter', None, 'How many lines in {a} contain the exact word ERROR?'),
    ('filter', 'lines', 'Count the lines in {a} that include ERROR.'),
    ('filter', None, 'Count the lines in {a} that include ERROR exactly twice.'),
    ('filter', 'lines', 'How many lines of {a} contain at least one ERROR?'),
    ('filter', None, 'How many lines of {a} contain at most one ERROR?'),
    ('filter', 'lines', 'How many lines containing ERROR are in {a}?'),
    ('filter', None, 'How many lines not containing ERROR are in {a}?'),
)


# Cross the new forms with different units, polite wrappers and exclusions.
TRANSFER = (
    ('one', 'bytes', 'Would you please give me the byte count of the file {a}?'),
    ('one', None, 'Would you please give me the character count of the file {a}?'),
    ('one', 'words', 'Show me how many words there are in the file {a}.'),
    ('one', None, 'Show me how many words there are in the first sentence of {a}.'),
    ('one', 'lines', 'COUNT EVERY LINE IN {a}, INCLUDING REPETITIONS.'),
    ('one', None, 'Count every line in {a}, excluding repetitions.'),
    ('one', 'lines', 'Could you please give me the line count for the file `{a}`?'),
    ('one', None, 'Could you please give me the line count for the file `{a}` and export it?'),
    ('pair', 'lines', 'How many lines do {a} and {b} contain in total?'),
    ('pair', None, 'How many lines do {a} and {b} contain in common?'),
    ('pair', 'words', 'Can you sum the word counts for {a} and {b}, please?'),
    ('pair', None, 'Can you sum the counts of unique words for {a} and {b}?'),
    ('pair', 'bytes', 'How many bytes are in the file {a} and the file {b} together?'),
    ('pair', None, 'How many bytes are in the file {a} and the file {b} separately?'),
    ('pair', 'words', 'How many words do `{a}` and `{b}` have in total?'),
    ('pair', None, 'How many words do `{a}` and `{b}` have in common?'),
    ('filter', 'lines', 'Can you please count lines that include ERROR in the file {a}?'),
    ('filter', None, 'Can you count lines that do not include ERROR in the file {a}?'),
    ('filter', 'lines', 'Please count the lines in `{a}` that contain `ERROR`.'),
    ('filter', None, 'Count the lines in `{a}` that contain `ERROR` before midnight.'),
    ('filter', 'lines', 'Please tell me how many lines of the file {a} contain the text ERROR.'),
    ('filter', None, 'How many lines of the file {a} contain the text ERROR at the end?'),
    ('filter', 'lines', 'Can you give me the number of lines in {a} that contain ERROR?'),
    ('filter', None, 'Can you give me the number of lines in {a} that contain ERROR or WARNING?'),
)


def canonical(shape, kind, names):
    if not kind:
        return None
    if shape == 'one':
        return f'count {kind} in {names[0]}'
    if shape == 'pair':
        return f'total {kind} in {names[0]} and {names[2]}'
    return f'count lines containing {names[2]} in {names[0]}'


def trial(project, n, case):
    shape, kind, _ = case
    prompt, names, answer = base['sample'](project, n, *case)
    expected = canonical(shape, kind, names)
    decision, micros = base['measure'](project.brain, 'suggest', prompt)
    assert decision['input_tokens'] == decision['output_tokens'] == decision['inference'] == 0
    actual = decision.get('request')
    correct = actual == expected
    selected = decision['selected']
    assert bool(actual) == bool(selected) == bool(decision['menu'])
    result, elapsed = None, None
    if selected:
        choice = selected if correct else 0
        picked, elapsed = base['measure'](project.brain, 'pick', decision['menu'], choice)
        if choice:
            assert picked['inference'] == picked['tokens'] == 0
            result = picked['text']
            correct &= result == str(answer) and picked['request'] == expected
        else:
            assert picked['skipped']
    return dict(prompt=prompt, expected=expected, request=actual, selected=selected, correct=correct,
                answer=answer if expected else None, result=result, selection_us=micros, pick_us=elapsed)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('binary', type=Path)
    parser.add_argument('--output', type=Path)
    args = parser.parse_args()
    if not __debug__:
        parser.error('Run with Python checks enabled')
    binary = args.binary.resolve(strict=True)
    trials = {}
    suites = dict(development=base['DEVELOPMENT'], previous=base['HELD_OUT'],
                  routing=routing['CASES'], requests=REQUESTS, transfer=TRANSFER)
    assert all(len(suite) == 2 * sum(bool(k) for _, k, _ in suite) for suite in suites.values())
    index = 0
    with tempfile.TemporaryDirectory() as folder:
        project = base['Project'](Path(folder), binary)
        base['teach'](project)
        for label, cases in suites.items():
            rows = [trial(project, n, case) for n, case in enumerate(cases, index)]
            index += len(rows)
            trials[label] = rows
            missed = [r['prompt'] for r in rows if not r['correct']]
            print(label, len(rows) - len(missed), '/', len(rows), missed, flush=True)
        assert (project.root/'calls').read_text().splitlines() == ['call']*14
    if args.output:
        result = dict(binary=hashlib.sha256(binary.read_bytes()).hexdigest(), trials=trials)
        with args.output.open('x') as output:
            print(json.dumps(result, ensure_ascii=False, indent=2), file=output)
    assert all(r['correct'] for rows in trials.values() for r in rows), 'Some requests failed'


if __name__ == '__main__':
    main()
