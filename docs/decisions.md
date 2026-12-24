# Decisions

## Use the same store for each interface

The starting checkout contained an icon and README at 6142e40. The running
T3 installation has its own SQLite schema, attachments and provider state.
Opening that database read-write would tie the new app to a running server's
migrations. Keep it separate. Import history explicitly and retain source IDs.

## Preserve older rules across the release title upgrade

An older client reads every saved format before showing project history.
Adding a new rule directly to that list prevented the client from opening
even an unrelated filename rule. Store the title rule under a versioned
field with empty legacy lists. The earlier client sees a retired rule.
The current client verifies the typed record before using it. Existing
records retain their original encoding and revision numbers.

Schema 4 expands the allowed formats. Copy the old table inside one
transaction, check the version again after acquiring the write lock and
advance it only after the copy succeeds. The [upgrade test](../tests/title_upgrade.py)
opens a version 3 project from eight clients and runs both versions.
The [migration test](../tests/migration.rs) covers an interrupted copy.

## Own each turn once

An editable transcript, reusable prompts and child tasks must agree on which
text the provider saw. Record the prompt and running state together. Keep
revisions and project ownership in SQLite. Finish each turn transactionally.
A file lock distinguishes an interrupted writer from another live interface.
Use one provider runner across terminal, desktop and phone. Launch fixed
argument vectors with bounded input and output. Keep credentials outside
the catalog. Treat shared settings as data, never executable commands.

## Follow desktop sources

Omarchy already collects subscription windows, handles account sign-in and
launches crash investigations through its agent command. Use the collector's
files and preserve unknown data. Keep key and launch changes in user space.
Use Rust for desktop and terminal logic and platform bindings where required.

## Keep a working migration path

Use the installed T3 CLI when the user chooses a T3 action. The local T3
v2 database is read-only during imports. Never mirror a running turn into a
second provider. A worktree starts from HEAD and registers as a separate
single-root project. This keeps other folders out of the new checkout.

## Preserve inputs when work crosses a boundary

- Record a parent message boundary at delegation. Otherwise later parent
  turns can silently become context for a different provider.
- Signal prompt persistence before launching a provider. A terminal send
  rejected before commit must return to the draft.
- Monitor the configured usage files and an availability marker. A static
  list of collector files misses custom accounts and disabled profiles.
- Track the bar addition. Undo can then remove the installation's changes
  without needing a working application binary or removing an existing widget.
- Reap a failed MCP server on both pipe failures and EOF. The first event
  wins a race and the reported error should retain the server's exit status.

## Theme ownership

Use the Omarchy symbol's original grid and a white command prompt in its
center. The accent follows the system while the center stays legible. A
single Rust palette supplies desktop, terminal and the authenticated phone
workspace. Pure black uses the OpenAir neutral colors. Launchers follow
Omarchy through its theme hook regardless of the local app preference.

## Keep sync cursors and conflict checks inside the store

- The snapshot truncates the catalog at 100 entries. Pulling that list after
  a long disconnection loses older prompts. Page by the catalog's increasing
  ID, including moves when a prompt is reused. Import without touching the
  order of duplicates so peers can finish exchanging changes.
- Reading and then saving settings in separate transactions lets a remote
  write erase a simultaneous local change. Compare the expected state inside
  the write transaction and use the same validation as a local save.
- A receipt can be lost between a gateway commit and a local checkpoint.
  Keep a private copy of the proposal before sending. Commit the receipt
  with the preferences and check its predecessor in the same transaction.
  After interruption, settle the request before comparing newer edits
  against the accepted values. Retire a missing request so a delayed
  packet cannot overwrite the next agreement.
- In Devices, show each conflict with both values. Tie each answer to the
  field and the reviewed snapshots. A changed snapshot invalidates the
  review. The two CLI flags intentionally resolve all conflicting fields.
- Messages imported from T3 can exceed the size allowed for new prompts.
  Distinguish archival data from text accepted for execution.

## Preserve T3 checkout identity and attachment ownership

- A T3 thread can name a worktree that differs from the project root. Give
  each distinct checkout one project so provider, review and child operations
  share a directory. Retain missing paths for history. A missing directory
  must stop execution rather than falling back to another checkout.
- Exclude deleted projects and conversations at the source join. An absent
  destination or reused ID must not silently drop or misroute messages.
