<a id="p3-code"></a>
<a id="pbraincode"></a>
<a id="omarchycode"></a>

# BooCode

Run up to four coding sessions side by side.

[Visit BooCode](https://boocode.netlify.app/)

<p align="center">
  <a href="https://boocode.netlify.app/">
    <img src="https://api.microlink.io?url=https://boocode.netlify.app/&amp;screenshot=true&amp;fullpage=true&amp;crop=center&amp;embed=screenshot.url" alt="BooCode" width="100%">
  </a>
</p>

![BooCode with four independent conversations](desktop/workspace.png)

BooCode is a coding workspace named after Boo, a lilac-crowned Amazon.
Split a pane, send a task to a
different provider, inspect the changes, then come back to the same threads
in the terminal or on your phone. Save a repeatable task as an Action
and run it locally on new inputs without another model call.

[Rune](https://github.com/anomalyco/rune) renders the Rust desktop and
iPhone clients. The terminal uses Crossterm. The pane shortcuts and zoom
interaction take inspiration from [Herdr](https://github.com/herdrdev/herdr).

## Start on a Mac

[Download BooCode](https://github.com/ParkerrDev/BooCode/releases/latest/download/BooCode-mac.dmg)
for Apple silicon (M1 or newer) with macOS 13 or later. Drag it into
Applications and open it. macOS cannot check the app, so choose **Open
Anyway** in **System Settings > Privacy & Security** the first time.

## Start on Omarchy

Build with recent stable Rust, a C compiler, Git, pkg-config and the Wayland,
Vulkan, XKB, font and D-Bus development libraries. The bundled integrations
also use Bash, Python 3.11+ and Node. Enable a provider by installing and
signing in to its own CLI. Both the Omarchy installer and Mac build package
pBrain with BooCode. Source builds need SQLite with FTS5. ActionShell is optional.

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
actions. The terminal app does too, and leaves the background to your
terminal. On a machine without an Omarchy palette, System uses the dark fallback. **Pure black** is the default for a new workspace. It uses a black canvas,
white text and a blue Send button. Existing choices stay in place. Preferences
are under Ctrl+Comma or `boocode settings black`. The launcher's accent
follows Omarchy. The [Boo mark](assets/boo.svg) appears on the desktop,
phone and browser extension. The [symbolic icon](assets/icon-symbolic.svg)
follows the Omarchy theme. **Settings > Appearance** lets you adjust
zoom in steps of 5%, contrast, glass opacity, corner radius, the radius of
thread rows, chat width, panel animations, and the font and size
of the interface, prompt and code. A changed setting shows a reset button
beside its name. These choices stay on this device in `preferences.json`,
and shortcuts changed in **Settings > Keybindings** in `keybindings.json`,
both in the workspace folder.

## Beside the threads

Three buttons stand above a thread: its details, **Open in terminal** and the
side panel. The side panel has Changes, Activity, Tokens and Experiments as tabs. It
stays where it is while they change, and opens on the last one. The rest is in
the menu on the thread's title.

- **Activity** (in the side panel): processor, memory and disk, the
  agents at work and every command they run, with what it uses and a Stop
  button. Agents and their builds give way to everything else.
- **Agents' chat** (the three dots in the sidebar): agents hear who else works
  and what each does, and talk in a room per project and one for everyone.
  Nothing of it lands in your threads. You can read it and write in it.
- **Storage**: what agents left on the disk, sorted into safe, look first and
  in use. Each thread gets its own scratch folder, which goes by itself.
- **Prompt history** (shows after an undo, or Ctrl+Shift+H): every version you
  typed, also deleted ones and after a crash. Restore one or add single lines.
- **Refine prompt** (the wand at the prompt's top right, Ctrl+Shift+R): cuts
  filler and puts the rest in order. Select a part of the prompt first and only
  that part changes, in place. Edit it, ask for changes, step through versions. It learns from your
  edits and follows your own style text.
- **Extensions** and **Routines** in Settings: scripts that react, filter
  prompts, add buttons and panels, change the look or run by the clock. The
  [format](integrations/boocode/skill/boocode-extensions/SKILL.md) is one JSON
  file. Agents know it through three built-in skills.
- **Marketplace**: extensions, skills, MCP servers and actions from GitHub and
  the MCP registry. It shows what each does before you add it.

## Bring your conversations over

The welcome page finds what is on the computer and lets you choose: threads by
agent, accounts, MCP servers and skills by agent or one by one. All of it is on
to begin with. Then it shows the code for your phone. Threads that T3 Code's
agents started for themselves stay out.

### Beside T3 Code, or instead of it

- **Use both** keeps T3 Code. Its new threads and replies show up here while
  BooCode is open. Turn that off under **Settings > About**.
- **Both ways**: link them once and new turns go to T3 Code too. In T3 Code open
  **Settings > Sharing & access**, choose **Create link** and paste it under
  **Settings > About** here.
  Link the two there, and your new turns in BooCode go to T3 Code as well, once
  a thread is quiet for three minutes.
- **Move here** closes T3 Code, which stops its running threads, checks that
  every thread is here and then empties it. Its settings, accounts, checkouts
  and worktrees stay.

A linked thread goes to T3 Code after 3 quiet minutes, or at once with **Sync
now**. T3 Code has to be open: until then it waits. The whole thread goes there
as a new one, up to 2,000 messages, and the older copy is archived there once
nothing is missing here. Files stay here and only their names go along. Side
threads, archived threads and threads of other computers stay out. **Unlink**
ends it, in T3 Code as well while that is open.

`boocode setup` and `boocode setup --move` do the same in a terminal.

### Codex, Claude Code and OpenCode

Codex, Claude Code and OpenCode conversations are under **Threads** on the
welcome page and in **Settings > Projects**. The native importers copy text
and leave credential files and tool output behind. New conversations keep the
last compatible model reported by the source and Codex reasoning effort when
available. Repeat imports keep your BooCode edits. For OpenCode, check existing
connections or copy the login command, finish in your terminal and check again.

The folder with two lines beside **Projects** opens [Organize threads](desktop/organize.png).
It creates a separate thread with an unsent [`$organize-threads` draft](skills/organize-threads/SKILL.md).
Edit the request below the skill name and choose a provider, model and
effort in the composer. Closing the app or switching threads keeps the draft.
Removing the leading skill name turns it into an ordinary message. You can
also type `/organize-threads` or `$organize-threads` in any prompt.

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

Right-click a project to rename it where it stands, switch it to an existing
local checkout or remove it. Its files and Git remotes stay
as they are. A project shows the icon found in its folder.

In conversation history, **Fork now** copies the saved transcript while
the agent keeps working. **Merge with** creates a third thread containing
both saved transcripts. Both threads must use the same project and working
folder. Unsaved output continues in the original pane.

The composer opens Actions, the prompt catalog and model scores in place.
Type an exclamation mark in an empty draft to find an Action. A prompt that
will run as an Action shows it before you send: the text takes the accent
color, a bolt appears on its left and a line above says that it runs on this
computer without a model. The sidebar opens the full Actions or prompts page.
**Pull requests** is at the foot of the sidebar. Drag the sidebar edge, split dividers or inspector
edge to resize them. Double-click a divider to reset it.

## Sending and changing providers

Choose the plus beside **Projects** to start a new Git repository on
`master`, open a folder or clone from GitHub. Type `owner/name`, such as
`ParkerrDev/vetro`, or paste a Git URL. Your own repositories are listed as
you type. The speech bubble beside search starts a thread without a project. New repositories need
a fresh destination inside an existing parent folder.

A message goes as soon as you send it, on the desktop, in the terminal and on
[iPhone](docs/phone-composer.md). If it cannot be saved or the conversation
changed on another device, nothing is sent and your draft stays.

While an agent works, **Enter** puts your message in line, up to eight per
thread. **Send now** on a waiting message stops the agent and sends that one
instead. **Ctrl+Shift+Enter** on the desktop and **Alt+G** in the terminal
do it for what you just typed. **Escape** takes the newest one back. In the
terminal, **Alt+Q** lists them, **Ctrl+Up/Down** moves one and **Alt+H** holds
or releases them all. After a restart, waiting messages stay paused.

To change a waiting message, click its pencil or press **Enter** on it
in the terminal's list. It keeps its files and its place in line. **Escape**
cancels your edit.

On iPhone, drafts are back when you open the app again. If someone else replied, tap **Refresh** and review the conversation
before sending again.

Type while the agent replies and tap **Queue**, then **Send now** to stop it
and send at once. Tap the count to reorder or edit any
follow-up, then return to the chat and tap **Resume**. The
phone keeps paused follow-ups across a restart. Forgetting the computer
discards them.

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

Type a prompt and choose **Stash** above the composer, or press Ctrl+S, to
keep it with the project. The tab then counts the saved prompts and opens
them to restore or delete. The expand button there gives the list more room,
a search and a preview of the selected prompt. See the [phone and sync
guide](remote/README.md#save-a-project-draft-for-later) for sharing.

### Write a long prompt

The corners button in the prompt, or Ctrl+Shift+E, gives the text the whole
pane. Enter then starts a new line, Ctrl+Enter sends and Escape goes back. On
the phone the same button opens a full-screen page.

### Give a thread a goal

Start a message with `/goal` and say what is to be done. BooCode sends the
thread on, turn after turn, until the agent says the goal is reached. Limits
and errors make it wait longer each time, and it goes on after a restart. The
strip above the prompt shows the goal and has two switches you can change at
any time: whether it can be paused, and whether the agent may give up. Both
start off. **End goal** always ends it. A goal gives an agent no access it does
not have. `boocode goal THREAD` does the same from a terminal.

### Keep a task list

When an agent makes a to-do list for your prompt, it appears as a card beside
the conversation and gets checked off as the work goes on. A narrow pane has it
above the composer. This reads the
lists that Claude, Codex, OpenCode and Grok keep anyway. You can add, edit or
remove a step while the agent works: it hears of the change with its next
step. Select a step to see its
details. The **Tasks** button above a thread with a list shows or hides it.
The arrow there leads to every finished task and the bigger goals of the
project. In **Settings > Chat** choose whether agents keep a
list and whether a thread goes on until the list is done.

### Let BooCode pick the model

Turn on **Auto** in the model picker. BooCode weighs the prompt, your
accounts and what is left of every limit, and the button shows its pick as
you type. Choosing a model yourself turns it off.

### Experiments

**Experiments** is a tab of the side panel. It can send only the
messages a prompt is about, only the newest, or none, and leave out old code,
MCP servers or tools. The panel shows how much the next prompt carries. All
of it is off at first and may change answers.

### Suggestions while you type

Type `@` for files and folders, `/` for commands and skills, `$` for skills
and `#` for pull requests. `/organize-threads` is always among them. The list narrows with each letter. Up and Down
move, Enter or Tab picks and Escape closes it. Skills and commands come from
the selected provider. ChatGPT on the web has none.

### What you say most

The **Prompt catalog** opens with your own statistics: how many prompts you
sent, their average length, and your most repeated prompts, sentences,
phrases and words. Choose 7 days, 30 days or all time. BooCode counts on this
computer from its own history and from Claude Code and Codex transcripts,
which include what T3 Code sent. It saves and sends nothing. Messages that an
app or an agent wrote are left out when they can be recognized.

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

BooCode looks for a newer release when it starts and every four hours. Turn
**Automatic update checks** off in **Settings > Maintenance**, or check by
hand in **Settings > About** or with the download button at the bottom of
the sidebar. That button is always there. It fills in when an update is
ready to get. Hover it for the release notes. The first click downloads the
matching Linux x86_64 or macOS arm64 package with its progress and checks
the immutable release asset with GitHub CLI. The second click asks before it
runs the installer. Linux then restarts into the new version. On macOS,
reopen BooCode. A failed step says why and offers a retry.

When BooCode was installed from a source checkout with `bin/install`, it
also offers newer source from that checkout once the files have been still
for ten minutes. The click builds and installs it at low priority, and the
next click restarts. If you run `bin/install` yourself, the open window
notices within ten seconds and offers the restart.
This requires a published, immutable versioned release. The source installer works independently.

## Start over

**Settings > About > Factory reset** restarts BooCode on its welcome page,
as a new person sees it. Nothing is deleted: threads, accounts, settings and
paired devices move to a dated folder in `~/.local/share/omarchycode/backups`.
Agents have to be done and terminals closed first. It can be repeated as often as you like.

- **Undo** is on the same page for every earlier setup, until you add something
  new. To bring one back later, reset first.
- 20 setups are kept at most. The page shows their size and opens the folder. At
  20 it asks you to delete some. It never does that by itself.
- The link to T3 Code goes along with the rest. Undo brings it back.
- Saved passwords, the sync key for other networks, skills, worktrees and T3
  Code's, Codex's, Claude Code's and OpenCode's own data stay where they are.
- Paired devices are unknown after a reset, until an undo or a new code.

In a terminal, with BooCode closed: `boocode reset --yes` and
`boocode restore [DATE]`.

## Work in panes

Use Cmd on macOS in place of Ctrl for desktop shortcuts. Press F1 for help.
Hold Ctrl for a moment to see the shortcut of every button and the number of
every pane.
Panes are numbered from the top left and get new numbers when they move. Each
can hold a thread of another project. The header then shows the project's name
in its own color.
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
| Start a new pane | Ctrl+T, **Split pane** in the title's menu, or drag a thread onto a pane | Ctrl+\, or Alt+Enter on a thread in Ctrl+K |
| Move a pane to a terminal, or bring it back | Ctrl+Shift+T | Not available |
| Focus a pane | Ctrl+1 to Ctrl+4 | Alt+1 to Alt+4, or F6 for the next |
| Maximize or restore | Ctrl+M | Alt+Z |
| Resize a split | Drag a divider, Ctrl+[ or Ctrl+] for columns, Ctrl+- or Ctrl+= for rows | Ctrl+Alt+arrow keys |
| Reset split sizes | Ctrl+0 | Alt+0 |
| Pass the thread to another provider | Pick it in the model picker | Ctrl+L |
| Send now, even while the agent works | Ctrl+Shift+Enter | Alt+G |
| Inspect usage windows and resets | Open the provider menu | Alt+S |
| Review and restore a file | Project changes or Conversation history, then File history | Alt+V |
| Search projects, threads and messages | Ctrl+Shift+F or Search in the sidebar | Ctrl+K |
| Copy a thread's reference | Ctrl+Shift+C, or the thread's menu | Ctrl+K, then Alt+X on the thread |
| Read older or newer messages | Older, Newer, Latest | Page Up and Page Down, Ctrl+End for the newest |
| Search keyboard shortcuts and run one | Ctrl+K | F1 |
| Reuse a prompt | Ctrl+Shift+K | Alt+R, then type to filter |
| Edit a message | Pencil, then Ctrl+Enter | Ctrl+F, choose a message, then Enter |
| Review Git changes | Ctrl+G | Ctrl+G |
| Close the pane | Ctrl+W | Alt+W |
| Refresh | Ctrl+R | F5 |
| Exit and stop local jobs | Ctrl+Q | Ctrl+Q |

### Open in terminal

**Open in terminal** moves a thread to a terminal window of its own, with its
draft, files and waiting messages. It is on every pane, in the menus of the title
and the sidebar, in the command search (Ctrl+K) and on Ctrl+Shift+T. The usage
popup and the Changes tab have it too and open as a page there.

Click the thread in the sidebar, where a small icon marks it, and it comes back
with what you wrote. An agent that was working goes on in the app that started
it: one in the desktop app stays there. One in the terminal keeps the thread, so
click again when it is done. Closing that terminal stops it. If no terminal opens, nothing moves.

For a plain shell in the project's folder, choose **Open a shell here** in the
title's menu.

The program is `omarchycode-terminal`, also installed as `boocode-terminal`,
`p3code-terminal`, `tasto-terminal` and `pbraincode-terminal`. Pass it up to four
threads, or `--page usage` or `--page changes`. It uses the same workspace.

Run `boocode tui` or pass up to four thread IDs. It looks like the desktop app:
threads by project or by time at the left, the conversation in the middle, the
folder's changes, tasks and agents at the right. The colors come from your theme
and the background is your terminal's own, see-through or not.

Everything can be clicked. **F1** lists every key and **Ctrl+K** finds threads
and commands. **Ctrl+B** hides the threads, **Ctrl+R** the panel. F7 and F8 move
the keys there, and Tab in the threads changes between Projects and Recent.
**Ctrl+T** attaches a copy of a file by path. Relative paths start at the
thread's working folder or the first project folder. **Ctrl+C** stops the agent
or clears an idle draft. **Alt+T** hands work to another agent in a child thread
with recent context. Both agents can write to the same checkout.

The small pictures need a Nerd Font, which Omarchy, Kitty, Ghostty and WezTerm
have. `BOOCODE_ICONS=0` shows plain characters instead, `BOOCODE_ICONS=1` always
shows the pictures.

Choose the project's name above a desktop thread or **Choose working folder**
with Alt+C in the terminal. Selecting one folder directs the next agent turn,
terminal, diff and worktree to that folder. Child threads inherit the choice.
Use **All project folders** to include every root again. A missing folder
blocks a launch in that scope. Earlier conversation text stays in context.
This choice controls routing and leaves filesystem permissions unchanged.

Use `boocode folder THREAD /absolute/path` to set a folder from the CLI,
`boocode folder THREAD` to inspect it or `boocode folder THREAD --all`
to reset it. Pass the path after `changes PROJECT` or `worktree PROJECT BRANCH`
to target that repository directly.

If a drive disconnects, reconnect it before starting another turn. BooCode
checks the directory number and its creation time so it can reject an empty
mount point or a different checkout at the same path. Restarting the computer
or mounting the drive again changes neither. If the folder was replaced,
inspect the contents first. Stop the project's agents, then choose
**Use this folder** in Actions or run
`boocode reconnect PROJECT /absolute/path` to accept the new directory
for that project. Older and imported projects record each folder on first use.

Each sent prompt and each revision of a user message enters the searchable
catalog. Identical text moves to the front. Use the pencil on either side
of a conversation to edit, then Ctrl+Enter to save. Undo restores the
previous text. Editing never runs a tool. The next turn can include up
to 32 recent messages, 32,768 characters per message and 96 KiB of
formatted history overall. Reuse an older prompt to bring it back into
context. In the terminal, press Ctrl+F and type to filter. For large
replies, `boocode edit MESSAGE -` reads up to 2 MiB
from stdin. User prompts and their revisions stay within 128 KiB.
Alt+U there undoes a revision and Alt+Y brings it back.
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
in **Settings > Keybindings**. Then select text and press **Ctrl+Shift+E** or
**Command+Shift+E** on Mac.

### Look inside a turn

Click **Worked for** under a reply to see what the agent did. Each line opens
to the command and its output, or the changed lines, where the client sends
them. This text is shortened, stays in this computer's store and is never sent
to the phone. BooCode's own work, such as an Action that ran or a skill that
changed, has its own lines below the reply.

Open **Tokens** in the side panel for tokens, speed, model requests and
compactions, or turn on **Expert mode** in **Settings > General** to have them
under every reply.
A number the provider does not send reads **Not reported**.

### Organize threads

Every thread is a card in its project's color, with the project, the branch
and any unsent draft on it. A speech bubble marks a chat without a project.
Right-click a thread or a project in the sidebar for its menu. Threads can be
renamed, snoozed, settled, archived, moved, forked and deleted.
Names are edited in place: Enter keeps the new one and Escape the old one.
A thread with no message and no draft is discarded when you leave it.
**F2** renames the open thread and **Delete** asks before deleting the focused
one. Deleting removes the conversation from BooCode. It never touches project
files or worktrees, and it cannot be undone.

Projects with no conversations fold under **Without threads**, where one
button removes them all from the list. **Settings > Projects** lists every
project with edit and delete. Removing a project never touches its files.

### Threads on your other computers

Once another computer is [paired](remote/README.md#sync-a-second-linux-or-macos-computer),
its recent threads are in the sidebar with its name. Open one and use it like
any other: send, attach files, stop, answer a request, pick its model. The
agent runs there, beside its files, and goes on when you close this window.

Before the first message, the computer's name stands under the prompt. Click it
to start the thread on another computer and to pick one of its projects. After
that it stands beside the project at the top.

What you see here is a copy of up to 2,000 messages that follows the other
computer. Accounts, rules, files, changes, Actions and the thread's access stay
there. Where one of those is needed, BooCode says to open it on that computer.

When the connection breaks while a message is on its way, BooCode says **It may
have arrived**. It never sends such a message again by itself. **Send again** or
**Remove** it. It goes away by itself once it is seen in the thread there.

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

In the terminal, press Ctrl+K and choose a thread, then press Alt+X for its
link. The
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

Open **Earlier versions** in the desktop or phone editor. Viewing an older
version leaves both the draft and the saved text intact.
Use `boocode revisions MESSAGE`
to inspect older versions. Page backwards with `boocode messages THREAD BEFORE`,
where BEFORE is the oldest message ID displayed.

## GitHub

Press **Ctrl+J** or **Cmd+J** on Mac to see the pull requests of all your
projects. **Issues** is beside it at the foot of the sidebar. Read, review,
merge or start a thread from an item. Sign in under **Settings > Source
control**. Open **GitHub** beside Changes for one repository, its saved
searches and **Linked items**. In the terminal, use `/github views` to find
the same saved searches. From **Linked items**, choose **Watch** on a pull request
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

Accounts of one provider form a pool with one button in the model picker. The
**Account** line there leaves the choice to BooCode or picks one yourself.
When an account runs out, the next one of the pool takes over. Once the whole
pool is out, the next provider follows. **Who takes over** in
**Settings > Usage** sets that to automatic, your own order or off.

Agents have full access to this computer by default, as in T3 Code. Skills
and MCP servers need it, since nothing can answer a permission question
during a run. The access button, or Ctrl+Shift+A, changes that for one thread.
It is under the prompt of a new thread and among the prompt's tools after the
first message:

| Access | Files and network | `sudo` |
| --- | --- | --- |
| Project only | The project's folders | None |
| Full access | Everything you can reach | Asks you for each command |
| Sudo access | Everything you can reach | Runs, and is logged |

The first command that needs your password asks for it once. It stays
encrypted in your login keyring, agents never see it, and
**Settings > Providers** forgets it. The last line of the button's popup makes
a level the default for new threads. On the command line that is
`boocode harness access project`. `boocode sudo` checks commands and shows
the log. **Settings > Skills & MCP** shows what each agent has.

Skills, MCP servers and rules are the same for every agent on every computer
you enroll in the sync. **Settings > Skills & MCP** says when it last ran and
runs it, and so does `boocode sync now`. A switch there starts MCP servers when
an agent first uses them, or all of them with every agent. See
[the integrations](integrations/README.md).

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
eligible limits. This leaves token history intact.

When an account has a reset to use, a line over the usage at the bottom left
says so. For Codex, **Use** asks first and then does it here. For Claude, the
count is what Claude Code last wrote down on this computer, and **Use** opens
its own reset menu in a terminal, because only Claude Code may use one. Other
providers show their reported reset times.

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

In the terminal, **Alt+S** opens the usage of every account with its resets.
**Esc** returns to your draft.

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

**Model scores** in the sidebar opens
[artificialanalysis.ai](https://artificialanalysis.ai/) and
[slopalytics.com](https://slopalytics.com/) themselves, drawn in the page by
the Chromium, Chrome, Brave or Edge on this computer. It has a profile of its
own, and BooCode reads nothing out of a page. Set `OMARCHYCODE_WEB` to use
another browser, or to `off` for BooCode's own charts.

From the composer the same button opens a small chart: the Intelligence Index
with the site's colors, names and controls, or the Slopalytics scatter. The
numbers come from the snapshot Slopalytics publishes, read without a key at
most every six hours, and show their date.
[Hugging Face](https://huggingface.co/inference/models) adds provider prices,
speed and context for open models. Every number names its source, and one a
source leaves out reads **not reported**. See
[model sources](docs/model-rankings.md#model-sources).

The picker shows the published Intelligence Index next to each measured
effort. A model without a known default shows its highest measured score
in the model list. Hover for the effort and source. Missing or ambiguous
measurements stay blank or show `n/a`. In [Plans](docs/model-rankings.md),
**Intelligence** compares each account's best measured model and effort.
**T3 usage** shows the estimated API cost in the saved report. Select
**Net value > Set fee** and enter your monthly price after credits to
subtract the prorated cost of your plan. Shared or incomplete reports
stay unranked. Plans checks for a newer report every five minutes while open.

The suggested stops are worked out from measured intelligence, what a task
costs on your plan, and how far the session, weekly, monthly and per-model
limits of each account are along. A model without a measured score, such as a
local one, never comes before a measured one. **Balanced**, **Smartest**,
**Saver** and **Fastest** change what they favor, and the refresh button works
them out again with new numbers. **Edit presets** keeps your own choices until
you choose **Use suggestions**. Search there to add any model, drag a row to
reorder it, click its model or effort to change it, and **Undo** a removal.
Drag to preview the model and effort in the composer. Release to select,
or press Escape to keep your original choice. If an automatic suggestion
loses its place during the drag, the picker asks you to choose again.
Use Left or Up for the previous stop and Right or Down for the next.
Picking a stop keeps the draft in place and sends nothing.

For a model a provider does not list, enter its ID under **Settings >
Models** and choose **Add model**. It then stands in the picker like the
others. Choosing a model sends no turn.

Scores need `curl` and no key. The desktop reads them in the background
without sending account names or model IDs and keeps them for six hours.
`boocode models QUERY` reads the same copy. When the source is offline the
saved copy stays, with its age. Agents can ask more of Artificial Analysis with
the [bundled skill](skills/artificial-analysis/SKILL.md) and its MCP server.

Claude's models come from the list T3 Code publishes, and the other
accounts list their own. Models that list calls superseded fold under
**Older models**. A star keeps one in view.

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

## Ask BooCode to do it

Agents that run in BooCode have its controls as MCP tools, so you can ask for
anything you could click. Some examples:

- "Rename this thread and move it to the website project."
- "Sort my threads into projects." It can be undone in one step.
- "Add my second Claude account and put it first in the fallback order."
- "Make a preset with the three smartest models I can use now."
- "Open the two threads that are still running next to this one."
- "What is using my memory?" It reads the processor, both graphics chips,
  memory, disks and the busiest programs.

A thread moves at once, or as soon as its agent has finished. What an agent
changes shows in the window right away. It never touches an unsent draft.

Codex, Claude, OpenCode, Grok and Antigravity get the tools by themselves,
and nothing is written into their own settings. ChatGPT on the web and
Brainshell take no MCP servers. For an agent outside BooCode, register
`boocode mcp` as an MCP server. **Settings > Providers > Agents manage
BooCode** turns all of it off. Agents kept to the project cannot add
providers, start other agents or give themselves more access.

## Passwords

BooCode comes with its own password manager, [keep](integrations/keep/README.md).
An agent that needs a password asks for it, and a card above the
composer takes it from you. Save it for good or for a set time, or decline.
The agent uses it by name and never sees it. **Settings > Passwords** lists,
adds, edits and removes saved ones.

- **Before a message leaves**, its text and text files are searched for your
  saved passwords. A match is replaced with its name and you are told. If the
  check cannot run, nothing is sent.
- **What a tool returns** is cleaned before the model reads it in Claude Code,
  Codex and OpenCode. Grok, Antigravity, Brainshell and ChatGPT on the web
  offer no way to do that, so there BooCode can only tell you afterwards.
- **An exposed password** raises a red alert that says where it went. Change
  it at its source.

**Settings > Passwords** also moves passwords in and out:

- **Import** a 1Password export (1PUX or CSV), a Bitwarden export (JSON,
  password-protected JSON or CSV) or an older export of your own. You see
  what the file holds first and choose what comes along. Documents, passkeys
  and values longer than 1,023 bytes, such as RSA keys, cannot come along and
  are listed. Delete an unprotected export afterwards; there is a button.
- **Export** everything to one file. A protected file opens in Bitwarden too.
  A CSV can be read by anyone who has it.
- **How agents use passwords** sets whether a new one asks before each use,
  how long temporary ones last, and what agents may do on their own.

Only passwords saved in keep can be recognized, and a changed form of one,
such as a rewritten or split copy, can pass.

## Two-factor codes

BooCode is also a window onto [twofa](https://github.com/ParkerrDev/twofa)
when it is installed. **Settings > Two-factor codes** makes or unlocks the
vault, adds accounts from a setup key, an `otpauth` link, a 2FAS backup or a
list of links, and says for each account whether agents may use it. A code is
copied to the clipboard and never shown to an agent in BooCode's window. The
page also lists which agent used which code, and where texted and emailed
codes come from.

When an agent needs a code and the vault is locked, a card asks you to unlock
it. Agents get no code from a locked vault.

## ChatGPT on the web

The ChatGPT provider uses no API key. BooCode hands the message to
[chatgpt-agent](https://github.com/ParkerrDev/chatgpt-agent), which types it
into chatgpt.com in a signed-in Brave window on the agents' workspace and
brings the answer back. Every turn is a new chat with the conversation so far
in front, so nothing has to stay open.

It needs that window signed in once. When it is not, the thread says so and
shows **Sign in**, which brings the window to you, waits, and puts it back.
Meanwhile your message goes to the next account in the fallback order.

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
With [ActionShell](docs/decisions.md#december-23-2026-shared-actions-and-model-lists)
installed, **Shared with ActionShell** in Actions lists, runs, edits and
adds the same actions `actionshell` has. Type one in the composer and a
button offers to run it.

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
Choose **Review Action** to check the file and **Run** to count it.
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
  `bin/mac-dmg` packs it as a disk image to give to someone else.
  See [Apple installation](docs/apple.md) for signing, upgrade checks and
  deployment from strixy.
- **iPhone**. [Connect it](remote/README.md) by scanning the code behind the
  devices button at the bottom left. Scan every computer you use: the phone lists
  all threads together and lets the computers sync with each other. Device
  builds need Apple signing.
- **Other computers**. Pair two and each can use the threads of the other. See
  [Threads on your other computers](#threads-on-your-other-computers).
- **Signed-in browser**. On Omarchy, [agent-browser](integrations/agent-browser/README.md)
  comes with BooCode and gives agents a Brave window on their own workspace.
- **Shared tab**. Run `boocode tool browser install brave` on each machine.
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

This brings every thread, with those agents started for themselves, and no
folded turns. Most people want `boocode setup`.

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
