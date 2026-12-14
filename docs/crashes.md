# Repair a crash

Click **Click to diagnose with AI** on Omarchy's crash notification. P3 Code
opens with the prompt Omarchy gives OpenCode or Claude Code already in the
composer, word for word, followed by the `coredumpctl info` logs and stack
trace. Nothing appears in between and nothing is sent until you press send.
Existing panes keep their drafts. From a terminal, `p3code diagnose PID`
does the same; it takes the same optional process, binary and signal
arguments as `omarchy-agent-crash`.

**Crash reports** in the sidebar (**Ctrl U**, **Command U** on macOS) keep a
local record of each crash. **Diagnose with AI** there puts the same prompt
in a new draft. Reports that are not crashes get a repair task instead.

## Local intake

On Omarchy, `bin/install` installs the notification adapter. The user
service override set by `bin/activate` puts it on the crash watcher's PATH.
The adapter keeps the original notification and changes its diagnosis
action. Only crashes announced by that watcher arrive automatically. The
watcher's mute list, deduplication, OOM filtering and configured agent still
apply. It saves a local report, then the click runs `p3code diagnose` with
the PID, process, binary and signal the watcher recorded. If saving the
report fails, the click still opens the draft.

### Activation and recovery

On a stock Omarchy install, Super+Ctrl+Shift+A opens `omarchy-agent --pick`.
`bin/activate` adds the P3 Code include to the user's `bindings.lua`, enables
the bar widget if needed and installs the watcher drop-in. It records which
parts it added in `~/.local/share/omarchycode/activation-state`. A second
activation keeps that record. On a failed service restart or Hyprland
validation the script attempts to restore all three settings and reloads
the desktop again.

`bin/activate undo` removes the owned include, disables the widget if it
was added, and removes an owned drop-in only while it matches the shipped
file. A linked drop-in blocks activation. A symlink to a writable user
bindings file stays a symlink. For older installations, undo uses the
earlier widget marker and pre-install bindings backup as evidence of
ownership. It leaves ambiguous settings in place.

Run the [activation checks](../tests/activation.py) with
`python3 -B tests/activation.py`. They use disposable homes and stand-ins
for shell and service commands. To [test notification routing](../tests/crash_route.py),
run `python3 -B tests/crash_route.py ~/.local/bin/p3code`. To exercise the
[installed desktop](../tests/crash_desktop.py), use a fresh output directory
with `python3 -B tests/crash_desktop.py /tmp/p3-crash-review`. This uses the
installed notification adapter with a local capture program in place of
the notification display, two simulated reports, and a private 1600 by
1000 agent desk. See the [results](activation-checks.json).

### Capture a report manually

For a crash on another platform or a program the watcher missed, supply the
real PID, program and signal. For example, in a disposable workspace:

```sh
export PBRAINCODE_HOME="$(mktemp -d)"
id=$(tasto inbox capture 412 example SIGSEGV)
tasto inbox show "$id"
tasto inbox draft "$id"
tasto inbox open "$id"
```

Use `tasto inbox list` for the 100 most recent unresolved reports.
Add `--all` to include published and dismissed reports. Dismiss with
`tasto inbox dismiss ID COUNT` using the occurrence count you reviewed.
A later occurrence invalidates an old decision. Occurrences count arrivals
at the inbox. A repeat after closing a report starts a new record.

A diagnosis can queue a suspected bug without a crash. For instance,
`tasto inbox suggest omarchy omarchy-menu` or
`tasto inbox suggest tasto desktop` prints the local report ID.
The source is a triage hint. A crash in a packaged program alone does
not establish an Omarchy bug. Verify the responsible code or configuration.

The inbox stores a filtered executable basename, signal, PID and times
or a short failure category and local thread reference. It excludes core
data, arguments, transcripts, paths and raw stderr. Tasto records
failed turns, failed or denied tool calls and failures of integrated commands
it waits for. A panic in the desktop, CLI or gateway leaves a marker for
the next workspace open when the state directory is writable. Streaming
commands that replace the process rely on their host or OS for reporting.
Reports stay local. A repair prompt that you send follows the usual provider,
catalog and sync rules.

## Review a GitHub issue

1. Select **Omarchy** or **Tasto** only after confirming responsibility.
   Include reproduction steps, the expected behavior and evidence. For
   Omarchy include the relevant hardware and minimal redacted diagnostics.
2. **Search and preview** checks GitHub authentication and searches open
   and closed issue titles for the component name. This discloses the
   component and repository to GitHub. Review the first 20 matches.
   Check other terms manually if necessary. An exact title match in the
   results blocks submission.
3. Check the account, repository, title and complete body. The template
   includes OS, architecture, Tasto version, local Omarchy version
   when available and a short symptom summary. Check any text you added
   for secrets and private detail. **Back to edit** discards the preview.
4. **Approve and publish** submits that preview once to
   `omacom/omarchy` or `ParkerrDev/pBrainCode`. It creates an issue only.
   Code publication, patch approval and merging are separate operations.
   A changed GitHub account or report blocks the write. For an unconfirmed
   or interrupted submission check the repository first. There is no
   automatic retry.

Run `bin/test` to exercise the local intake, unsent draft and GitHub
fixture. The publication test uses a disposable home and a private fake
GitHub client. No test issues are filed.