- Import attachment metadata with the owning message, even if it has no
  text. Only an explicit archive request reads files. Resolve a bounded
  opaque ID against regular files in the adjacent attachments directory.
  Never treat the human-readable name as a path. Store bytes transactionally
  and export only to a new user-chosen file.
- Separate imported activity from agent context. Completed commands, failures
  and earlier approval requests are history. Import cannot schedule actions.

## T3 preferences and recovery

Use `bin/check-migration "$HOME/.t3/userdata/statev2.sqlite" "$HOME/.local/bin/tasto" --config`
to rehearse in temporary storage. It takes a SQLite snapshot, compares
project roots and file contents, imports twice and checks integrity.
The temporary copy needs space for the source, attachments and new database.
Keep a private SQLite backup of Tasto's state and a copy of its profile
and window JSON before a live migration. The default store lives under
`~/.local/share/omarchycode`.

Run `tasto import-t3 "$HOME/.t3/userdata/statev2.sqlite" --archive --config`.
The source opens read-only. `--archive` includes attachment bytes and
activity summaries. The archive also stores historical task titles,
plan steps and bidirectional links to available agent conversations.
These links grant no permission to send a message or read live agent
context. Use `tasto t3-work THREAD [BEFORE]` to page through those
records. `--config` stores the first local snapshot of the
adjacent settings, client settings, desktop settings and keybindings JSON
files. These documents can contain private configuration. The settings
import requires a mode 0700 directory and an ordinary database file with
one link and the same owner. Keep backups private. No account credentials
are installed from these files.
Tasto initializes shared display preferences from the primary window and
merges favorite, hidden and custom model lists and order, plus supported
send, width and text preferences. A first configuration import into an
already open workspace updates the same revisioned store. Repeating it
leaves later changes intact. An existing local
theme takes precedence. Per-thread model and effort settings apply only to
matching configured providers. Add trusted profiles before importing.
Use `tasto model THREAD ID EFFORT` to set both later without sending a turn.

Import preserves unsupported preferences as data. It does not install
shortcuts or executable commands, reconnect login sessions, resume running
jobs or reproduce pending permissions. Keep T3 available for those states.
Repeat imports add missing records and leave local edits alone. A failed
transaction rolls back. To restore the entire previous workspace, first
close Tasto and its services and move the current store aside intact,
including all WAL files. Restore the backed-up database and profile and
window files together into a private directory at the same path. Keep
post-import work in the saved store until the recovery is verified.

## Outstanding T3 work and sessions

Every import, with or without `--archive`, reads unfinished work in the
same read-only snapshot and the same write transaction as the history.
A failure anywhere rolls all of it back, and a process killed inside the
transaction leaves the workspace as it was.

- Open work becomes a `paused` record in `t3_work`, which grants no
  permission to act. The kinds are `run` (queued, preparing, starting,
  running or waiting turns), `request` (approvals and questions still
  waiting), `effect` (pending or running outbox entries), `goal` (goals
  not yet complete), `background` (provider background tasks) and
  `resume` (an automatic continuation planned after a usage limit
  resets). A queued turn's prompt is already in the imported history.
  It is never sent again, and no effect is replayed.
- A later import gives a paused record T3's final status once T3 reports
  it finished, such as `completed`, `resolved` or `succeeded`. Work that
  leaves T3 without a status, such as a finished background task,
  becomes `closed`. If T3 reopens an item, the record returns to paused.
  A record is never deleted, so nothing disappears silently.
- Each provider thread becomes a `session` record. It is `resumable` when
  T3 stored a native ID made of letters, digits and `-_.:`, and
  `unavailable` otherwise. Codex and Claude records include the command
  that resumes them in the provider's own CLI. P3 Code continues an
  imported conversation from its imported history, not from the native
  session. A session that moves to another conversation in T3 stops the
  import for review.
- Scheduled tasks go to `t3_schedules` with their title, prompt, timing,
  mode, model selection, T3 enabled flag and run count. A webhook trigger
  is recorded as present, but its token and secret are not copied. A task
  that moves to another project stops the import for review.
- Thread and project fields without a P3 Code equivalent are kept in
  `t3_thread_state` and `t3_project_state`. Guest share links are counted
  but not copied. `t3_unsupported` counts each such field and, with
  `--config`, each settings key that is not applied. The inventory is
  rebuilt from the source on every import.
- A repeat `--config` import reports `stale_settings` when T3's settings
  changed after the first stored snapshot. The snapshot and every local
  setting stay as they are.

## What still requires T3

