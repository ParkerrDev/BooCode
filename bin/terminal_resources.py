"""Read CPU and resident memory for a Linux terminal workload."""
from pathlib import Path


def family(pid):
    todo = [str(pid)]
    samples = {}
    while todo:
        if len(samples) >= 256:
            raise RuntimeError('Unexpected process count')
        item = todo.pop()
        if item in samples:
            continue
        process = Path('/proc', item)
        for path in (process / 'task').glob('*/children'):
            todo.extend(path.read_text().split())
        fields = (process / 'stat').read_text().rsplit(') ',1)[1].split()
        memory = {line.split(':',1)[0]:int(line.split()[1])
                  for line in (process / 'smaps_rollup').read_text().splitlines()
                  if line.startswith(('Pss:', 'Rss:'))}
        samples[item] = (int(fields[11])+int(fields[12]), memory['Pss'], memory['Rss'])
    return samples
