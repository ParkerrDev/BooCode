# GitHub in pBrainCode

Open **GitHub** beside Changes or press Ctrl+J (Cmd+J on Mac). Select a
working folder first if a project contains several repositories. The
app reads the selected GitHub.com origin and uses the account authenticated
in `gh`. It accepts HTTPS and the standard GitHub SSH URL forms.

Choose **Pull requests** or **Issues** and filter by open, closed or all.
GitHub serves pages of 20. Issue pages skip pull requests, so even an
empty page can have a next page. **Back** restores the list and filter.
Pull requests include the head commit, file patches where available, checks,
reviews, inline comments, conversation and commits. **Insert link** adds the
canonical URL to the active draft. It leaves the draft unsent and excludes
GitHub text. Repository metadata, code and comments can contain untrusted
instructions.

**Create worktree** on the PR overview checks the head again and creates a
local review branch at that commit in a new project. The branch name uses
the PR number and the first ten characters of the commit. The original
checkout keeps its changes. This creates a local branch even for a fork.
It does not push a branch, execute a task, install dependencies or change
GitHub. Review files before running code.

**Route CI to thread** associates this PR with the active thread for an
[enabled Actions subscription](../README.md#github-actions-alerts). It
does not change GitHub notifications. The independent Actions worker only
uses GET requests. A commit owner takes priority over PR ownership.

## Linked items

With a thread selected, open an issue or PR and choose **Link to thread**.
Choose **Linked items** to reopen saved links or remove one. This list
can be read offline, even in a project with no GitHub origin. Saved
titles, state and UTC check times reflect the last successful link or
overview request. Open a saved issue or PR to refresh it, then return
to **Linked items**. A failed request leaves the previous observation
intact. Older links display **Open to check status** until their first
refresh. Refreshing one thread never refreshes the same URL in another.
A linked item opens read-only on GitHub. Use **Repository**
to work with the selected origin, create a worktree or publish a review.

Each thread can keep 256 local links, including items from other
GitHub.com repositories. Linking the same item again refreshes its title.
The list is local to this installation. Removing a link from one thread
does not change any other thread, the GitHub issue or CI ownership.
Desktop issue and PR creation from an existing thread also saves a link.
If GitHub confirmed creation but the link failed, link the URL manually.

In the terminal, run `/github links`. CLI examples for thread 12 follow.

```sh
pbraincode github link 12 https://github.com/OWNER/REPO/pull/17
pbraincode github link 12 https://github.com/OWNER/REPO/issues/42
pbraincode github links 12
pbraincode github linked 12 https://github.com/OWNER/REPO/pull/17
pbraincode github unlink 12 https://github.com/OWNER/REPO/issues/42
```

## Terminal

Use `/github help`, `/github pulls`, `/github issues closed 2`,
`/github pr 17`, `/github files 17` or `/github checks 17` in a pane.
The composer intercepts these read-only commands locally. Invalid queries
also stay local. Use the CLI to get JSON or specify an exact root.

```sh
pbraincode github 1 pulls open
pbraincode github 1 issues all 2
pbraincode github 1 issue 42
pbraincode github 1 pr 17 --folder "$PWD"
pbraincode github 1 files 17
pbraincode github 1 commits 17
pbraincode github 1 reviews 17
pbraincode github 1 inline 17
pbraincode github 1 comments 17
pbraincode github 1 checks 17
pbraincode github 1 worktree OWNER/REPO 17 HEAD_SHA
```

Replace the project, numbers, repository and full head hash. For a
multi-folder project append `--folder PATH` to any command.

## Publishing

The desktop provides explicit buttons for submitting an issue, a PR
between published branches, a comment, an approval or a request for
changes. The PR title is the first line of the description editor.
For merge, squash or rebase, type the displayed owner and repository,
then choose the final action. Review and merge requests compare the
displayed head to a fresh read. Reviews include that commit ID and merges
also pass the SHA to GitHub. A lost response may mean the operation
already succeeded. Inspect GitHub before trying again.

The CLI accepts exactly one action as JSON on stdin through
`pbraincode github PROJECT publish OWNER/REPO --confirm`. It sends no
automatic retries. To link a new issue or PR to a specific thread, add
`--thread ID` after `--confirm` and before any `--folder PATH`. Check the
`linked` field on the returned receipt. These are example inputs. Replace HEAD_SHA with the
full 40-character commit from the overview.

```jsonl
{"action":"issue","title":"Missing icon","body":"Reproduction steps"}
{"action":"pull","title":"Update icons","body":"Details","head":"topic","base":"master","draft":true}
{"action":"comment","number":17,"body":"Reviewed the latest changes."}
{"action":"review","number":17,"head":"HEAD_SHA","event":"REQUEST_CHANGES","body":"Please check the fallback.","comments":[{"path":"src/view.rs","side":"RIGHT","line":42,"body":"Handle an empty list."}]}
{"action":"merge","number":17,"head":"HEAD_SHA","method":"squash"}
```

Review events are `APPROVE`, `REQUEST_CHANGES` and `COMMENT`.
Review comments support `LEFT` and `RIGHT`. Merge methods are `merge`,
`squash` and `rebase`. The mock covers the requests and failure paths.
A controlled live write test is still outstanding.

## Parity checks

The [pinned T3 guide](https://github.com/pingdotgg/t3code/blob/3cc5aa270d81899ec1b9820df9de7791886d0f6f/docs/user/source-control.md)
and [installed and upstream inventory](t3-baseline.json) define the target.
Each row is part of A1. Passing one part leaves the rest open.

| ID | Exercised | Remaining acceptance test |
| --- | --- | --- |
| GH1 | GitHub.com origin discovery and CLI auth | In-app sign-in, cancellation, account and token selection, Enterprise hosts, access discovery, stars, lookup, clone and publish |
| GH2 | Local diffs, branches in new worktrees, PR creation request | Stage, commit, push, PR from a thread, writing conventions, branch history, stacked actions and conflicts |
| GH3 | PR and issue lists, state filters, paging, refresh, details | Search, sort, saved views, candidate filters, stats, live invalidation and stacked change breakdown |
| GH4 | Patches, commits, checks, reviews, comments, inline reads | Full file contents and side-by-side diff, viewed status sync and invalidation, activity timeline, comment edits, replies, reactions and resolution |
| GH5 | Manual publication, head checks and inline JSON review fixture | Live write assertions, local line drafts, stale draft recovery, labels, reviewer candidates and requests, title and body updates |
| GH6 | Three merge choices, mocked squash, refusal on stale head | Live merge methods, merge credits preference, auto-merge, fork workflow approval, revert PRs, bulk close and undo before submit |
| GH7 | Many-to-many PR and issue links, creation from threads, status refresh on open, explicit CI ownership and automatic failure delivery | External CLI association, background refresh, sync and review watches distinct from CI alerts |
| GH8 | PR checkout in an isolated desktop project | Resume that PR's worktree thread and verify branch updates, including mobile |
| GH9 | Issue overview and conversation, create and comment fixtures | Project bindings, templates, assignees, updates, edit comments, close, reopen, reactions and related PRs |
| GH10 | Open | Generate and rewrite ordered review guides in isolated read-only checkouts, customize instructions and ask about selected lines |
| GH11 | Open | Trusted remote read and write scopes, routing identity, offline phone lists, details, guides and diffs, reconnect conflicts |

The other T3 integrations, including issue trackers and other source
control hosts, remain in A1. See [the verification record](progress.md).
