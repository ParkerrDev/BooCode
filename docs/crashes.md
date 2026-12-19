# Repair a crash

Choose **Crash reports** in the desktop sidebar or press **Ctrl U**.
On macOS use **Command U**. Select the project you want an agent to work
in before choosing **Draft repair**. Check the selected folder, provider
and text, then send if appropriate. The repair task asks the agent to
reproduce the problem, establish ownership, fix it in scope and test it.
The draft stays unsent until you act. Existing panes retain their drafts.

## Local intake

On Omarchy, `bin/install` installs the notification adapter. The user
service override set by `bin/activate` puts it on the crash watcher's PATH.
The adapter keeps the original notification and changes its diagnosis
action. Only crashes announced by that watcher arrive automatically. The
watcher's mute list, deduplication, OOM filtering and configured agent still
apply. `bin/activate undo` removes the matching override along with this
installation's launcher integration.

For a crash on another platform or a program the watcher missed, supply the
real PID, program and signal. For example, in a disposable workspace:

```sh
export BOOCODE_HOME="$(mktemp -d)"
id=$(boocode inbox capture 412 example SIGSEGV)
boocode inbox show "$id"
boocode inbox draft "$id"
boocode inbox open "$id"
```

Use `boocode inbox list` for the 100 most recent unresolved reports.
Add `--all` to include published and dismissed reports. Dismiss with
`boocode inbox dismiss ID COUNT` using the occurrence count you reviewed.
A later occurrence invalidates an old decision. Occurrences count arrivals
at the inbox. A repeat after closing a report starts a new record.

A diagnosis can queue a suspected bug without a crash. For instance,
`boocode inbox suggest omarchy omarchy-menu` or
`boocode inbox suggest boocode desktop` prints the local report ID.
The source is a triage hint. A crash in a packaged program alone does
not establish an Omarchy bug. Verify the responsible code or configuration.

The inbox stores a filtered executable basename, signal, PID and times
or a short failure category and local thread reference. It excludes core
data, arguments, transcripts, paths and raw stderr. BooCode records
failed turns, failed or denied tool calls and failures of integrated commands
it waits for. A panic in the desktop, CLI or gateway leaves a marker for
the next workspace open when the state directory is writable. Streaming
commands that replace the process rely on their host or OS for reporting.
Reports stay local. A repair prompt that you send follows the usual provider,
catalog and sync rules.

## Review a GitHub issue

1. Select **Omarchy** or **BooCode** only after confirming responsibility.
   Include reproduction steps, the expected behavior and evidence. For
   Omarchy include the relevant hardware and minimal redacted diagnostics.
2. **Search and preview** checks GitHub authentication and searches open
   and closed issue titles for the component name. This discloses the
   component and repository to GitHub. Review the first 20 matches.
   Check other terms manually if necessary. An exact title match in the
   results blocks submission.
3. Check the account, repository, title and complete body. The template
   includes OS, architecture, BooCode version, local Omarchy version
   when available and a short symptom summary. Check any text you added
   for secrets and private detail. **Back to edit** discards the preview.
4. **Approve and publish** submits that preview once to
   `omacom/omarchy` or `ParkerrDev/BooCode`. It creates an issue only.
   Code publication, patch approval and merging are separate operations.
   A changed GitHub account or report blocks the write. For an unconfirmed
   or interrupted submission check the repository first. There is no
   automatic retry.

Run `bin/test` to exercise the local intake, unsent draft and GitHub
fixture. The publication test uses a disposable home and a private fake
GitHub client. No test issues are filed.
