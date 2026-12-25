"""Keep docs/boundaries.md complete: every tracked file that is not Rust has a row.

Each table row in the inventory starts with one or more `pattern` globs and
names a class. A tracked file outside Rust that matches no pattern, a pattern
that matches nothing, or an unknown class fails the check.
"""
from collections import Counter
import ast
from fnmatch import fnmatchcase
from pathlib import Path
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
CLASSES = ('Slop', 'Slop host', 'Packaging', 'Platform binding', 'Extension glue', 'Proof', 'Dev tool',
           'Documentation', 'Belongs in Rust')


def rows(text):
    for line in text.splitlines():
        if not line.startswith('| `'):
            continue
        cells = [cell.strip() for cell in line.strip('|').split(' | ')]
        if len(cells) != 3:
            raise SystemExit(f'Expected three cells: {line}')
        patterns = re.findall(r'`([^`]+)`', cells[0])
        if cells[1] not in CLASSES:
            raise SystemExit(f'Unknown class {cells[1]!r} in: {line}')
        yield patterns, cells[1]


def imports(path):
    for node in ast.walk(ast.parse((ROOT/path).read_bytes(), filename=path)):
        if isinstance(node, ast.Import):
            yield from (item.name for item in node.names)
        elif isinstance(node, ast.ImportFrom) and node.module:
            yield node.module


def host_modules(files):
    # The terminal release directory is verified by kern/terminal/bundle_test.py.
    for path in ('kern/terminal/terminal.py', 'kern/terminal/transport.py'):
        if (ROOT/path).exists():
            raise SystemExit(f'Unexpected terminal runtime adapter: {path}')
    pending = ['kern/desktop/window.py']
    found = set()
    while pending:
        path = pending.pop()
        if path in found:
            continue
        found.add(path)
        for name in imports(path):
            for folder in (Path(path).parent, Path('kern/desktop')):
                source = str(folder/f'{name}.py')
                if source in files:
                    pending.append(source)
                    break
    return found


def source_mix(assigned):
    hosts = {path for path, kind in assigned.items() if kind == 'Slop host'}
    different = hosts ^ host_modules(assigned)
    if different:
        raise SystemExit('Check Slop host classification: ' + ', '.join(sorted(different)))
    totals = Counter()
    for path, kind in assigned.items():
        if kind in ('Slop', 'Slop host'):
            totals[kind] += sum(bool(line.strip()) for line in (ROOT/path).read_bytes().splitlines())
    share = totals['Slop'] / sum(totals.values())
    print(f"Port source by nonblank lines: Slop {totals['Slop']} ({share:.1%}), "
          f"Python host {totals['Slop host']} ({1-share:.1%}). Feature completion is separate.")


def main():
    inventory = list(rows((ROOT/'docs/boundaries.md').read_text()))
    listed = subprocess.run(['git', 'ls-files', '-z'], cwd=ROOT, check=True,
                            capture_output=True).stdout.decode().split('\0')
    # Include new port sources before staging and account for local file moves.
    local = subprocess.run(['git', 'ls-files', '--others', '--exclude-standard', '-z', '--', 'kern'],
                           cwd=ROOT, check=True, capture_output=True).stdout.decode().split('\0')
    files = [path for path in listed + local if path and not path.endswith('.rs')
             and (not path.startswith('kern/') or (ROOT/path).is_file() or (ROOT/path).is_symlink())]
    used = Counter()
    assigned = {}
    missing = []
    for path in files:
        match = next(((pattern, kind) for patterns, kind in inventory for pattern in patterns
                      if fnmatchcase(path, pattern)), None)
        if match is None:
            missing.append(path)
            continue
        used[match[0]] += 1
        assigned[path] = match[1]
    # The first matching row decides, so a row that never decides is stale.
    stale = [p for patterns, _ in inventory for p in patterns if not used[p]]
    if missing or stale:
        for path in missing:
            print('not inventoried:', path, file=sys.stderr)
        for pattern in stale:
            print('matches nothing:', pattern, file=sys.stderr)
        raise SystemExit(1)
    classes = Counter(assigned.values())
    summary = ', '.join(f'{kind} {classes[kind]}' for kind in CLASSES if classes[kind])
    print(f'PASS {len(files)} files outside Rust are inventoried: {summary}')
    source_mix(assigned)


if __name__ == '__main__':
    main()
