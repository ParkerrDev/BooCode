# Delegate work to another provider

In a desktop thread, choose **Delegate** (Ctrl+D or Cmd+D). Select **Recent
context** or **Task only**, optionally enter a new branch for an isolated
worktree, then select an enabled provider or account. The new pane opens
with an empty draft. Write the task and send it when ready.

The worktree starts at the selected folder's committed HEAD. Uncommitted
files stay in the original checkout. Select one folder before creating a
worktree in a multi-folder project. Leaving the branch blank shares files.
A worktree separates edits. Both agents still run as your OS user.

**Add reply to parent draft** appends the last successful child reply,
preserving any unsent text. Review it before sending. If the reply has
changed, reload it before collecting. In the terminal, Ctrl+D opens the
existing provider picker with shared files. Use the CLI for more options.

## CLI

```sh
pbraincode delegate 12 Reviewer --background --task-only --worktree review/cache "Review the cache"
pbraincode children 12
pbraincode permission 13
pbraincode deny 13 TICKET
pbraincode stop 13 TURN
pbraincode collect 12 14
```

Substitute actual parent, child, turn and ticket IDs. A running agent can
use `here` as its parent ID. Pass `-` as the prompt to read stdin, or use
`--` before literal text beginning with an option. Without `--background`
the command streams the reply and prints the child thread ID on stderr.
With it, the command returns the saved turn or final state. The child has
a separate process group. Look up a task after a lost response before
launching another copy.

`children PARENT [BEFORE]` returns up to 100 direct children with status,
workspace and history flags, active turn IDs, output byte samples, completed
tool counts, pending approvals and the latest successful reply ID. Running
counters are best effort. Only `collect PARENT CHILD` returns reply text.
It checks the parent and requires the latest turn to have succeeded.

A delegated process inherits selected runtime paths, locale, home and
recording preferences. Use an account profile to select its configuration.
A parent API key supplied by environment is not forwarded. This does not
isolate file access. Task-only delegation excludes the parent transcript.
Recent context is bounded to 32 recent messages and a byte limit. A later
edit excludes the changed parent message from future child requests.
Information already delivered to a provider can remain in its session.

## Hermes workflows

The December 12 expansion takes [Hermes Agent at 002cf07](https://github.com/NousResearch/hermes-agent/tree/002cf073f727b58a77ca8cf8959ea88270508f2f)
as a reference. These are acceptance checks under A1 and C3. The selection
prioritizes coding, retained context and working from multiple devices.

| ID | Current behavior | Open checks |
| --- | --- | --- |
| H1 | Parallel children, per-child provider and account, checkout and context selection, approval, stop and collection | Explicit per-child model, tool scope, cost and time budgets, reconnect after host failure |
| H2 | Searchable transcripts, recent context, editing and restored drafts | Safe retry and turn undo, long-session compression with citations and resumed state |
| H3 | Explicit pbrain skill and memory operations, staged imports and locally verified reusable actions | Reviewable skill proposals, curation and cross-provider discovery with conflicts and opt-outs |
| H4 | Local composer commands, model selection and usage meters | Command completion, per-project behavior profiles and historical usage insights |
| H5 | User service for workflow alerts | User-created recurring jobs, missed-run policy, delivery to the right thread and pause or revoke |
| H6 | Paired remote gateway with CLI and phone clients | Opt-in messaging adapters, scoped identities, replies, intervention and revocation |
| H7 | Local provider commands, MCP and controlled browser actions | Select local, SSH or sandboxed execution per task, verify tool permissions and recovery after disconnect |

No messaging account is connected by this feature. The remaining T3,
provider, sync and platform requirements stay in [the goal](goal.md).
