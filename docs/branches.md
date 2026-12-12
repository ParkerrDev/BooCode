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

Use `pbraincode messages THREAD` to find a message ID. The examples below
use message 42 and thread 7. A branch prints the new thread ID. Resend
prints the ID on standard error and streams the response on standard output.

```sh
pbraincode branch 42
pbraincode branch 42 "Try a smaller change"
pbraincode resend 42
pbraincode branches 7
pbraincode undo 42
pbraincode redo 42
```

Pass the last thread ID as a second argument to `branches` to read the
next page of 100. The `origin`, `message`, `version` and `action` fields
describe each connection in the tree.
