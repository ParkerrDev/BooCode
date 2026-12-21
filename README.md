![BooCode with four independent conversations](desktop/workspace.png)

<a id="p3-code"></a>
<a id="pbraincode"></a>
<a id="omarchycode"></a>

# BooCode

BooCode is a coding workspace named after Boo, a lilac-crowned Amazon.
Run up to four agents side by side. Split a pane, send a task to a
different provider, inspect the changes, then come back to the same threads
in the terminal or on your phone. Save a repeatable task as an Action
and run it locally on new inputs without another model call.

[Rune](https://github.com/anomalyco/rune) renders the Rust desktop and
iPhone clients. The terminal uses Crossterm. The pane shortcuts and zoom
interaction take inspiration from [Herdr](https://github.com/herdrdev/herdr).

## Start on Omarchy

Build with recent stable Rust, a C compiler, Git, pkg-config and the Wayland,
Vulkan, XKB, font and D-Bus development libraries. The bundled integrations
also use Bash, Python 3.11+ and Node. Enable a provider by installing and
signing in to its own CLI. Both the Omarchy installer and Mac build package
pBrain with BooCode. Source builds need Git access to ParkerrDev/pbrain
and SQLite with FTS5. pBrainShell is optional.

```sh
bin/install
bin/activate
boocode open
```

Upgrading from P3 Code, Tasto, pBrainCode or OmarchyCode? Run the same installer. `boocode`, `p3code`, `tasto`,
`pbraincode` and `omarchycode` share your sessions, providers, settings and
drafts. Existing shortcuts, pairing links and repository URLs keep working.

The installer uses the current user's home. Activation binds
**Super+Ctrl+Shift+A**, puts a usage button next to Agents and routes the
crash watcher's diagnosis action to a draft. It never sends a crash report.
The original picker remains available through `omarchy-agent --pick`.
Run `bin/activate undo` to remove the integration changes this installation
made. It keeps existing settings, later edits to the watcher and unrelated
shortcuts. Activation checks the Hyprland configuration after reloading
and restores the previous settings if a reload fails. The program, theme
hook and workspace remain installed. See [crash review](docs/crashes.md)
and [browser setup](docs/browser-check.md).

[System](desktop/system.png) follows the Omarchy palette, including the logo and primary
actions. The terminal refreshes its palette with Ctrl+R. On a machine without
an Omarchy palette, System uses the dark fallback. **Pure black** is the default for a new workspace. It uses a black canvas,
white text and a pink Send button. Existing choices stay in place. Preferences
are under Ctrl+Comma or `boocode settings black`. The launcher's accent
follows Omarchy. The [Boo mark](assets/boo.svg) appears on the desktop,
phone and browser extension. The [symbolic icon](assets/icon-symbolic.svg)
follows the Omarchy theme. **Appearance** lets you adjust
conversation weight, contrast, panel animations, text size and width.

## Bring your conversations over

Choose **Import projects and history** on the welcome screen or in
**Settings > General**. Review the detected T3 Code, Codex, Claude Code
and OpenCode sources, then choose **Import selected**. Sign in to each
provider separately. The native importers copy text and leave credential
files and tool output behind. T3 imports include compatible preferences.
New conversations keep the last compatible model reported by the source
and Codex reasoning effort when available. Repeat imports keep your
BooCode edits. For OpenCode, check existing connections or copy the
login command, finish in your terminal and check again.

The folder with two lines beside **Projects** opens [Organize threads](desktop/organize.png).
It creates a separate thread with an unsent [`$organize-threads` draft](skills/organize-threads/SKILL.md).
Edit the request below the skill name and choose a provider, model and
effort in the composer. Closing the app or switching threads keeps the draft.
Removing the leading skill name turns it into an ordinary message.

When you press **Send**, the selected provider receives your request and
batches of up to 32 idle conversations across projects. Each entry includes
numeric project and thread IDs, the title, folder and up to 100 characters
from the first user message. The organizer skips empty threads, active turns
and past organization results.

Choose [**Review changes**](desktop/organize-review.png) in the reply.
Compare the current name with the proposed folder and title. All suggestions
start selected. Click a row to skip it or a project heading to toggle that
project across all pages. **Apply changes** updates only the selection.
Open the reply again to review remaining suggestions. **Undo last sort**
restores the last batch. Checkouts and files stay in place.

**Options** in the draft also offers **Undo last sort**, **Use rules** for
offline sorting and **Ask local agent** for the model on port 8082.

The pencil beside a project changes its name or switches to an existing
local checkout. It keeps the old files and Git remotes intact.

In conversation history, **Fork now** copies the saved transcript while
the agent keeps working. **Merge with** creates a third thread containing
both saved transcripts. Both threads must use the same project and working
folder. Unsaved output continues in the original pane.

The composer opens Actions, the prompt catalog and model scores in place.
Type an exclamation mark in an empty draft to find an Action. The sidebar
opens the full Actions or prompts page. Open **Pull requests** in the title
bar to review a branch. Drag the sidebar edge, split dividers or inspector
edge to resize them. Double-click a divider to reset it.

## Sending and changing providers

Choose the plus beside **Projects** to start a new Git repository on
`master`, open a folder or clone an HTTPS Git URL. New repositories need
a fresh destination inside an existing parent folder.

Desktop, terminal and [iPhone](docs/phone-composer.md) sends wait three
seconds. Press **Escape** or choose **Undo send** to keep the prompt local.
Choose **Send now** to skip the wait. In the terminal, press Enter again to
send immediately. Typing cancels the terminal countdown. Switching apps
cancels it on the phone. Local `/brain` and `/github` commands run immediately
on the computer.

If the provider configuration changes, someone edits the conversation or
another device sends a message during those three seconds, the desktop and
terminal keep your [draft on this computer](docs/first-send-restored.png).
Review the thread and account, then send again. **Send now** skips the
timer and still checks the destination.

On desktop and in the terminal, press **Enter** during a reply to queue
up to eight follow-ups per thread. **Escape** takes a follow-up back
without stopping the reply. The desktop takes back the newest message.
In the terminal, select one with **Up/Down**, move it with **Ctrl+Up/Down**
and pause or resume with **Ctrl+G**. Each follow-up gets its own three
seconds to undo. If you already started another draft, Undo keeps it
separate and pauses the queue.

If the desktop or terminal exits during the countdown, reopen it to recover
the message. A first send comes back as a draft. A queued follow-up stays
paused. Neither restarts its timer. If the client cannot save your message,
it cancels the send and keeps the draft in the open window.

To change the text without replacing your draft, click the pencil beside
the queued message or press **Ctrl+O** on the selected terminal entry.
Saving keeps its files and place in line. **Escape** cancels your edit.
Either way, resume the queue when you're ready.

On iPhone, pair with a **Control from phone** QR code to recover
drafts after a restart. If the app closes during the countdown, scan a
fresh code for the same workspace. The draft returns without sending.
If someone else replied, tap **Refresh** and review the conversation
before sending again.

Type while the agent replies and tap **Queue**. Tap **Undo**
to recover the newest message. Tap the count to reorder or edit any
follow-up, then return to the chat and tap **Resume**. With QR pairing,
the phone restores paused follow-ups when you pair with that workspace
again after restarting. Disconnecting discards them.

If another device sent first, refresh the chat. **Send draft** sends
only the message in your editor. Tap **Review**, then **Take back** to
choose a paused follow-up and see its files before sending it.
[See the phone steps](docs/phone-composer.md#when-another-device-sends-first).

Queues stay in the client that created them. Stopping the reply, a failed
turn or a restart pauses them. If another client sends a turn or the
provider, model or working folders change, the queue pauses for review.
Edits and undo in the conversation also pause it. Withdraw the prompt
and check the latest conversation before resending.

When the queue is empty, **Escape** stops the running turn only if the
composer is empty too. Pressing it again after you take a message back
leaves the original reply running. To stop with a draft open, use **Stop**
on desktop or **Ctrl+C** in the terminal.

**Rewind** opens a branch just before the prompt. It preserves the original
and sends no corrective message. It cannot recall data from a provider or
undo changes to files or services.

Use **Save prompt for later** beside the composer to keep text with the
project. Open the prompt catalog to insert it. See the [phone and sync
guide](remote/README.md#save-a-project-draft-for-later) for sharing.

To change providers after a conversation starts, open the model list,
select another account and choose **Hand off**. The composer keeps your
draft. The new branch shows T3 Code's **Context handoff pending** row
with the two models. Choosing again before you send moves it, and
**Return to** the first provider removes it. The next send includes
recent transcript text, and the row then names every model that text
came from. Hover or focus its label to see what the send shared. A failed
send turns the row red. No provider session moves between accounts. The
original remains available in conversation history.

## Desktop updates

Use **Settings > Support & updates** to check for a newer release. The
desktop also checks at startup. After approval it downloads a matching
Linux x86_64 or macOS arm64 package, checks the immutable release asset
with GitHub CLI and runs the installer. Reopen BooCode after an upgrade.
This requires access to ParkerrDev/pBrainCode and a published, immutable
versioned release. The source installer works independently.

## Work in panes

Use Cmd on macOS in place of Ctrl for desktop shortcuts. Press F1 for help.
Click a pane or choose its number to focus it. On normal exit, each desktop
window and terminal saves its layout, focus, scroll positions and unsent
drafts in a private local file. The first window of each kind shares thread
order. Restoring unsent drafts takes priority over that order.

While you type, BooCode saves after a 400 ms pause or every two seconds
during continuous typing. A crash can lose edits since the last save.
If storage fails, keep the window open. BooCode retries after five seconds.
When you type another draft during Undo, a restart leaves the earlier
message paused and keeps the new one in the editor. Use **Save prompt
for later** on the desktop to add a project draft for your next sync.

| Action | Desktop | Terminal |
| --- | --- | --- |
| Start a new pane | Ctrl+T or Split | Ctrl+N or Ctrl+B then % |
| Focus a pane | Ctrl+1 to Ctrl+4 | Tab or Ctrl+B then 1 to 4 |
| Maximize or restore | Ctrl+M | Ctrl+Z |
| Resize a split | Drag a divider, Ctrl+[ or Ctrl+] for columns, Ctrl+- or Ctrl+= for rows | Ctrl+B then arrow keys |
| Reset split sizes | Ctrl+0 | Ctrl+B then 0 |
| Delegate to another provider | Ctrl+D | Ctrl+D |
| Inspect usage windows and resets | Open the provider menu | Ctrl+L |
| Review and restore a file | Project changes or Conversation history, then File history | Ctrl+K, then File history |
| Search projects, threads and messages | Ctrl+Shift+F or Search in the sidebar | `boocode find TEXT` in a shell |
| Copy a thread's reference | Ctrl+Shift+C, or the thread's menu | Ctrl+K, Open a conversation, then Ctrl+R |
| Read older or newer messages | Older, Newer, Latest | Ctrl+B then Page Up or Page Down, End for latest |
| Reuse a prompt | Ctrl+K | Ctrl+P, then type to filter |
| Edit a message | Pencil, then Ctrl+Enter | Ctrl+E, choose a message, then Enter |
| Review Git changes | Ctrl+G | `boocode changes PROJECT` in a shell |
| Close the pane | Ctrl+W | Ctrl+W |
| Refresh | Ctrl+R | Ctrl+R |
| Exit and stop local jobs | Ctrl+Q | Ctrl+Q |

Run `boocode tui` or pass up to four thread IDs. **Ctrl+T** attaches a
copy of a file by path. Relative paths start at the thread's working
folder or the first project folder. **Ctrl+U** clears the current draft
and its attachments. Ctrl+C stops the focused terminal agent or clears
an idle draft when the queue is empty. Ctrl+K opens commands for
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

Use `boocode folder THREAD /absolute/path` to set a folder from the CLI,
`boocode folder THREAD` to inspect it or `boocode folder THREAD --all`
to reset it. Pass the path after `changes PROJECT` or `worktree PROJECT BRANCH`
to target that repository directly.

If a drive disconnects, reconnect it before starting another turn. BooCode
checks the device and directory numbers so it can reject an empty mount point
or a different checkout at the same path. If those numbers changed, inspect
the contents first. Stop the project's agents, then run
`boocode reconnect PROJECT /absolute/path` to accept the new directory
for that project. Older and imported projects record each folder on first use.

Each sent prompt and each revision of a user message enters the searchable
catalog. Identical text moves to the front. Use the pencil on either side
of a conversation to edit, then Ctrl+Enter to save. Undo restores the
previous text. Editing never runs a tool. The next turn can include up
to 32 recent messages, 32,768 characters per message and 96 KiB of
formatted history overall. Reuse an older prompt to bring it back into
context. In the terminal, press Ctrl+E and type to filter. Page Down and
Page Up move through older and newer matches. Home returns to the latest
matches. For large replies, `boocode edit MESSAGE -` reads up to 2 MiB
from stdin. User prompts and their revisions stay within 128 KiB.
Ctrl+U there undoes a revision. Inside the editor it clears the text.
Enter saves the change. Esc cancels.

On desktop, the [short lines beside the conversation](desktop/turns.png)
mark each turn once you’ve sent two prompts. Brighter lines show where
you are. Hover or drag to preview a prompt and its last reply. Click or
release to jump there. In a narrow pane, move to the middle of its left
edge to reveal the lines. With the strip focused, use Up, Down, Home or
End, then Enter or Space. **Scroll to end** returns to the live reply.

Press **Ctrl+F** (**Command+F** on Mac) or click the magnifier above
the conversation to [find text in the active pane](desktop/find.png).
Press Enter for the next match or Shift+Enter for the previous one.
Search wraps around and opens older pages as needed. Escape returns to
your draft. A plus sign after the count means the search reached a limit.
Use a longer phrase to narrow the results. For workspace search use
**Ctrl+Shift+F** or **Command+Shift+F**.

Hover over a saved message and choose **Fork from this prompt** or
**Fork from this response** to branch there, even during a later turn.
**Quote this response** puts an editable excerpt of up to 600 characters
above your existing draft. Neither action sends a prompt.

For a precise excerpt, select text in a saved reply or
[while a reply is arriving](desktop/live-selection.png). Choose
[**Cite**](desktop/cite.png) or **Ask in side chat**. The side pane starts
with just the quote. Use the pencil to add a comment, select a quote to
jump back to its source or remove it with the close button. A
[quoted draft](desktop/quote.png) can hold up to 16 excerpts. The provider
receives the quoted text and comments as Markdown. Source links stay local.
If the agent revises the passage before finishing, BooCode looks for a
unique match in that same reply. If it cannot find one, or you stopped
the turn, the quote stays in your draft.

Click the [tool count](desktop/tool-activity.png) next to the elapsed time to
see the latest 64 calls. When the provider reports a start, the current
operation appears even with the list closed. Open the list to follow
each call through completion, failure, denial or interruption. It stays
open when the reply arrives. A failed call stays visible even if a retry
succeeds.

The built-in Codex, Claude Code, OpenCode and pBrainShell profiles show
the details each client supplies, such as the filename, exit code or elapsed
time. Older history may only have a tool name and outcome. Activity stays
separate from the reply so you can search and cite the answer on its own.

Tab moves into the selection menu. For a shortcut, turn on **Cite selection**
in **Settings > Keyboard**. Then select text and press **Ctrl+Shift+E** or
**Command+Shift+E** on Mac.

### Reference a thread

Right-click a thread in the sidebar, or choose its **Thread actions** button,
for **Copy reference** and **Copy link**. Copy reference copies the thread's
most recently linked pull request, or the thread's link when it has none.
Ctrl+Shift+C copies the open thread's reference. Copy link always copies the
link, which looks like `p3code://thread/WORKSPACE/ID` and opens only in the
workspace that made it. Paste a link into the composer and it becomes a chip
with the thread's title: click it to open the thread, or press Backspace to
remove it. The sent prompt carries the chip as a Markdown link with that
title, and a saved draft keeps it.

In the terminal, press Ctrl+K and choose **Open a conversation**. Select a
thread and press Ctrl+R for its reference or Ctrl+L for its link. The
terminal copies with OSC 52, so it needs a terminal that allows clipboard
writes. A link pasted into a terminal draft becomes a Markdown link with
the thread's title. `boocode open LINK` and `boocode tui LINK` open the thread
a link names.

### Listen to replies

Reading is off by default. Choose a local voice in
[**Settings > Voice**](desktop/voice.png) and use **Preview** to try it.
Hover over a saved reply and select the speaker, or select text and choose
[**Read from here**](desktop/read-here.png). The [player](desktop/read-aloud.png)
above the draft lets you pause, move between passages, change speed,
return to the highlighted passage or stop. Voice settings control whether
to skip code blocks and keep playing when you switch threads.

On Mac, use the system voices. On Linux, use eSpeak NG or a local Piper
installation with PipeWire or ALSA. BooCode checks
`~/.local/share/omarchycode/speech` and `~/.local/share/openair-home`
for Piper in `venv/bin/python` and paired `.onnx` and `.onnx.json` files
in `voices/`. The choice stays on the device. To generate test audio at
each speed without playing it, use `boocode-desktop --check-voice` on Linux
or `~/Applications/BooCode.app/Contents/MacOS/omarchycode-desktop --check-voice`
on Mac.

### Browse history

Choose **Older**, **Newer** or **Latest** to move through a long thread on
desktop or iPhone. The desktop reads up to 128 messages per pane at a time
and saves the open page on quit. A new send returns to the live conversation.

Open **Earlier versions** in the desktop or phone editor, or press Ctrl+R in
the terminal editor. Use Left and Right in the terminal to browse versions
and Up and Down to scroll. Esc returns to the draft. Viewing an older
version leaves both the draft and the saved text intact.
Use `boocode revisions MESSAGE`
to inspect older versions. Page backwards with `boocode messages THREAD BEFORE`,
where BEFORE is the oldest message ID displayed.

## GitHub

Press **Ctrl+J** or **Cmd+J** on Mac to browse issues and pull requests.
Choose **Search & views** to save a repository search or filter for requests
awaiting your review. In the terminal, use `/github views` to find the same
saved searches. From **Linked items**, choose **Watch** on a pull request
to send [review and check updates](docs/github.md#watch-a-pull-request)
to that thread. See [GitHub in BooCode](docs/github.md) for worktrees, review,
publishing, thread links and command examples.

## GitHub Actions alerts

Use `boocode status` to find the local project and thread IDs. With
`gh` on PATH and read access to Actions on github.com, subscribe a project
to a repository. For example, to watch this repository in project 1, run

```sh
boocode alerts enable 1 ParkerrDev/pBrainCode
boocode alerts check
boocode alerts list 1
```

The desktop, TUI, running CLI turns and gateway poll enabled repositories
about once a minute. Use `boocode alerts watch` to keep polling in a
terminal while those clients are closed. Use `alerts disable 1 ParkerrDev/pBrainCode`
to pause. Subscriptions start at first enablement and belong to one local
project per repository. A failed poll retries after 30 seconds, backing off
to 15 minutes. The list shows poll failures and the latest 100 events.

On Linux, `bin/install` also installs an optional user service. To watch
while signed in even when BooCode is closed, run

```sh
systemctl --user daemon-reload
systemctl --user enable --now pbraincode-alerts.service
```

Stop the background watcher with
`systemctl --user disable --now pbraincode-alerts.service`.
Open clients continue to poll subscribed projects.

For direct pushes, BooCode tags the local Git reflog of agents it
launches in subscribed projects. It checks the checkout and GitHub origin
and looks for an exact commit among the latest 512 HEAD reflog entries.
If the provider clears the tag, the commit came from outside the app,
or a PR should follow a specific thread, link it explicitly. For example,
use either command for thread 7 in the relevant checkout.

```sh
boocode alerts link 7 ParkerrDev/pBrainCode "$(git rev-parse HEAD)"
boocode alerts link 7 ParkerrDev/pBrainCode pr:17
```

An exact commit takes priority. Otherwise the PRs reported by GitHub must
point to a single owner. Unmatched and ambiguous failures appear under
**Project changes** (Ctrl+G) and in `alerts list`. Linking later can route a
pending notice. The app never guesses from a branch name.

BooCode recognizes [PRs created by Codex, Claude Code and OpenCode](docs/github.md#linked-items)
and links them after a read-only check. In subscribed projects, a running
Codex turn can receive an alert through `turn/steer`. Claude Code can
receive one after a tool batch, before the next model request. Neither
path starts another turn. Idle threads, OpenCode and turns without a
delivery opportunity receive pending notices with the next prompt.
Failed launches keep the notices queued. The alert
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

## Providers and tools

```sh
boocode help
boocode usage
boocode models
boocode tool list
```

Under **Settings > Accounts**, choose **Link T3 Codex accounts** to
reuse local account folders. Each account gets its own picker entry and
quota readings. The CLI equivalents are `boocode import-codex` and
`boocode refresh-usage "Account name"`. Link accounts before importing
history to associate T3 model selections with the correct local profiles.

For a new account, open **Add provider**, choose Codex or Claude, and
select **Create and sign in**. Each gets a private local folder. Use
the provider’s browser sign-in or device code where supported.
Templates fill in CLI arguments for OpenCode, Grok, Antigravity, Pi
and Hermes. Install and authenticate each CLI separately.

The stock Grok profile uses the stdio agent for conversation turns.
A tool request can be approved once or declined. A disconnected stream,
an early stop or a missing reply marks the run as failed. Custom Grok
arguments keep their own transport and permission choices.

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

For a CLI smoke test, use `boocode provider Echo cat`. The first selected folder is the working
directory. Selected roots are available as JSON in `OMARCHYCODE_ROOTS`. Codex
and Claude also receive the additional directories as arguments.

Add a separately authenticated profile with
`boocode account Work Codex /absolute/path/to/config`. Use an existing
directory. Account directories are supported for Codex, Claude and Grok.
They separate CLI configuration. They share the operating system user,
network and machine identity. Provider commands run with your permissions.
Keep secrets in the provider's own credential manager.

`boocode disable NAME` hides a profile and prevents new runs.
`boocode enable NAME` restores it. The bar shows the highest reported
usage among enabled profiles. Click for individual windows and free reset
credits, or right-click to launch. Linked Codex accounts refresh their own limits through the local CLI
every five minutes while the desktop is open. Other profiles can use
Omarchy's usage collector. A profile may specify its own absolute `usage_file` in
`providers.json`. The panel shows usage and remaining allowance for
each reported window. An expired window or credit disappears until the
next reading. A reading expires after an hour. Offline, stale and missing
readings have distinct labels. A zero is shown only when reported.

The BooCode panel uses Omarchy’s Agents layout. Its heading counts today’s
tokens from dated local readings, counting each source account once. Hover
a meter for exact percentages and model allowances. The terminal icon
opens a fresh draft with that profile. The plus button opens provider
settings. Refresh checks supported Omarchy collectors on demand. Use Tab
and Shift+Tab to move between controls and Return to activate one.

The circular arrow beside Codex checks the signed-in account for a free
reset. Review the account, balance and expiry when available, then choose
**Reset usage** to use one credit. Cancel is selected initially. Press
Right then Return to confirm by keyboard. BooCode asks Codex to reset its
eligible limits. This leaves token history intact. Other providers show
their reported reset times. BooCode cannot redeem credits for them.

When Omarchy collects several subscriptions in one file, run
`boocode usage-accounts Codex` to see the available local IDs. Enter
the matching ID in **Settings** under **Provider accounts**, or supply
it when creating an account. For example, if the usage record contains
an ID named `work`, use
`boocode account Office Codex /absolute/path/to/config work`.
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

### Usage statistics

**Settings > Usage** follows T3 Code's Usage page. **Limits** shows the
quota windows and reset credits described above. **Cost** and **Tokens**
count what BooCode's replies used in the past 24 hours or the last 7, 30
or 90 days, by this computer's local hour or day. The page gives the total
and each provider's share, a daily or hourly chart, totals for processed,
cached and uncached input, output and cache savings, the tokens by type
and a breakdown by model or period. Hover the chart to see which providers
were active in that hour or day. Open a model to see its own chart, cost per
million tokens, cache hit rate and tokens by type. If the model has no
reported cost, its chart shows processed tokens.

Choose **Day** or **Hour** on either tab to see cost and tokens together.
Each row lists the providers that contributed to its total. **Partial**
means the total includes only the reports with a known price. A gap in a
cost line means the provider reported usage without a price. The page
reads the store again each time it opens and when you press refresh.

On the Usage page, press C for Cost, T for Tokens or L for Limits.
On Cost or Tokens, Ctrl+Shift+1 through 4 select 24 hours, 7 days, 30 days
or 90 days. Use Command instead of Ctrl on Mac. Each window saves its tab
and period with the desktop session. Reports are read again on demand.

Every number is one a provider reported when its reply finished. Codex,
Claude Code and OpenCode report tokens with their bundled arguments.
Claude Code and OpenCode also report cost, and OpenCode's zero cost counts
as unknown, as in T3. Codex reports no cost, so its replies read
**Unpriced**. Grok, Antigravity, Brainshell, custom commands and edited
arguments report no turn totals, so those replies count as not reported
and the info icon beside the total says how many.
Cache savings reads **Not reported** because T3 estimates it from its own
price list and BooCode keeps none. T3 also reads each provider's own
transcripts, while BooCode counts only the replies it ran, so imported
history and replies from older versions are not included. The totals also
give the average first request on each harness's own launch and on the
lean launch.

### Compare and choose models

Open **Model scores** to browse the top 50 measured variants. Choose a
metric to rank by Intelligence Index, FrontierCode 2.0, Terminal-Bench 4.1,
output speed, time to first answer, input price or output price. Select a
row, choose **Compare with…**, then pick another row. Each pair of bars
shares a scale, with the larger value filling the width. Shorter bars mean
less waiting or lower prices on the timing and cost charts. **Copy results**
includes source links and the retrieval time. The expand button opens the
[public leaderboard](https://artificialanalysis.ai/leaderboards/models)
in your browser.

The switch at the top of **Model scores** also reads
[Slopalytics](https://slopalytics.com/) and
[Hugging Face](https://huggingface.co/inference/models). Slopalytics adds
tokens, time and total cost for each Intelligence Index run and each
model's share of T3 Code turns. Hugging Face adds provider prices, speed,
first token and context for open models, with the GPQA Diamond, HLE and
SWE-bench Verified results their model cards report. Filter as you type,
rank by any column and click a model for all of its numbers. **Compare
with…** shows a second model below each number, the better one in green.
Every number names its source and date, and one a source leaves out reads
**not reported**. See [model sources](docs/model-rankings.md#model-sources).

The picker shows the published Intelligence Index next to each measured
effort. A model without a known default shows its highest measured score
in the model list. Hover for the effort and source. Missing or ambiguous
measurements stay blank or show `n/a`. In [Plans](docs/model-rankings.md),
**Intelligence** compares each account's best measured model and effort.
**T3 usage** shows the estimated API cost in the saved report. Select
**Net value > Set fee** and enter your monthly price after credits to
subtract the prorated cost of your plan. Shared or incomplete reports
stay unranked. Plans checks for a newer report every five minutes while open.

The suggested slider uses the highest index at each effort across eligible
accounts. It skips known exhausted or signed-out accounts and breaks ties
by remaining quota. With fewer than two measured stops it uses the
provider catalog. **Edit presets** keeps your own choices until you reset
them. New scores refresh the open slider until you grab the thumb.
Drag to preview the model and effort in the composer. Release to select,
or press Escape to keep your original choice. If an automatic suggestion
loses its place during the drag, the picker asks you to choose again.
Use Left or Up for the previous stop and Right or Down for the next.
Picking a stop keeps the draft in place and sends nothing.

Selecting a matching result fills in the provider model ID and offers its
effort. If the deployment has a different ID, enter it and choose **Save
and apply** to remember that mapping for this account. Check the deployment's
own effort settings in that case. To use the profile default, clear the ID
with no variant selected and choose **Apply**. Choosing a model sends no turn.

Live data requires `artificial-analysis-mcp` on PATH. The desktop fetches
the public index in the background without sending account names or model
IDs. It reuses measurements for six hours. The picker and `boocode models QUERY`
share a cache of 32 results. Saved results retain their timestamps when
the source goes offline or asks clients to wait. A retry delay applies
across restarts. See the [bundled skill](skills/artificial-analysis/SKILL.md)
for additional queries.

Codex, Claude, Grok, Pi, Hermes and Antigravity accept model IDs. OpenCode and Brainshell
use `provider/model`. In **Advanced**, open **OpenCode**, choose a model
and pick a **Variant**. The list comes from the installed OpenCode client.
Use **Refresh** after changing a connection. **Edit presets** also shows
saved choices for that connection and model. **Provider default** clears
the variant. If the installed version only lists model names, enter
`provider/model#variant` in **Advanced**. To inspect, set or clear an override from the shell,
use `boocode model THREAD`, `boocode model THREAD ID` or `boocode model THREAD -`.

An agent started here can run `boocode delegate here NAME TEXT` from
its shell. It receives the child reply on stdout. Use a thread ID in
place of `here` outside an agent. A dash in place of TEXT reads stdin.
Use `boocode project NAME FOLDER...` to create a multi-folder project.

## Shell permissions and project knowledge

The Brainshell profile checks `bs --help` before negotiating protocol v1.
An older shell keeps its original command. Once a task has started it is
never retried on the other transport. A completed session resumes only in
the same thread, configuration and folders. Editing history invalidates it.
Use `boocode shell-usage THREAD` for the last recorded token counts.

When a tool asks permission, read the request and choose **Deny** or
**Allow once** in that pane. In the terminal press Alt+N or Alt+Y.
An oversized request needs full review in the CLI. Read
`boocode permission THREAD` and use `boocode deny THREAD TICKET`
or `boocode approve THREAD TICKET`. Every ticket expires on use,
stop or timeout. The OpenAir stop grant cannot approve a tool.

Type `/brain help` in either composer. Commands run in the selected folder
or the first root of the project. Add `--consent` for each operation.
Use `/brain history --consent` to review revisions. A failed request stays
in the pane and never triggers an automatic provider retry.

For a file count, you can teach directly from a reply. Ask **How many
lines are in a.txt?** and open the lightning icon after the agent returns
a number. **Learn once** verifies that answer. **Learn until ready** also
checks up to eight later counts of the same kind in this conversation.
Try **How many lines does b.txt have?** with the same provider and folder.
Use **Stop learning** in Actions to end the checks. Run is always separate.

In either composer, type `/brain teach status --consent`. It gives the
exact command for the answer on screen. See [learning from a reply](docs/action-language.md#teach-a-count)
for the shell commands and limits.

For a reproducible example, choose a non-Brainshell profile that answers
file counts with decimal numbers. Replace 7 with the thread ID. Use
different project files with known contents.

```sh
boocode send 7 'count lines in a.txt'
boocode brain observe 7 lines a.txt --consent
boocode send 7 'count lines in b.txt'
boocode brain observe 7 lines b.txt --consent
boocode brain explain 7 'count lines in c.txt' --consent
boocode brain run 7 'count lines in c.txt' --consent
```

The host verifies the latest unedited pair before sharing the provider name,
typed count step, relative path, request and decimal answer. Learn line,
word and byte counts, totals across two files, or lines containing a literal
word. Type **How many words are in release.md?** in an idle desktop pane.
Choose **Review Action** to check the file and **Run locally** to count it.
Enter still sends the question to your agent. In either computer composer,
use `/brain suggest How many words are in release.md? --consent` to preview
a single match, or `/brain menu release.md --consent` for all learned counts
and `/brain pick MENU 1 --consent` with the returned menu ID. Choose zero
to skip. Each [Action menu](docs/action-language.md) works once and expires
after five minutes. Teaching requires consent. A successful run enters the
reusable prompt catalog.
`boocode brain undo 7 REVISION --consent` reverts a learned record.
It cannot reverse an external tool's effects.

Use `boocode brain share 7 count-lines REVISION CHANNEL DEVICE --consent`
to send one revision through the installed OpenAir file sender to a paired
device. For a private transport of your choice, replace `share` with
`export`, omit DEVICE and protect the JSON output. Select the same channel
and a local thread on the other device.

```sh
boocode brain import 12 CHANNEL --consent < received.json
boocode brain inspect 12 REVISION --consent
```

Imports are staged. Recheck actions with two fresh local examples. Review
non-executable knowledge before `boocode brain verify 12 REVISION --consent`.
Conflicts preserve the receiver's record. Find skills with
`boocode brain skills 12 --consent` and notes with
`boocode brain memory 12 --consent`. The app runs the bundled
`pbraincode-engine` beside its executable. The installer adds a `pbrain`
command if that name is free. Unpackaged builds can find it on PATH.
Its records are separate from normal settings sync.

To measure an active count action, use
`boocode brain optimize 7 REVISION --consent`. Check the returned timing
and promotion decision. Use `boocode brain feedback 7 cancelled --consent`
to record a cancelled attempt. A feedback record never triggers a retry.
The host forwards `PBRAIN_RECORD`, `PBRAIN_LEARN`, `BS_RECORD` and
`BS_LEARN`. Setting any of them to `off` prevents new observations,
imports, verification, learning, optimization and feedback through the host.

## Devices

- **Mac**. On Apple Silicon, run `bin/mac-build` with Xcode, ImageMagick,
  Python 3 and the ARM64 Rust target. The application is under
  `target/aarch64-apple-darwin/release`. The CLI lives inside
  `Tasto.app/Contents/MacOS`. The package is not notarized.
  See [Apple installation](docs/apple.md) for signing, upgrade checks and
  deployment from strixy.
- **iPhone**. [Build and connect](remote/README.md) through a private HTTPS
  route to the computer running the agents. The gateway defaults to read-only.
  The host supplies its colors on refresh. Device builds need Apple signing.
- **Browser**. Run `boocode tool browser install brave` on each machine.
  Replace brave with chrome or chromium as needed. Use **Load unpacked** on
  the browser's extensions page and select the printed folder. Sharing is
  scoped to one tab. A link click requires approval in the extension.
  The [Chromium test](docs/browser-check.md) covers grants and revocation.
- **Sync**. [Set up skills and MCP](integrations/README.md) with a trusted
  hub. [Two-way sync](remote/README.md) exchanges theme, preferred provider and
  saved prompts and project drafts on demand. The host grants sync separately from agent control.
  Account homes and provider commands stay on the device.
- **OpenAir**. Import the [plugin](openair/adapter/SKILL.md) from
  `~/.local/share/omarchycode/openair` on Linux or from
  `Contents/share/omarchycode/openair` in the Mac app. OpenAir handles
  host approval. To prepare a single launch in thread 7, review the prompt
  on the host and run `boocode openair-ready 7 30 < prompt.txt`. Leave the
  command running. In OpenAir, choose **launch** and enter the thread
  number and one-time code printed on the host. The example gives the
  caller 30 seconds. Closing the waiting process cancels the offer. The
  default and maximum window is 120 seconds. The prompt stays on the host
  until delivery to its selected provider. Only the local command prints
  the reply.

  Check **inspect** if confirmation was lost. A new launch requires a
  new code. A changed provider, conversation edit or intervening turn
  requires a fresh review. Use `boocode inspect THREAD` to find the live ID.
  Use `boocode openair-stop THREAD TURN allow` to let OpenAir cancel that
  turn. Replace `allow` with `deny` to revoke. The plugin can count threads
  and check status without receiving the transcript or account name.

## Migration and scope

The workspace stays in `~/.local/share/omarchycode`. Set `TASTO_HOME` for a
separate workspace. If unset, BooCode checks `PBRAINCODE_HOME` and then
`OMARCHYCODE_HOME`. History, revisions and prompts are local plaintext.
Use a private directory and avoid entering credentials in prompts.

```sh
boocode import-t3 "$HOME/.t3/userdata/statev2.sqlite"
```

Import reads active T3 v2 projects, threads, completed messages and file
references. It retains worktree paths, including missing directories. A
missing checkout must be restored before running its agent. Repeat imports
preserve locally edited messages. Review imported projects before sending.
To copy local files and activity summaries as well, use archive mode.

```sh
boocode import-t3 "$HOME/.t3/userdata/statev2.sqlite" --archive
boocode activity THREAD
boocode attachments MESSAGE
boocode export-file ID NEW_PATH
```

Files are stored inside the private database in plaintext. The archive
accepts regular files up to 64 MiB from the adjacent attachments directory.
Check the unavailable count for missing files. A failed import rolls back
as one transaction. Export never overwrites an existing file. Activity
summaries are historical.

Every import also records unfinished T3 work, and none of it runs here.
Queued and running turns, requests waiting for an answer, side effects in
flight, goals, background tasks and planned continuations after a usage
limit arrive as **paused** records. A later import marks each one with
T3's final status once T3 finishes it. Provider sessions arrive as
references you can resume in the provider's own CLI. Scheduled tasks keep
their title, prompt and timing but stay paused, and webhook tokens stay in
T3. Settings and thread or project fields without a BooCode equivalent are
kept as data and counted.

```sh
boocode t3-work THREAD           # plans, agents, sessions and paused work
boocode t3-schedules [PROJECT]
boocode t3-unsupported           # what still needs T3, by settings key or field
boocode t3-state thread|project ID
```

[What still requires T3](docs/decisions.md#what-still-requires-t3) lists
each remaining dependency and why. Ctrl+G offers **Open in T3** for the
current project, and `boocode t3` passes arguments to an installed T3 CLI.
The two applications keep separate histories.

This is an early replacement. Full T3 feature parity, automatic network
pairing, integrated terminal emulation, native PR workflows, background
scheduling and rich provider event streams remain unfinished. The
[integration inventory](integrations/DECISIONS.md) records what is bundled
and which existing services still need to stay installed.

## Small Rust builds on Omarchy

Run `bin/build-quiet` to build the Rust CLI, Rune desktop and remote gateway.
The binaries go in `target/quiet/debug`. This leaves the installed version and
other build directories alone. The first build compiles dependencies. Later
builds reuse them. A changed crate recompiles in full because this profile
disables incremental compilation and strips debug symbols.

The command uses one Cargo job, idle CPU and disk scheduling and a systemd
user scope limited to half a logical CPU, a 5 GiB memory pressure threshold,
a 6 GiB ceiling and no swap. Use `bin/build-quiet usage-test` for desktop
statistics or `bin/build-quiet provider-test` for provider sessions with
local test accounts. Both reuse the same cache. A cold build takes longer.
For a quick local check
after changing the interface, run the two commands below.

```sh
target/quiet/debug/omarchycode-desktop --check-ui
python3 -B tests/terminal.py target/quiet/debug/omarchycode --paint-only
```

For the Apple Silicon package, see [Mac installation](docs/apple.md).

## Verify

Use `bin/check-actions ~/.local/bin/boocode` on Linux with Bubblewrap,
Codex and zstd under /usr. It exercises real steering against a loopback
model, automatic polling, commit and PR ownership, retries and idle delivery.
Run `bin/check-tool-streams ~/.local/bin/boocode` with Claude Code and
OpenCode installed under /usr to check PR ownership, failure delivery,
Claude cancellation and the no-tool path with isolated local models.

`bin/check-knowledge ~/.local/bin/boocode` exercises installed pbrain
with temporary project data.

Run `bin/test` with the build dependencies, ShellCheck, jq, Lua, Bend,
desktop-file-utils and Node 22+. It runs strict Clippy, Rust tests, an
isolated terminal session, the integration checks and the Bend laws.
It runs inside `bin/guard` at lower CPU priority. On Linux the guard
inherits an existing memory limit. Otherwise, with a systemd user session,
it requests a 13 GiB ceiling with no swap.
Guarded commands take turns, one at a time by default (`P3_GUARD_SLOTS=N`
allows N, 0 turns the queue off). Cargo starts every compiler through
`bin/rustc-slot`, so at most six compile at once on the whole machine,
however many checkouts and agents build, and each waits until 3 GB of
memory are free.
`bin/test --rust-on mac` sends the Rust half (format, Clippy, Rust tests,
the desktop UI check) to another machine through `bin/offload` and runs
the Linux checks here at the same time.
The [proof notes](proofs/README.md) map each abstract law to Rust regression
tests and describe what the models leave out.
On Linux with Bubblewrap, zstd and an installed Codex CLI under /usr, run
`bin/check-agents target/release/omarchycode` to exercise four independent
CLI processes in a network namespace against a local Responses test server.
Append `--desktop` to drive the same four agents through Rune. Brainshell tool results appear live in
the pane and on the CLI's standard error stream. Conversation history and subsequent
turns use the answer text without the timing footer. Run
`boocode activity THREAD` to inspect the saved tool names and outcomes.
See [measurements](docs/startup.md) for the terminal startup procedure.
