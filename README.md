# pBrainCode

Run up to four coding sessions side by side.

[Visit BooCode](https://pbraincode.netlify.app/)

<p align="center">
  <a href="https://pbraincode.netlify.app/">
    <img src="https://api.microlink.io?url=https://pbraincode.netlify.app/&amp;screenshot=true&amp;fullpage=true&amp;crop=center&amp;embed=screenshot.url" alt="BooCode" width="100%">
  </a>
</p>

<details>
<summary><b>Desktop workspace</b></summary>

![pBrainCode with four independent conversations](desktop/workspace.png)

</details>

<details>
<summary><b>Existing installations</b></summary>

This project was previously called OmarchyCode. Both `pbraincode` and `omarchycode` open the same
workspace. Existing provider names, launchers, plugin IDs, bundle IDs and
the data directory remain compatible. Use `PBRAINCODE_HOME` for a separate
workspace. With it unset, the original `OMARCHYCODE_HOME` still applies.

[Rune](https://github.com/anomalyco/rune) renders the Rust desktop and
iPhone clients. The terminal uses Crossterm. The pane shortcuts and zoom
interaction take inspiration from [Herdr](https://github.com/herdrdev/herdr).

</details>

<details>
<summary><a name="start-on-omarchy"></a><b>Start on Omarchy</b></summary>

Build with recent stable Rust, a C compiler, Git, pkg-config and the Wayland,
Vulkan, XKB, font and D-Bus development libraries. The bundled integrations
also use Bash, Python 3.11+ and Node. Enable a provider by installing and
signing in to its own CLI. Both the Omarchy installer and Mac build package
pBrain with pBrainCode. Source builds need Git access to ParkerrDev/pbrain
and SQLite with FTS5. pBrainShell is optional.

```sh
bin/install
bin/activate
pbraincode open
```

The installer uses the current user's home. Activation binds
**Super+Ctrl+Shift+A**, puts a usage button next to Agents and routes the
crash watcher's diagnosis action to a draft. It never sends a crash report.
The original picker remains available through `omarchy-agent --pick`.
Run `bin/activate undo` to restore the shortcut, watcher and bar placement.
The program, theme hook and workspace remain installed.

[System](desktop/system.png) follows the Omarchy palette, including the icon frame and primary
actions. The terminal refreshes its palette with Ctrl+R. On a machine without
an Omarchy palette, System uses the dark fallback. **Pure black** uses
OpenAir's black background, white actions and neutral surfaces. Preferences
are under Ctrl+Comma or `pbraincode settings black`. The launcher's accent
always follows Omarchy. The white prompt inside the Omarchy mark stays fixed.

</details>

<details>
<summary><a name="work-in-panes"></a><b>Work in panes</b></summary>

Use Cmd on macOS in place of Ctrl for desktop shortcuts. Press F1 for help.
Click a pane or choose its number to focus it. On normal exit, each desktop
window and terminal saves its layout, focus, scroll positions and unsent
drafts in a private local file. The first window of each kind shares thread
order. Restoring unsent drafts takes priority over that order.

| Action | Desktop | Terminal |
| --- | --- | --- |
| Start a new pane | Ctrl+T or Split | Ctrl+N or Ctrl+B then % |
| Focus a pane | Ctrl+1 to Ctrl+4 | Tab or Ctrl+B then 1 to 4 |
| Maximize or restore | Ctrl+M | Ctrl+Z |
| Resize a split | Drag a divider, Ctrl+[ or Ctrl+] for columns, Ctrl+- or Ctrl+= for rows | Ctrl+B then arrow keys |
| Reset split sizes | Ctrl+0 | Ctrl+B then 0 |
| Delegate to another provider | Ctrl+D | Ctrl+D |
| Inspect usage windows and resets | Open the provider menu | Ctrl+L |
| Find a thread or message | Ctrl+F | `pbraincode find TEXT` in a shell |
| Read older or newer messages | Older, Newer, Latest | Ctrl+B then Page Up or Page Down, End for latest |
| Reuse a prompt | Ctrl+K | Ctrl+P, then type to filter |
| Edit a message | Pencil, then Ctrl+Enter | Ctrl+E, choose a message, then Enter |
| Review Git changes | Ctrl+G | `pbraincode changes PROJECT` in a shell |
| Close the pane | Ctrl+W | Ctrl+W |
| Refresh | Ctrl+R | Ctrl+R |
| Exit and stop local jobs | Ctrl+Q | Ctrl+Q |

Run `pbraincode tui` or pass up to four thread IDs. Ctrl+C stops the
focused terminal agent or clears an idle draft. Ctrl+K opens commands for
choosing an account, delegating, or opening an existing conversation.
Page Up, Page Down and the mouse wheel scroll a pane. Home shows the
start of its current page. Use Ctrl+B then Page Up or Page Down to jump a
page at a time. End or sending a prompt returns to the live conversation.
Ctrl+N cycles through enabled providers. A short terminal shows just the
focused pane. Tab still switches panes. Desktop users can choose a provider in
the composer. Delegate opens a child with recent context up to the point
of delegation. Both agents can write to the same checkout. For isolation,
choose a single folder and use Ctrl+G to create a worktree on a new branch.

Choose **Project folders** in the desktop header or **Choose working folder**
in Ctrl+K in the terminal. Selecting one folder directs the next agent turn,
terminal, diff and worktree to that folder. Child threads inherit the choice.
Use **All project folders** to include every root again. A missing folder
blocks a launch in that scope. Earlier conversation text stays in context.
This choice controls routing and leaves filesystem permissions unchanged.

Use `pbraincode folder THREAD /absolute/path` to set a folder from the CLI,
`pbraincode folder THREAD` to inspect it or `pbraincode folder THREAD --all`
to reset it. Pass the path after `changes PROJECT` or `worktree PROJECT BRANCH`
to target that repository directly.

If a drive disconnects, reconnect it before starting another turn. pBrainCode
checks the device and directory numbers so it can reject an empty mount point
or a different checkout at the same path. If those numbers changed, inspect
the contents first. Stop the project's agents, then run
`pbraincode reconnect PROJECT /absolute/path` to accept the new directory
for that project. Older and imported projects record each folder on first use.

Each sent prompt and each revision of a user message enters the searchable
catalog. Identical text moves to the front. Use the pencil on either side
of a conversation to edit, then Ctrl+Enter to save. Undo restores the
previous text. Editing never runs a tool. The next turn can include up
to 32 recent messages, 32,768 characters per message and 96 KiB of
formatted history overall. Reuse an older prompt to bring it back into
context. In the terminal, press Ctrl+E and type to filter. Page Down and
Page Up move through older and newer matches. Home returns to the latest
matches. For large replies, `pbraincode edit MESSAGE -` reads up to 2 MiB
from stdin. User prompts and their revisions stay within 128 KiB.
Ctrl+U there undoes a revision. Inside the editor it clears the text.
Enter saves the change. Esc cancels.

Choose **Older**, **Newer** or **Latest** to move through a long thread on
desktop or iPhone. The desktop reads up to 128 messages per pane at a time
and saves the open page on quit. A new send returns to the live conversation.

Open **Earlier versions** in the desktop or phone editor, or press Ctrl+R in
the terminal editor. Use Left and Right in the terminal to browse versions
and Up and Down to scroll. Esc returns to the draft. Viewing an older
version leaves both the draft and the saved text intact.
Use `pbraincode revisions MESSAGE`
to inspect older versions. Page backwards with `pbraincode messages THREAD BEFORE`,
where BEFORE is the oldest message ID displayed.

</details>

<details>
<summary><a name="github-actions-alerts"></a><b>GitHub Actions alerts</b></summary>

Use `pbraincode status` to find the local project and thread IDs. With
`gh` on PATH and read access to Actions on github.com, subscribe a project
to a repository. For example, to watch this repository in project 1, run

```sh
pbraincode alerts enable 1 ParkerrDev/pBrainCode
pbraincode alerts check
pbraincode alerts list 1
```

The desktop, TUI, running CLI turns and gateway poll enabled repositories
about once a minute. Use `pbraincode alerts watch` to keep polling in a
terminal while those clients are closed. Use `alerts disable 1 ParkerrDev/pBrainCode`
to pause. Subscriptions start at first enablement and belong to one local
project per repository. A failed poll retries after 30 seconds, backing off
to 15 minutes. The list shows poll failures and the latest 100 events.

On Linux, `bin/install` also installs an optional user service. To watch
while signed in even when pBrainCode is closed, run

```sh
systemctl --user daemon-reload
systemctl --user enable --now pbraincode-alerts.service
```

Stop the background watcher with
`systemctl --user disable --now pbraincode-alerts.service`.
Open clients continue to poll subscribed projects.

For direct pushes, pBrainCode tags the local Git reflog of agents it
launches in subscribed projects. It checks the checkout and GitHub origin
and looks for an exact commit among the latest 512 HEAD reflog entries.
If the provider clears the tag, the commit came from outside the app,
or a PR should follow a specific thread, link it explicitly. For example,
use either command for thread 7 in the relevant checkout.

```sh
pbraincode alerts link 7 ParkerrDev/pBrainCode "$(git rev-parse HEAD)"
pbraincode alerts link 7 ParkerrDev/pBrainCode pr:17
```

An exact commit takes priority. Otherwise the PRs reported by GitHub must
point to a single owner. Unmatched and ambiguous failures appear under
**Project changes** (Ctrl+G) and in `alerts list`. Linking later can route a
pending notice. The app never guesses from a branch name.

The standard Codex profile and its accounts use the app server in subscribed
projects. An active turn receives an alert through `turn/steer`. Idle threads,
rejected steering requests and single-input providers get pending notices
with their next prompt. Failed launches keep the notices queued. The alert
includes the repository, branch, commit, workflow, first available failed
job and an attempt link. The app builds the link itself and labels the
bounded JSON as untrusted. It never adds notices to the prompt catalog,
fetches logs, reruns a workflow, applies a fix or changes notification settings.

Only failures, timeouts and startup failures qualify. Each poll scans up
to ten pages of 100 completed runs, with a recent overlap, and checks up
to 100 jobs per new failure. Older attempts can fall outside that window.
The repository, run ID and attempt identify a notice across restarts.
[Two-way sync](remote/README.md#sync-a-second-linux-or-macos-computer)
shares delivery receipts. Sync before resuming on another device. Devices
that deliver before exchanging receipts can both show the same failure.

</details>

<details>
<summary><a name="providers-and-tools"></a><b>Providers and tools</b></summary>

```sh
omarchycode help
omarchycode usage
omarchycode models
omarchycode tool list
```

The five bundled profiles use Codex, Claude, OpenCode, Brainshell and the
local ChatGPT adapter. A custom profile is an executable with literal
arguments. It receives the prompt on stdin and writes UTF-8 to stdout.
In **Settings**, open **Provider accounts** to add, edit, enable or disable a
provider. Use one argument per line. **Send test** runs the unsaved command
in a temporary directory with a fixed prompt and a 20 second deadline.
The command runs as your user and can use provider credits. Use `cat` to
test locally. Existing threads keep their provider name. New turns use the
latest saved definition. If another window saved a change first, reopen
the profile to see it.

For a CLI smoke test, use `pbraincode provider Echo cat`. The first selected folder is the working
directory. Selected roots are available as JSON in `OMARCHYCODE_ROOTS`. Codex
and Claude also receive the additional directories as arguments.

Add a separately authenticated profile with
`pbraincode account Work Codex /absolute/path/to/config`. Use an existing
directory. Account directories are supported for Codex, Claude and Grok.
They separate CLI configuration. They share the operating system user,
network and machine identity. Provider commands run with your permissions.
Keep secrets in the provider's own credential manager.

`pbraincode disable NAME` hides a profile and prevents new runs.
`pbraincode enable NAME` restores it. The bar shows the highest reported
usage among enabled profiles. Click for individual windows and free reset
credits, or right-click to launch. The data comes from Omarchy's usage
collector. A profile may specify its own absolute `usage_file` in
`providers.json`. The panel shows usage and remaining allowance for
each reported window. An expired window or credit disappears until the
next reading. A reading expires after an hour. Offline, stale and missing
readings have distinct labels. A zero is shown only when reported.

When Omarchy collects several subscriptions in one file, run
`pbraincode usage-accounts Codex` to see the available local IDs. Enter
the matching ID in **Settings** under **Provider accounts**, or supply
it when creating an account. For example, if the usage record contains
an ID named `work`, use
`pbraincode account Office Codex /absolute/path/to/config work`.
The ID selects the meter only. The account directory determines which
credentials the provider uses.

The default profile follows the collector's active subscription. A
separate account folder needs its own usage file or an explicit
`usage_account` ID to read a shared collector. A missing or ambiguous ID
never inherits another subscription's totals. When copying profiles to an
older client, remove the optional `usage_account` field first.

In the terminal, **Ctrl+L** opens all usage windows and reset credits,
even with four panes open. Use the arrows, Page Up, Page Down, Home or End
to scroll. The list refreshes every two seconds while open. Press **R**
for an immediate refresh and **Esc** to return to your draft.

### Compare and choose models

Open **Model scores** and search for a model. The public Artificial Analysis
leaderboard ranks measured variants by Intelligence Index. Times are in
seconds and prices are in USD per million input or output tokens. Missing
values and unpublished versions appear as `n/a`. **Copy results** includes
the source links and retrieval time.

Select the exact variant and enter the ID your provider accepts. **Save and
apply** remembers that pair for this account configuration and sets the
pane's next turn. Verify the provider's effort and deployment settings too.
Two variants can share a release name. To skip saving a mapping, enter the
ID without selecting a result and choose **Apply to pane**. Clear the field
with no variant selected to use the profile default.

Live searches require `artificial-analysis-mcp` on PATH. The desktop and
`pbraincode models QUERY` share a local cache of the last 32 successful
queries. Offline and rate-limited searches label saved results with their
original retrieval time. Queries without a saved result show the error.
A retry delay applies across restarts.

This works with Codex, Claude, OpenCode and Brainshell. The latter two use
`provider/model`. To inspect, set or clear the override from a shell, use
`pbraincode model THREAD`, `pbraincode model THREAD ID` or
`pbraincode model THREAD -`. No turn is sent when choosing a model.

An agent started here can run `pbraincode delegate here NAME TEXT` from
its shell. It receives the child reply on stdout. Use a thread ID in
place of `here` outside an agent. A dash in place of TEXT reads stdin.
Use `pbraincode project NAME FOLDER...` to create a multi-folder project.

</details>

<details>
<summary><a name="shell-permissions-and-project-knowledge"></a><b>Shell permissions and project knowledge</b></summary>

The Brainshell profile checks `bs --help` before negotiating protocol v1.
An older shell keeps its original command. Once a task has started it is
never retried on the other transport. A completed session resumes only in
the same thread, configuration and folders. Editing history invalidates it.
Use `pbraincode shell-usage THREAD` for the last recorded token counts.

When a tool asks permission, read the request and choose **Deny** or
**Allow once** in that pane. In the terminal press Alt+N or Alt+Y.
An oversized request needs full review in the CLI. Read
`pbraincode permission THREAD` and use `pbraincode deny THREAD TICKET`
or `pbraincode approve THREAD TICKET`. Every ticket expires on use,
stop or timeout. The OpenAir stop grant cannot approve a tool.

Type `/brain help` in either composer. Commands run in the selected folder
or the first root of the project. Add `--consent` for each operation.
Use `/brain history --consent` to review revisions. A failed request stays
in the pane and never triggers an automatic provider retry.

For a reproducible example, choose a non-Brainshell profile that answers
file counts with decimal numbers. Replace 7 with the thread ID. Use
different project files with known contents.

```sh
pbraincode send 7 'count lines in a.txt'
pbraincode brain observe 7 lines a.txt --consent
pbraincode send 7 'count lines in b.txt'
pbraincode brain observe 7 lines b.txt --consent
pbraincode brain explain 7 'count lines in c.txt' --consent
pbraincode brain run 7 'count lines in c.txt' --consent
```

The host verifies the latest unedited pair before sharing the provider name,
typed count step, relative path, request and decimal answer. Only lines,
words and bytes in a project text file are supported. No automatic learning
or account transfer occurs. A run enters the reusable prompt catalog.
`pbraincode brain undo 7 REVISION --consent` reverts a learned record.
It cannot reverse an external tool's effects.

Use `pbraincode brain share 7 count-lines REVISION CHANNEL DEVICE --consent`
to send one revision through the installed OpenAir file sender to a paired
device. For a private transport of your choice, replace `share` with
`export`, omit DEVICE and protect the JSON output. Select the same channel
and a local thread on the other device.

```sh
pbraincode brain import 12 CHANNEL --consent < received.json
pbraincode brain inspect 12 REVISION --consent
```

Imports are staged. Recheck actions with two fresh local examples. Review
non-executable knowledge before `pbraincode brain verify 12 REVISION --consent`.
Conflicts preserve the receiver's record. Find skills with
`pbraincode brain skills 12 --consent` and notes with
`pbraincode brain memory 12 --consent`. The app runs the bundled
`pbraincode-engine` beside its executable. The installer adds a `pbrain`
command if that name is free. Unpackaged builds can find it on PATH.
Its records are separate from normal settings sync.

To measure an active count action, use
`pbraincode brain optimize 7 REVISION --consent`. Check the returned timing
and promotion decision. Use `pbraincode brain feedback 7 cancelled --consent`
to record a cancelled attempt. A feedback record never triggers a retry.
The host forwards `PBRAIN_RECORD`, `PBRAIN_LEARN`, `BS_RECORD` and
`BS_LEARN`. Setting any of them to `off` prevents new observations,
imports, verification, learning, optimization and feedback through the host.

</details>

<details>
<summary><a name="devices"></a><b>Devices</b></summary>

- **Mac**. On Apple Silicon, run `bin/mac-build` with Xcode, ImageMagick,
  Python 3 and the ARM64 Rust target. The application is under
  `target/aarch64-apple-darwin/release`. The CLI lives inside
  `pBrainCode.app/Contents/MacOS`. The package is not notarized.
  See [Apple installation](docs/apple.md) for signing, upgrade checks and
  deployment from strixy.
- **iPhone**. [Build and connect](remote/README.md) through a private HTTPS
  route to the computer running the agents. The gateway defaults to read-only.
  The host supplies its colors on refresh. Device builds need Apple signing.
- **Browser**. Run `pbraincode tool browser install brave` on each machine.
  Replace brave with chrome or chromium as needed. Use **Load unpacked** on
  the browser's extensions page and select the printed folder. Sharing is
  scoped to one tab. A link click requires approval in the extension.
  The [Chromium test](docs/browser-check.md) covers grants and revocation.
- **Sync**. [Set up skills and MCP](integrations/README.md) with a trusted
  hub. [Two-way sync](remote/README.md) exchanges theme, preferred provider and
  saved prompts on demand. The host grants sync separately from agent control.
  Account homes and provider commands stay on the device.
- **OpenAir**. Import the [plugin](openair/adapter/SKILL.md) from
  `~/.local/share/omarchycode/openair` on Linux or from
  `Contents/share/omarchycode/openair` in the Mac app. OpenAir handles
  host approval. Use `pbraincode inspect THREAD` to find the current turn.
  Use `pbraincode openair-stop THREAD TURN allow` to let OpenAir cancel that
  turn. Replace `allow` with `deny` to revoke. The plugin can count threads
  and check status without receiving the transcript or account name.

</details>

<details>
<summary><a name="migration-and-scope"></a><b>Migration and scope</b></summary>

The workspace lives in `~/.local/share/omarchycode`. Override it with
`OMARCHYCODE_HOME`. History, revisions and prompts are local plaintext.
Use a private directory and avoid entering credentials in prompts.

```sh
omarchycode import-t3 "$HOME/.t3/userdata/statev2.sqlite"
```

Import reads active T3 v2 projects, threads, completed messages and file
references. It retains worktree paths, including missing directories. A
missing checkout must be restored before running its agent. Repeat imports
preserve locally edited messages. Review imported projects before sending.
To copy local files and activity summaries as well, use archive mode.

```sh
omarchycode import-t3 "$HOME/.t3/userdata/statev2.sqlite" --archive
omarchycode activity THREAD
omarchycode attachments MESSAGE
omarchycode export-file ID NEW_PATH
```

Files are stored inside the private database in plaintext. The archive
accepts regular files up to 64 MiB from the adjacent attachments directory.
Check the unavailable count for missing files. A failed import rolls back
as one transaction. Export never overwrites an existing file. Activity
summaries are historical. Live jobs, original provider sessions, raw tool
output and pending decisions remain in T3. Ctrl+G offers **Open in T3**
for the current project, and `pbraincode t3` passes arguments to an installed
T3 CLI. The two applications keep separate histories.

This is an early replacement. Full T3 feature parity, automatic network
pairing, integrated terminal emulation, native PR workflows, background
scheduling and rich provider event streams remain unfinished. The
[integration inventory](integrations/DECISIONS.md) records what is bundled
and which existing services still need to stay installed.

</details>

<details>
<summary><a name="verify"></a><b>Verify</b></summary>

Use `bin/check-actions ~/.local/bin/pbraincode` on Linux with Bubblewrap,
Codex and zstd under /usr. It exercises real steering against a loopback
model, automatic polling, commit and PR ownership, retries and idle delivery.
For a live read-only check, `bin/check-actions-live ~/.local/bin/pbraincode`
replays a recent public GitHub CLI failure in a disposable workspace.
It requires a failed run among the latest 100 completed runs.

`bin/check-knowledge ~/.local/bin/pbraincode` exercises installed pbrain
with temporary project data. Use `bin/check-cross ~/.local/bin/pbraincode`
on Linux with Bubblewrap, pbrain and bs installed for two-way reuse
without external network access. The tests remove their provider before
replaying a held-out file.

Run `bin/test` with the build dependencies, ShellCheck, jq, Lua, Bend,
desktop-file-utils and Node 22+. It runs strict Clippy, Rust tests, an
isolated terminal session, the integration checks and the Bend laws.
The [proof notes](proofs/README.md) map each abstract law to Rust regression
tests and describe what the models leave out.
On Linux with Bubblewrap, zstd and an installed Codex CLI under /usr, run
`bin/check-agents target/release/omarchycode` to exercise four independent
CLI processes in a network namespace against a local Responses test server.
Append `--desktop` to drive the same four agents through Rune. With Brainshell
installed and a local model serving tool calls on `127.0.0.1:8082/v1`, run
`bin/check-brainshell target/release/omarchycode` to check cancellation,
file reads and recovery using an isolated home and disposable project.
The check uses the first model advertised by that server. Append `--desktop`
to exercise the same model in Rune. Brainshell tool results appear live in
the pane and on the CLI's standard error stream. Conversation history and subsequent
turns use the answer text without the timing footer. Run
`pbraincode activity THREAD` to inspect the saved tool names and outcomes.
See [measurements](docs/startup.md) for the terminal startup procedure.

</details>
