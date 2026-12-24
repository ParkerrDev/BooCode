"""Observe only a benchmark application's own CPU, memory and DRM clients."""
from pathlib import Path
import os
import re
import time


def parse_drm(text):
    """Return per-engine busy nanoseconds for one kernel client, if exported."""
    pairs = [line.split(':', 1) for line in text.splitlines() if line.startswith('drm-') and ':' in line]
    fields = {k: v.strip() for k, v in pairs}
    client = fields.get('drm-client-id', '')
    if not client.isdecimal() or 'drm-driver' not in fields:
        return {}
    key = (fields['drm-driver'], fields.get('drm-pdev', ''), client)
    return {(*key, name[11:]): int(value.split()[0]) for name, value in fields.items()
            if name.startswith('drm-engine-') and not name.startswith('drm-engine-capacity-')
            and re.fullmatch(r'\d+\s+ns', value)}


def engines(pids):
    # Descriptors can be shared between the desktop and helper processes.
    counters = {}
    try:
        for pid in pids:
            files = Path('/proc', pid, 'fdinfo')
            for entry in files.iterdir():
                try:
                    if not os.readlink(files.parent/'fd'/entry.name).startswith('/dev/dri/'):
                        continue
                    values = parse_drm(entry.read_text())
                except FileNotFoundError:
                    continue
                for key, ns in values.items():
                    counters[key] = max(counters.get(key, 0), ns)
    except (PermissionError, ProcessLookupError):
        return {}
    return counters


def gpu_cost(before, after):
    if not before or before.keys() != after.keys():
        return None
    elapsed = {}
    for key, start in before.items():
        delta = after[key] - start
        if delta < 0:
            return None
        category = f'{key[0]}/{key[-1]}'
        elapsed[category] = elapsed.get(category, 0) + delta
    return elapsed


def snapshot(processes, pid):
    items = processes(pid)
    return items, engines(items), time.monotonic_ns()


def report(first, last):
    before, gpu_before, start = first
    after, gpu_after, stop = last
    seconds = (stop-start) / 1e9
    ticks = None
    if before.keys() == after.keys():
        changes = [after[k][0]-before[k][0] for k in before]
        if min(changes) >= 0:
            ticks = sum(changes)
    return dict(seconds=seconds, processes=len(after),
                cpu=100*ticks/os.sysconf('SC_CLK_TCK')/seconds if ticks is not None else None,
                pss_kib=sum(s[1] for s in after.values()),
                rss_kib=sum(s[2] for s in after.values()),
                engines_ns=gpu_cost(gpu_before, gpu_after))


def watch(h, desk, profile, app, marks, pid):
    start = snapshot(h.processes, pid)
    time.sleep(1)
    idle = report(start, snapshot(h.processes, pid))
    body, end = h.crops(app)
    _, prompt, letter = marks
    with h.Image.open(profile.parent/f'{app}-prompt.png') as image:
        deleted = image.convert('L').crop(end)
    # Only change the suffix. Refuse to count a key without its visible effect.
    frames = []
    first = snapshot(h.processes, pid)
    for key in ('BackSpace', 'w') * 4:
        begin = h.CLOCK()
        h.ws('key', desk, key)
        for _ in range(24):
            image, done, capture = h.capture(desk, profile.parent/'activity.png')
            delta = h.difference(image.crop(end), letter)
            correct = delta < 4 if key == 'w' else delta >= 10 and h.difference(image.crop(end), deleted) <= 4
            if correct and h.difference(image.crop(body), prompt) <= 4:
                frames.append(dict(key=key, ms=(done-begin)/1e6, capture_ms=capture))
                break
        else:
            raise RuntimeError(f'{app} did not echo {key}')
    active = report(first, snapshot(h.processes, pid))
    return dict(idle_cpu=idle['cpu'], idle_seconds=idle['seconds'],
                processes=idle['processes'], pss_kib=idle['pss_kib'], rss_kib=idle['rss_kib'],
                idle_engines_ns=idle['engines_ns'], activity=active, edits=frames)
