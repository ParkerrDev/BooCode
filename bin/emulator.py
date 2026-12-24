"""The terminal a check on an agent desk runs in: foot, or kitty where that is not installed."""
import shutil

START = dict(foot=['--config=/dev/null', '--title={title}', '--'],
             kitty=['--config', 'NONE', '-o', 'font_size=9', '--title', '{title}', '--'])


def emulator(title):
    """Its name, and the words that go before the command."""
    name = next((name for name in START if shutil.which(name)), None)
    if name is None:
        raise SystemExit('Install foot or kitty first')
    return name, [name, *(word.format(title=title) for word in START[name])]