| State | Why it stays in T3 | Visible in P3 Code |
| --- | --- | --- |
| Running and queued turns | The provider process belongs to T3. Resending would repeat side effects. | `run` records, paused |
| Waiting approvals and questions | Only the T3 provider turn that asked can receive the answer. | `request` records, paused |
| Outbox side effects in flight | Only T3 can finish or roll back its own checkpoints, turns and cleanups. | `effect` records, paused |
| Background tasks | The processes run under T3's provider runtime. P3 Code cannot attach to them. | `background` records, paused |
| Continuations after a usage limit | P3 Code never continues a conversation automatically. | `resume` records, paused |
| Goals | P3 Code has no goal runner yet. | `goal` records, paused |
| Scheduled tasks and webhooks | P3 Code has no scheduler, and webhook credentials are not copied. | `t3-schedules` |
| Provider-native sessions | P3 Code drives providers from its own history. | `session` records, resumable in the provider CLI |
| Pins, settling, snoozes, branches, pull request links, runtime and interaction modes, lineage | No equivalent fields yet. | `t3-state`, `t3-unsupported` |
| Project scripts, icons, default models, pins and archives | Scripts are executable and are not installed. The rest has no equivalent yet. | `t3-state project`, `t3-unsupported` |
| Desktop settings, keybindings, provider instance commands and other unmapped settings keys | Shortcuts and commands are never installed from an import. | `t3-unsupported` with `--config` |
| Settings changed after the first snapshot | The first snapshot is kept so that later local changes survive. | `stale_settings` in the report |
| File checkpoints, context handoffs, run nodes, raw provider events and MCP app context | These reference T3's snapshot store and live runtime. Activity summaries are imported instead. | Not imported |
| Pull request review progress, guest shares, sign-in sessions, pairing links and peer environment links | Review state belongs to T3's interface, and the rest are credentials. | Not imported |

A T3 conversation whose Codex or Claude session also exists under
`~/.codex` or `~/.claude` can be imported a second time by the native
importers as a separate conversation. The session records make the pair
visible, but the importers do not merge them yet.

## Restore terminals and desktop windows independently

- Opening a second terminal used to overwrite the global pane list. Reuse
  the desktop's slot reservation and atomic persistence for both clients.
  The first window in each client may update shared thread order. Saved
  drafts take priority over a reordered list. Explicit thread arguments
  must not replace a previous session's unsent text.
- The terminal computed geometry separately from its focus and reload rules.
  Use one geometry calculation for both drawing and hit testing. Store ratios
  rather than pixel widths so a narrow terminal still has usable panes.
- Terminal input used to have only a send path. Give edits their own state
  so Enter never sends an edit and dismissing it restores the existing draft.
  Check the original text at save time to detect edits by another client.
- Ctrl+P used to return the first matching prompt. Let the user search and
  select among results, and expose infrequent actions through Ctrl+K.

## Own the revision a user saw

- Comparing only the original text misses an edit followed by another change
  back to that same text. Increment a version on every body change, including
  undo. Capture the version when opening a form. Check it in the write
  transaction before editing from the GUI, TUI or phone.
- A page limit before filtering hid older messages and prompts. Apply search
  in SQLite and limit the returned matches. Refresh the terminal menu before
  accepting input even when search and Enter arrive in the same event batch.
- A descriptor inherited briefly while another thread launches a process can
  keep a lock alive after the owner closes its handle. Unlock local session,
  profile and task files explicitly when the guard drops.

## Read conversations a page at a time

- Use the first visible message ID as the exclusive upper bound for the
  previous page. New messages can arrive on another device while the reader
  is looking back. A numeric offset would move the page during that read.
- Keep a bounded trail of page boundaries for Newer. A new phone view or a
  send starts at the latest page. Refresh and edits keep the current boundary.
  A desktop pane stores that boundary with its reading position on quit.
- The phone reads the turn and the page in one transaction. Stop permission
  still depends on ownership of the exact turn. A fixed accessibility frame
  clips the scrolling rows in screen coordinates so iOS can see the visible
  text and controls at the end of long lists.

## Keep upstream decisions and conversation branches independent

- Check a port against its exact tree object and publish its commit ID.
  A rename could hide a protected deletion in a name-only patch. Testing
  in the writer's working directory could include ignored build inputs.
  Materialize only the checked tree in a private directory for CI.
- Queue historical upstream commits by full repository and hash. Sharing
  their queue with the live feeds avoids repeated reviews while preserving
  the feed checkpoints. A decision is specific to one reviewed commit.
