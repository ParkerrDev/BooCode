"""The hub: one git repository that every machine keeps a clone of, with the
same history reached by more than one way (Jarvis, and a relay on a machine
that the other reaches directly). Each run commits what this machine has
changed, brings in what the others have, and sends the result back."""

from __future__ import annotations

import shutil
import time
from pathlib import Path

from .core import DATA_DIR, HUB, Machine, Report, SyncError, run

BRANCH = "master"
AUTHOR = ("ParkerrDev", "114211845+ParkerrDev@users.noreply.github.com")
SSH = "ssh -o BatchMode=yes -o ConnectTimeout=20"
FETCH_TIMEOUT = 90


def git(*args: str, check: bool = True, timeout: int = 60) -> str:
    """git in the hub's clone, with ssh that never asks anything."""
    done = run(["git", "-C", str(HUB), *args], check=check, timeout=timeout,
               env={"GIT_SSH_COMMAND": SSH, "GIT_TERMINAL_PROMPT": "0"})
    return done.stdout.strip()


def git_ok(*args: str, timeout: int = 60) -> bool:
    """git in the hub's clone; True if it succeeded."""
    done = run(["git", "-C", str(HUB), *args], check=False, timeout=timeout,
               env={"GIT_SSH_COMMAND": SSH, "GIT_TERMINAL_PROMPT": "0"})
    return done.returncode == 0


def ensure_clone(machine: Machine) -> None:
    """The clone exists, on the branch, with this machine's remotes."""
    if not (HUB / ".git").is_dir():
        HUB.mkdir(parents=True, exist_ok=True)
        run(["git", "init", "-q", "-b", BRANCH, str(HUB)])
    git("config", "user.name", AUTHOR[0])
    git("config", "user.email", AUTHOR[1])
    have = set(git("remote").split())
    for name, url in machine.remotes.items():
        if url.startswith("/"):
            ensure_bare(Path(url))
        if name in have:
            git("remote", "set-url", name, url)
        else:
            git("remote", "add", name, url)
    for name in have - set(machine.remotes):
        git("remote", "remove", name)


def ensure_bare(path: Path) -> None:
    """A relay on this machine: a bare repository the other machine pushes to."""
    if not (path / "HEAD").exists():
        run(["git", "init", "-q", "--bare", "-b", BRANCH, str(path)])


def has_commits() -> bool:
    return git("rev-parse", "--verify", "-q", "HEAD", check=False) != ""


def commit_local(machine: Machine, report: Report) -> None:
    """Commit what this machine changed in the clone, if anything."""
    git("add", "-A")
    changed = git("diff", "--cached", "--name-only", check=False).splitlines()
    if not changed:
        return
    names = sorted({changed_name(path) for path in changed})
    subject = f"{machine.name}: " + ", ".join(names[:6]) + (" and more" if len(names) > 6 else "")
    git("commit", "-q", "-m", subject.lower())
    report.did(f"committed {subject}")


def changed_name(path: str) -> str:
    """content/skills/coursework/SKILL.md is "coursework"; mcp.json is itself."""
    parts = path.strip('"').split("/")
    return parts[2] if len(parts) > 2 and parts[0] == "content" else parts[0]


def fetch_all(machine: Machine, report: Report) -> list[str]:
    """Fetch every remote that answers. Returns the ones that did."""
    reached = []
    for name in machine.remotes:
        try:
            git("fetch", "-q", name, timeout=FETCH_TIMEOUT)
        except SyncError as error:
            report.problem(f"{name} did not answer: {error}")
            continue
        reached.append(name)
    return reached


def merge_from(name: str, report: Report) -> None:
    """Bring in what a remote has. Where both sides changed a file, the
    remote's wins and this machine's is kept aside, so nothing is lost."""
    ref = f"{name}/{BRANCH}"
    if git("rev-parse", "--verify", "-q", ref, check=False) == "":
        return
    if not has_commits():
        git("reset", "-q", "--hard", ref)
        report.did(f"took the hub from {name}")
        return
    if git_ok("merge", "-m", f"merge {ref.lower()}", "-q", ref):
        return
    clashes = conflicted()
    if not clashes:
        git("merge", "--abort", check=False)
        raise SyncError(f"merging {name} failed for a reason other than a clash")
    aside = DATA_DIR / "conflicts" / time.strftime("%Y%m%d-%H%M%S")
    for path in clashes:
        mine = git("show", f"HEAD:{path}", check=False)
        (aside / path).parent.mkdir(parents=True, exist_ok=True)
        (aside / path).write_text(mine + "\n")
        git("checkout", "--theirs", "--", path, check=False)
        git("add", "--", path)
    git("commit", "-q", "-m", f"resolve sync conflicts from {ref.lower()}")
    report.problem(f"{len(clashes)} file(s) changed on both sides; {name}'s kept, this "
                   f"machine's put aside in {aside}")


def conflicted() -> list[str]:
    out = git("diff", "--name-only", "--diff-filter=U", check=False)
    return [line for line in out.splitlines() if line]


def push_all(reached: list[str], report: Report) -> None:
    """Send the merged history to every remote that answered."""
    if not has_commits():
        return
    for name in reached:
        ahead = git("rev-list", "--count", f"{name}/{BRANCH}..HEAD", check=False)
        known = git("rev-parse", "--verify", "-q", f"{name}/{BRANCH}", check=False)
        if known and ahead == "0":
            continue
        try:
            git("push", "-q", name, f"HEAD:{BRANCH}", timeout=FETCH_TIMEOUT)
        except SyncError as error:
            report.problem(f"could not send to {name}: {error}")
            continue
        report.did(f"sent to {name}")


def seed(source: Path) -> None:
    """Only the trusted manifest files may enter an empty hub."""
    if not (source / "skills.json").is_file():
        raise SyncError("the seed directory requires skills.json")
    items = [source / f"{name}.json" for name in ("skills", "projects", "files", "mcp")]
    items.extend((source / "instructions").glob("*.md"))
    for item in items:
        if not item.is_file():
            continue
        if not item.resolve().is_relative_to(source.resolve()):
            raise SyncError(f"refusing to publish a path outside the seed directory: {item}")
        target = HUB / item.relative_to(source)
        if not target.exists():
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(item, target)
