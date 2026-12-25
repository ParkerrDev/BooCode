"""Create the legacy Python adapter only in disposable test directories."""
from pathlib import Path
from shutil import copyfile

HERE = Path(__file__).resolve().parent


def fixture(directory, *, delivery=True):
    source = (HERE / "terminal.py").read_text()
    (directory / "terminal.py").write_text(source + '\nif __name__ == "__main__":\n    sys.exit(main(sys.argv[1:]))\n')
    if delivery:
        copyfile(HERE / "transport.py", directory / "transport.py")
