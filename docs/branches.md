# Conversation branches

Open the pencil beside a message in a stopped or idle conversation. Pick
the outcome you want.

| Action | What happens |
| --- | --- |
| Save edit | Change the message in place. Later replies stay visible. Undo and Redo move through this message's edits. A new edit clears its redo history. |
| Save as branch | Copy the conversation through this message into a new thread. Keep the edited text there without sending anything. |
| Resend on branch | Copy the preceding conversation, then send the selected user prompt, with any edits, once in the new thread. |
| Regenerate on branch | Go back to the question that prompted the selected reply and send that question on a new branch. Save changes to the reply separately. |

Open the branch icon in the pane header to see the original conversation and
its descendants. Each branch identifies its source thread and message. Switch
back to the original to continue where you left off. A branch can have
branches of its own. Closing a pane keeps the conversation.

On iPhone, pair with control access. Use **Edit**, choose **Branch** or
the retry action, then **Branches** to switch. If a request is interrupted,
check the thread list before resending.

In the terminal press **Ctrl+E** and select a message. **Ctrl+U** undoes
an edit and **Ctrl+Y** redoes it in this list. Press **Enter** to start
editing. In the editor, **Ctrl+U** clears the text, **Ctrl+B** branches,
**Ctrl+S** retries and **Enter** saves in place. Open **Ctrl+K** and
choose **Conversation branches** to switch.

## Hand off a conversation

In the desktop model list, choose another enabled provider on an idle
top-level conversation and select **Hand off**. Or run
`p3code handoff THREAD PROVIDER [MODEL [EFFORT]]`. The CLI returns a
new thread ID. Inspect the branch before sending. The new provider
receives context only when you send a message. The context builder reads
up to 32 recent non-error messages, up to 32,768 characters per message
and up to 96 KiB total. A message larger than either limit keeps its
opening and its most recent text, with a notice in place of the omitted
middle. This also applies to ordinary follow-ups. The stored transcript
remains intact. Earlier attachments remain visible on the branch. The
next send includes files still in your draft. Reattach any earlier files
that the next provider should read.

The branch marks the move with T3 Code's context handoff row after the
last copied message: a swap icon, **Context handoff pending**, then the
model the conversation last used, an arrow and the model it moves to.
Until you send, choosing another provider in the model list moves the
same row (**Hand off to**), and choosing the provider it came from
(**Return to**) removes it, as switching back in T3's composer does. A
provider disabled in Settings shows no pending row. Once a send carries
the context, the row reads **Context handoff** and names every model
whose prompts the shared messages hold since the new provider last
answered, oldest first and comma separated. If that send fails, the
icon and label turn red until a later send gets an answer. Hover or
focus the label to see how many messages, KiB and files the send shared,
and after how many failed sends. Same-provider model or effort changes
show T3's short note under the prompt instead, such as `5.4 → 5.4 Mini`.
The terminal transcript shows the row as one line, with `failed` in
words because it has no color.

## Sent to the wrong thread

During the three-second countdown, use **Undo send** or Escape. A queued
follow-up can also be withdrawn while the provider keeps working.

After delivery, **Rewind** opens a new branch just before the last local
prompt. P3 Code sends nothing until you write again. If the turn is live,
**Stop and rewind** requests cancellation of that specific turn.

* **Desktop**. Use Rewind above the composer during a turn or beside the
  latest reply afterward.
* **Terminal**. Open Ctrl+K, type `rewind` and check the prompt before
  pressing Enter. The branch needs a free pane. The terminal can stop
  work it started in that pane.
* **iPhone**. Open **Branches** on the latest page with control access.
  Review the prompt, then tap **Rewind last turn** or **Stop and rewind**.
  The live control requires permission to stop the turn.

Return to the original conversation for your draft and paused follow-ups.
If another device changes the conversation while you choose, refresh
and review the prompt again. A provider may retain what it already
received. Use file history separately to review and restore local changes.

## Scope

Branches share project files. Returning to a conversation or undoing an
edit cannot undo a file write, a commit, a sent request or an earlier tool
call. A new run can spend credits and change files. Review local commands
such as `/brain` and `/github` in the composer before running them again.

The app copies messages and stored attachments through the fork point
and retains the project, folder, provider and selected model. The new
conversation has a fresh session. It inherits no running jobs, approvals,
delegation relationship or GitHub alert ownership. Its messages are a
snapshot. Later edits in either branch stay there. The agent still has
bounded context. Copying old prompts does not move them to the top of
the catalog. Sending or editing a prompt does.

## Command line

Use `tasto messages THREAD` to find a message ID. The examples below
use message 42 and thread 7. A branch prints the new thread ID. Resend
prints the ID on standard error and streams the response on standard output.

```sh
tasto branch 42
tasto branch 42 "Try a smaller change"
tasto resend 42
tasto branches 7
tasto undo 42
tasto redo 42
```

Pass the last thread ID as a second argument to `branches` to read the
next page of 100. The `origin`, `message`, `version` and `action` fields
describe each connection in the tree.

## Local file history

File history is off by default. Turn it on before a turn to record changes
in the project's current folders on this device. Review each file because
the interval may include edits by someone else. Restoring a file leaves the
conversation alone and never reruns a tool.

- On desktop, open **Conversation history** for one conversation or **Project
  changes** for the whole project. Choose **File history**, then **Turn on**.
  Select a file to see both versions and the action available for the
  current file. Use **All files** to go back.
- In the terminal, press **Ctrl+K** and select **File history**. Press **C**
  then **Enter** to change capture, **A** to switch scope or **Enter** on a
  file to inspect it. **Ctrl+U** undoes the file change and **Ctrl+Y** redoes
  it. Press **R** to check again after an outside edit. **Esc** goes back.
- On the command line, run `tasto recovery enable PROJECT`. Use separate
  project, thread and file IDs from the command output.

Both interactive clients show a bounded preview of the changed lines.
Binary files show size, permissions and a digest. Use `show` to read the
complete text for a lengthy change. Restoring always affects the whole file.

```sh
tasto recovery list THREAD
tasto recovery show FILE_ID
tasto recovery undo FILE_ID
tasto recovery redo FILE_ID
```

Undo restores the previous contents and mode. It removes a file created
during the turn. Redo reapplies that change. Both require the exact expected
version in the original project folder. Finish running turns first. The
Git index stays intact. New folders, commits and external actions are
outside this history.

The local database stores both versions of changed files. Git ignores,
common secret paths, symlinks, hard links and large files are skipped.
Other files can contain secrets. Limits are 2 MiB per file, 32,768 paths
and 64 MiB per scan, and 512 changes per turn. Inspect the warnings from
`list` for incomplete captures. Retention is up to 50 recorded turns
and 256 MiB per project. `tasto recovery disable PROJECT` stops recording.
`tasto recovery clear PROJECT --confirm` drops the saved versions for that
project and leaves its working files alone.