- Keep conversation lineage separate from delegation. The existing parent
  field grants a child access to some of its parent's context. Reusing it
  for forks could reveal messages after the fork or feed back later edits.
  A branch needs a stable prefix, its own model and folder selection, and
  fresh execution state. Retrying a reply starts at its preceding prompt.
- Preserve discarded edits separately from the undo stack. Deleting the
  last revision on undo used to discard the only copy of the edited reply.
  Keep undo and redo conditional on the displayed version. A resend creates
  a separate conversation. Changing the visible transcript never runs tools.

## December 12, 2026. Sending, accounts and the phone

- Hold ordinary desktop requests locally for three seconds. A channel
  separates the composer from provider execution. Closing the channel
  without releasing the request keeps it out of the provider and history.
  Escape must reach this handler before the focused editor can blur.
- A second Escape after taking back the last follow-up must leave the
  original reply running. Treat text, pending files and desktop quotes
  as work in progress. The **Stop** button and terminal **Ctrl+C** remain
  available with a draft open.
- After dispatch, preserve the original and fork just before the last
  prompt. A fresh branch cannot reuse provider state from the original.
  A stop request cannot guarantee cancellation of external effects.
- Treat an account handoff as a fork. Carry the transcript and the folder
  but leave provider sessions and outstanding permissions behind. Mark
  the boundary in the transcript and wait for a user send.
- Link T3 Codex profiles through local account folders, preferring an
  explicit shadow folder. Ignore imported executable settings. Key the
  local quota cache by account location. Read only display fields from
  the rate limit response. Keep authorization with the provider.
- Use Grok's stdio protocol for the standard adapter. It supports a
  decision on the requested action during the turn. Returning success
  from a headless process cannot establish whether a tool actually ran.
- Make saved drafts explicit. Project names must be unique on both ends
  before computers exchange drafts. Keep unsaved text local. A phone is
  paired once from Settings > Sharing & access and finds the computer again.
- Keep P3 Code and its existing installation identifiers. Boo appears in
  the website illustration. Pure black with a blue accent is the
  default for new workspaces. System remains available in Appearance.

## December 12, 2026. Follow-ups during a live turn

- Let a thread's pane own a bounded list of follow-ups, including its files
  and quotes. The old busy check silently ignored Enter and the Stop button
  was the only action. A queued message must stay separate from both the
  running provider and the text the user types next.
- Release a follow-up through the existing hold only on successful completion
  in that same open pane. A cancelled job, a failed job, a closed thread or a
  restored session needs a fresh decision. Never interpret a local command
  from a queue or move it to a handoff branch.
- Keep the deadline in a common Rust source. A dedicated timer per pane
  would race Escape and make tests dependent on sleeps. Drive deadlines
  in the client's input loop. In the terminal, editing during the hold
  returns to the draft before applying the edit.

## December 13, 2026. Agent groups on iPhone

- Use the parent thread ID already sent by the gateway. The old phone
  thread type dropped that field. Projects and the focused Agents view
  now use the same traversal and disclosure controls. Each project gets
  its own group of threads and the workspace shares one review index.
- Visit each thread at most once, using an explicit stack. An imported
  cycle or a parent outside the current index must leave the thread
  reachable. Limit visual indentation after three levels so the title
  still fits. Show thread numbers there to identify deeper relationships.
- Use the existing chat for Stop. A cached running label can go stale.
  The latest transcript tells the phone which turn it may cancel.
  A change of access returns the connection to view only. Keep private
  text and require a new control connection before offering actions.
- Keep the same queue rules across destinations. Opening
  a group pauses queued sends. A switch saves the draft first. Opening
  the current thread again keeps the page the reader had open.
- Keep the iPhone simulator and physical installation checks separate.
  A Python simulator test and a successful Xcode signature can both
  pass when the physical device is unavailable.

## December 23, 2026. T3 Code parity in the Rust app

- Remove the pink accent. The default themes use T3 Code's own colors, and
  Omarchy and Vetro follow the desktop's palette and window rounding.
- Upstream reviews are maintenance work, not a feature. They run from the
  command line and `bin/upstream-service`. The app opens **Pull requests**
  and **Issues** in their place.
- One paperclip attaches files. `@` in the prompt inserts a path.
- Show saved Artificial Analysis scores in the leaderboard. Its terms do not
  allow automated collection, so the page never fetches the site itself.
- Fall back to another account or model by measured intelligence and the
  usage left. The thread says what changed and why.
