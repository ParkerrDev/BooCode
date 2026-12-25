"""Confirm that local teaching commands in the TUI never reach the provider."""
from pathlib import Path
import json
import re
import sys
import tempfile

from action_learning import ASK, Project
from terminal import ENTER, Session


def terminal(project, commands, marker='Demo'):
    """Each command is written in the message box, and its answer waited for."""
    session = Session(project.root/'state', 45, 160, [project.thread], project.env, project.project,
                      [project.binary, 'tui'])

    def plain(words):
        return re.sub(r'[\s│]+', '', words)

    def written(screen):
        """The message box is the last frame on the page."""
        return plain(screen.text().rpartition('╭')[2])

    def answered(response):
        return lambda screen: '/brain' not in written(screen) and plain(response) in plain(screen.text())
    try:
        session.sees(marker)
        for command, response in commands:
            # The space ends the search for a command that the slash began.
            session.send(f'/brain {command} '.encode())
            session.sees(lambda screen: plain(f'/brain {command}') in written(screen))
            session.send(ENTER)
            session.sees(answered(response))
        session.quit()
        session.restored()
    finally:
        session.close()


def check(project):
    message = project.review(ASK, 3)
    terminal(project, [('teach ' + command, response) for command, response in [
            ('status --consent', f'/brain teach once {message} --consent'),
            (f'until-ready {message}', 'Nothing was sent'),
            (f'until-ready {message} --consent', '8 checks left'),
            ('stop --consent', 'Learning is off'),
            (f'once {message} --consent', 'Review the latest unedited reply'),
        ]])
    assert not project.teach()['learning']
    assert len(json.loads(project.cli('messages',project.thread)))==2
    assert (project.root/'calls').read_text().splitlines()==['call']
    sample = project.review("filename: Red Car", "red_car.md")
    terminal(project, [
        ("teach status --consent", "new_project.md"),
        (f"teach until-ready {sample} --consent", "8 checks left"),
    ])
    project.send("filename: Blue Train", "blue_train.md")
    terminal(project, [
        ("suggest filename: Pink Bird --consent", "pink_bird.md"),
        ("run filename: Yellow Bird --consent", "yellow_bird.md"),
    ])
    assert (project.root/'calls').read_text().splitlines()==['call']*3
    assert len(json.loads(project.cli("messages",project.thread)))==6
    sample = project.review('Branch name: CORE-45 Fix Cache', '**fix/CORE-45-fix-cache**')
    terminal(project, [
        ('teach status --consent', 'fix/APP-42-new-project'),
        (f'teach until-ready {sample} --consent', '8 checks left'),
    ])
    project.send('Branch name: API-52 Add Tests', 'fix/API-52-add-tests')
    terminal(project, [
        ('suggest Branch name: P3-007 Retry API --consent', 'fix/P3-007-retry-api'),
        ('run Branch name: IOS-149 Restore Tab --consent', 'fix/IOS-149-restore-tab'),
    ])
    assert (project.root/'calls').read_text().splitlines()==['call']*5
    assert len(json.loads(project.cli('messages',project.thread)))==10
    rule = 'Read the release notes before editing the changelog.'
    saved = json.loads(project.cli('brain','learn',project.thread,'skill','review',rule,'--consent'))
    terminal(project, [(f"skill use review {saved['revision']} --consent", "Skill loaded.")])
    seat = project.root/f'state/seats/thread-{project.thread}.json'
    kept = seat.read_text()
    assert json.loads(kept)['draft']==f'Project skill · review\n{rule}\n\n'
    assert (project.root/'calls').read_text().splitlines()==['call']*5
    assert len(json.loads(project.cli('messages',project.thread)))==10
    terminal(project, [], 'Read the release notes')
    assert seat.read_text()==kept
    assert (project.root/'calls').read_text().splitlines()==['call']*5
    print('PASS project skill saved and restored as an unsent terminal draft')
    print('PASS terminal issue keys and bold reply review')
    print('PASS terminal naming review, preview and local replay')
    print('PASS terminal preview, missing consent, start, stop and stale approval with no new agent turn')


if __name__=='__main__':
    with tempfile.TemporaryDirectory() as tmp:
        check(Project(tmp, Path(sys.argv[1]).resolve(strict=True),
                      Path(sys.argv[2]).resolve(strict=True) if len(sys.argv)>2 else None))