- Expert mode shows only what a provider reported. A missing number reads
  as not reported.
- Identify a project folder by its inode and creation time. The device
  number changes on every restart with btrfs, so every project looked
  replaced after a reboot: Actions showed an error and sends were refused.
  Older records convert on first use and keep their learned name formats.
- Draw the window at 90% by default, the zoom T3 Code was used at beside it,
  and take text sizes, row heights and line heights from its source. Zoom in
  Appearance changes the whole window. The interface size changes only the
  interface, so prompt and code sizes stay as set.
- Set text in Inter where it is installed and otherwise in the system's own
  sans, as T3 Code does. The built-in Inter remains the last choice.

## December 23, 2026. Shared actions and model lists

- Take Claude's models from the list T3 Code publishes, bundled with its MIT
  license and refreshed in the background. A model it calls superseded folds
  under **Older models** instead of leaving, so a thread that uses one works.
- Always name a model with its version. A short name such as `opus` reads as
  the model it stands for today. A listed name that leaves the version away
  takes it from the model ID. A model whose ID has no version shows none.
- A list read in the background fails quietly. Only a refresh the user asked
  for ends in a message.
- A popup keeps the place it opened at. Its button may move while a slider
  is dragged, and following it made the pointer leave the control.
- Everything that appears moves or fades in. Messages float under the
  toolbar so they never push the page.
- Apply a theme at once and read the desktop's colors in the background. The
  read runs several commands and used to hold the window.
- ActionShell keeps the shared actions. BooCode reads and writes them through
  its command, and its own two live in one file, `boocode.act`. Nothing is
  copied, so the two cannot drift. BooCode works the same without it.
- Offer to run a typed action only when ActionShell is certain of it. The
  check uses no model and sends nothing.
- Every provider with sign-in has the same **Add account** button.
- Offer an update from the source checkout that built the installed copy.
  There may be no release yet, and that is not an error.

## December 23, 2026. Pools, suggestions and passwords

- Give agents full access by default, as T3 Code does. In the ask-first mode
  a run has nobody to answer, so skills and MCP servers were refused without
  a word. **Project only** remains a setting.
- Show one button per provider and treat its accounts as a pool. List each
  model once for the pool. Move to another provider only when the pool is out.
- Draw the window at 95% by default. Every slider takes its reset value from
  the same defaults the app starts with.
- Keep skills out of Actions. They belong to the agents, beside MCP servers.
- Fold projects without conversations and let each one be edited or removed.
- Count prompt statistics on demand and store none. Leave out messages that
  apps and agents write, and long prompts that return word for word three
  times, which are schedules.
- Leave passwords to keep. BooCode holds no copy and asks its program. A
  message that cannot be checked is not sent. Where an agent has a hook for
  tool results they are cleaned first. Elsewhere BooCode says that it can only
  detect.

## December 23, 2026. Agents run the app

- Serve BooCode's controls over MCP from the same binary, through the same
  checked operations as the window. A person asks and the agent does it.
- Attach the server to each run instead of writing to a provider's settings.
  Uninstalling BooCode leaves nothing behind.
- An agent works in the thread it is asked in, so a move waits until its turn
  is over. Its folder must not change under it.
- An agent kept to its project cannot add a provider, start another agent or
  change its own access through BooCode. The check for saved passwords is
  never an agent's to change.
- Tell windows about a change with a file in the workspace folder. A database
  that an agent holds open does not always show one.
- Build no MCP gateway to save context. Claude, Codex, OpenCode, Grok and
  Antigravity all look tools up when they need them now.
- keep and twofa read and write their own files. BooCode sends the path and
  the choices, and gets names and reasons back.
- twofa answers only the BooCode window itself, so no agent can ask it as if
  it were the person.

## December 23, 2026. One product

- Absorb elevate, mcp-lazy and agent-sync. Root commands, lazy MCP servers and
  the sync are features with their own place in the app. The old command names
  stay as links so that hooks and other agents keep working.
- Three access levels per thread, with full access the default. Below sudo
  access every command as root waits for a yes. The password is asked for once
  and kept in the login keyring.
- A goal ends when it is reached or when the person ends it. Pausing and
  giving up are switches on the running goal, both off at first, not a second
  command.
- Show Artificial Analysis and Slopalytics as real pages in a browser the
  person drives. Never collect from Artificial Analysis. Use no key for either.
- Order presets by measured intelligence, the cost of a task on the person's
  plan and what is left of every limit. A model nobody measured comes last.
- Search as you type everywhere. A field that filters at once has no button.

## December 24, 2026. T3 Code is the baseline

- Match T3 Code unless there is a written reason. `design/` lists every known
  difference and gap, and the person chooses for each. Build the page with
  `python3 -B design/build.py OUT_DIR`. Add a card there with every new
  divergence.
- One place per thing. A popup is compact and has an arrow to its full page.
- Accounts are grouped by provider with one add button each. Providers that
  share a sign-in read as one.
- A task list belongs to the person as much as to the agent. A change by the
  person reaches a running agent with its next step, without a message.
- Only agents that take BooCode's tools hear of the list.
- Auto is a switch, never the default. A model picked by hand turns it off.
- Experiments are off by default and never change what is stored.
- Say who asks. BooCode reads Claude's limits under its own name and never as
  Claude Code. The count of Claude's resets is what Claude Code wrote down, and
  using one opens its own menu. Codex's are used here, after a question.
- Take the agents' own to-do lists as they come. Do not ask an agent to keep a
  second one. What the person changed or removed wins over the agent's list.
- A thread that ends in a question does not go on by itself, even with open
  tasks.
- Replies carry no provider logo or name, as in T3 Code.
- A thread without a project has no label at all, only a speech bubble. They are
  kept together under "Chats".
- A button for a rare need appears with the need. Prompt history shows after
  an undo.
- Holding Ctrl shows the shortcuts in place, so nothing has to be looked up.
- Panes are numbered by where they are, top left first. They get new numbers
  when they move.
- Panes of different projects may stand side by side. Each says its project,
  with the project's own color.
- The task list is a card beside the conversation, where T3 Code has its thread
  card. It is not a popup.
- Threads are cards in their project's color, so they can be told apart without
  reading. Nothing is pinned: it only made order harder to keep.
- Few buttons above a thread, as in T3 Code. What used to have its own button
  is a tab of the one side panel or a line in the title's menu. Splitting has no
  button: it is in that menu, on Ctrl+T, and a thread dragged onto a pane.
- No delay before a send. A message in line can go at once and interrupts.
- A message is edited where it stands, not in a popup.
- To change who answers is the model picker's job. There is no Delegate button.
- Refine sits at the prompt's top right corner, away from the buttons for
  every message. Selected text is refined in place.
- A phone is connected with a camera, not with a link. The code is in view
  where the devices are, and is renewed by itself.
- One phone, several computers, one list. The phone introduces them, so nobody
  carries a code from one computer to another.
- Moving in is one button. It brings the person's own threads. What an agent
  started for itself stays in the turn that used it.
- Moving empties T3 Code only once it is closed, nobody else has its database
  open and every thread is checked to be here. It never happens by itself.
- A reset deletes nothing. The old setup is put aside, 20 at most, and can come
  back until something new would be lost. At 20 the person deletes some. The
  welcome page does not mention any of it: it is for everybody.
- A thread runs on the computer that has its files. The others read a copy and
  send to it. Pairing goes both ways. A pairing from before threads could be
  shared stays with sync until the person says otherwise.
- The person picks what comes over, by agent and one by one. Everything is on
  to begin with, so most press one button.
- Using both is the default. T3 Code's new threads show up here. New turns go
  there only after the person links the two, and only through T3 Code's own
  import, never into its database. A thread goes whole and once it is quiet,
  because each time makes a new one there. The older copy is archived, not
  deleted, and only when all that was said in it is here.
- One icon means the terminal app: it moves a thread there, and a click in the
  list brings it back. A plain shell is a line in the menu. A turn never moves:
  it ends in the app that runs it.
- What is unsent in a thread has one place while it moves between the two apps:
  `seats` in the workspace folder. Whoever sits there holds a lock and alone
  writes it. The system lets go of the lock when that app ends, however it ends.
- A message that may have reached another computer is never sent again by itself.
  The person says so. It goes away once it is seen there.
- Revoking a computer ends both directions here. Removing one ends only the use
  of it, and says so.
- Moving closes T3 Code first. It is asked to end, as by its own window, and is
  never killed.
- A thread card shows what T3 Code's does: device, branch, time or state, side
  threads, issues, pull request and agent, and our tasks. No model and no pane
  number.
- The device stands to the right of the project's name, always with its name.
  On a new thread a click there picks another computer. How far agents may go
  stands among the prompt's tools, named until the first message.
- What folds has an arrow that is always in view.
