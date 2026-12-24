<a id="github-in-pbraincode"></a>

# GitHub in P3 Code

## Pull requests and Issues

Press Ctrl+J (Cmd+J on Mac), the GitHub button in the toolbar or **Pull
requests** at the foot of the sidebar. **Issues** is beside it. Each page
lists the items of every project whose `origin` is on GitHub.com. Up to 60
repositories fit in one search and the page says when some are left out.

Search, sort and filter by state, involvement, author, label, draft, review,
checks or project. The people and labels offered come from the rows on
screen. Type a name to use another one. Save the current choices under
**Saved views**. Paste a GitHub address in the search field to open it.

An open pull request has a summary, a timeline and its code. Comment, reply
to or resolve a conversation, add line comments and send them as one review.
Merge, turn on auto-merge, mark ready, convert to draft, close, reopen,
revert or delete the branch where GitHub allows it. Approve, merge,
auto-merge, close, revert and branch deletion ask once more on the same
button. Merge and review carry the commit on screen, so GitHub refuses a
merge if the branch moved. Nothing is sent again by itself.

**Start thread** writes a request in a new thread of the matching project.
You read it and send it. **Check out** switches the project's folder with
`gh pr checkout`, or makes a worktree in a new project.

Pictures come from `avatars.githubusercontent.com` without an account or
token. Everything else goes through `gh`.

### Sign in

Open **Settings > Source control**. **Sign in** runs `gh auth login` and
shows its one-time code to copy and enter on GitHub. You can cancel, switch
between accounts and sign out. Signing out asks first. This is the sign-in
of `gh` itself, so it changes for every program on this computer. The token
stays with `gh`. P3 Code never reads it.

## One repository

Open **GitHub** beside Changes in the inspector. Select a working folder
first if a project contains several repositories. The app reads the selected GitHub.com origin and uses the account authenticated
in `gh`. It accepts HTTPS and the standard GitHub SSH URL forms.

Choose **Pull requests** or **Issues** and filter by open, closed or all.
GitHub serves pages of 20. Issue pages skip pull requests, so even an
empty page can have a next page. **Back** restores the list and filter.
Pull requests include the head commit, file patches where available, checks,
reviews, inline comments, conversation and commits. **Insert link** adds the
canonical URL to the active draft. It leaves the draft unsent and excludes
GitHub text. Repository metadata, code and comments can contain untrusted
instructions.

### Search and saved views

Open **Search & views** on either list. Enter words or a quoted phrase,
select shortcuts such as **Review requested** or **Assigned to me**, then
choose **Search**. Combine terms such as `author:@me label:"help wanted"`.
Use **Back** from a result to return to the same page and filters.

Choose a name and select **Save view** to keep the section, state, search
and sort on this device. The saved list belongs to the GitHub repository.
It is available in other checkouts of that repository. Select the view to
run it from the first page. The pencil lets you rename or change it, then
choose **Update view** or **Save as new**. The remove button asks first.
Reload if another window changed a view. Save up to 50 per repository.

Search accepts up to 200 characters. Available filters include `label:`,
`author:`, `assignee:`, `mentions:`, `involves:`, `no:label`,
`no:assignee` and `no:milestone`. For pull requests you can also use
`review-requested:@me`, `reviewed-by:`, `review:approved`,
`review:changes_requested`, `draft:false`, `status:failure`, `head:`,
`base:` or `is:merged` with **Closed** or **All**. P3 Code sets the
repository and item type from the selected list.

The default unfiltered list uses the repository endpoint. Searching or
choosing a sort uses [GitHub Search](https://docs.github.com/en/rest/search/search#search-issues-and-pull-requests).
P3 Code flags incomplete responses and limits navigation to the first 1,000
matches. Refine the filter or retry when the result is partial.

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
overview request or watch poll. Open a saved issue or PR to refresh it, then return
to **Linked items**. A failed request leaves the previous observation
intact. Older links display **Open to check status** until their first
refresh. Refreshing one thread never refreshes the same URL in another.
A linked item opens read-only on GitHub. Use **Repository**
to work with the selected origin, create a worktree or publish a review.

Each thread can keep 256 local links, including items from other
GitHub.com repositories. Linking the same item again refreshes its title.
Lists are local unless explicitly paired. Removing a link from one thread
does not change any other thread, the GitHub issue or CI ownership.
Desktop issue and PR creation from an existing thread also saves a link.
The standard Codex, Claude Code and OpenCode profiles can report a
successful `gh pr create` command. P3 Code checks the shell result in the
owning session. It pairs a Claude Bash call with its result and checks the
OpenCode shell exit code even when the tool reports completion.

P3 Code looks for one new GitHub.com PR URL on its own line. It can
distinguish some common preparations, including a push, an earlier
numbered PR lookup and a body passed by heredoc. Ambiguous output, failed
commands and pasted links do not qualify. P3 Code checks up to 16
distinct candidates per turn. It reads the PR number, head, title and
state from GitHub. Only the read may retry, once. Use the manual link
command for other shell scripts and custom text providers.

Creating a PR in either flow also routes Actions failures to that thread
if the same project has the repository enabled and the PR has no other
owner. Linking an existing item or receiving one from a paired device
leaves CI routing unchanged. If creation succeeds but verification fails,
link the URL manually and use **Route CI to thread** if needed.

In the terminal, run `/github links`. CLI examples for thread 12 follow.

```sh
p3code github link 12 https://github.com/OWNER/REPO/pull/17
p3code github link 12 https://github.com/OWNER/REPO/issues/42
p3code github links 12
p3code github linked 12 https://github.com/OWNER/REPO/pull/17
p3code github unlink 12 https://github.com/OWNER/REPO/issues/42
```

### Share linked items

In Settings, open Environments and GitHub links with the intended thread selected.
Offer its list to one sync device. On that device select a local thread, choose
the paired profile, find offers and confirm the matching code. Sync links
exchanges only the selected list. Regular profile sync includes joined lists.

```sh
p3code remote links offer DEVICE_ID THREAD
p3code remote links available PROFILE
p3code remote links join PROFILE THREAD CODE
p3code remote links sync PROFILE THREAD
p3code remote links list
p3code remote links stop CODE
```

The first exchange combines the two lists. Later exchanges keep additions and
remove previously shared links deleted on either side. Removing a PR also
clears its local watch and notices. Only canonical GitHub issue and PR URLs
cross the connection. They may disclose private repository names. Titles,
watch choices, sign-ins, messages and CI routing stay local. Refresh titles
on the receiving device. Stop on both ends to remove both bindings while
keeping existing links. Revoking a grant stops further exchanges. Each device
supports 64 lists. Reduce the union to 256 items before retrying a full list.

### Watch a pull request

Choose **Watch** beside an open PR in **Linked items**. P3 Code takes a
baseline with the current GitHub CLI account. It skips existing activity.
The reload button reads the saved state and latest notice. **Stop** clears
that watch and its notices while keeping the link. Unlinking also stops
the watch. Both work offline. Only a parent or independent thread can opt in.

```sh
p3code github watch 12 https://github.com/OWNER/REPO/pull/17
p3code github check-watches
p3code github updates 12
p3code github unwatch 12 https://github.com/OWNER/REPO/pull/17
```

The desktop, terminal, gateway and `p3code alerts watch` check for due
watches. Leave one running for background updates. Each watch is due two
minutes after its last read. A batch covers up to 32 subscriptions and
shares one read for the same PR. `check-watches` forces one batch.
Open `/github links` in a pane to see the latest state. The CLI
`updates` command lists up to 50 recent notices with UTC and delivery state.

A notice reports new failures, passing required checks, a new conflict,
leaving the merge queue, merge or closure, and new or edited comments and
reviews by others. The agent receives the canonical URL, head SHA and
a summary. P3 Code excludes titles, comment text and reviewer names.
A running standard Codex turn can receive updates immediately. The
standard Claude Code profile uses a [PostToolBatch hook](https://code.claude.com/docs/en/hooks)
in subscribed threads. It passes notices to the primary session after
tools finish and records delivery once the next model response starts.
If no tool runs or the turn stops before that response, the notice
stays queued. OpenCode and other single-input profiles receive queued
notices with the next prompt. Failed turns leave initial
notices queued. Watching never starts a paid turn, approves a change,
publishes to GitHub or changes your GitHub notifications. Actions failure
subscriptions and their delivery records remain independent.

Merge, closure, ten consecutive discussion-only updates or eight
consecutive failed reads stop a watch. A different GitHub login counts as
a failed read. Check `gh auth status` and start a new watch if necessary.
Restarting replaces the previous watch and clears its notices.
Watches are local to this installation. The [query](../src/github/watch/query.graphql)
covers up to 100 conversation comments, 100 reviews, 50 review threads
with ten comments each and 100 check contexts on the latest commit.
Partial results are marked. Updates outside these windows can be missed.
An incomplete check list cannot trigger a passing notice.

## Terminal

Use `/github help`, `/github pulls`, `/github issues closed 2`,
`/github pr 17`, `/github files 17` or `/github checks 17` in a pane.
Type `/github views` to see saved searches or `/github view 3 2` to
read the second page of view 3. You can also run a one-time search
with `/github pulls --sort updated --search review-requested:@me`.
The composer intercepts these read-only commands locally. Invalid queries
also stay local. Use the CLI to get JSON or specify an exact root.

```sh
p3code github 1 pulls open
p3code github 1 issues all 2
p3code github 1 pulls open --sort updated --search 'author:@me draft:false'
p3code github 1 save "My bugs" issues open --sort oldest --search 'assignee:@me label:bug'
p3code github 1 views
p3code github 1 view 3
p3code github 1 update 3 1 "My issues" issues all --search assignee:@me
p3code github 1 remove 3 2
p3code github 1 issue 42
p3code github 1 pr 17 --folder "$PWD"
p3code github 1 files 17
p3code github 1 commits 17
p3code github 1 reviews 17
p3code github 1 inline 17
p3code github 1 comments 17
p3code github 1 checks 17
p3code github 1 worktree OWNER/REPO 17 HEAD_SHA
```

Replace the project, numbers, repository and full head hash. For a
multi-folder project append `--folder PATH` to any command.
When changing or removing a local view, use the ID and current revision
returned by `views`. Put `--sort` before `--search`. Sort choices are
`default`, `updated`, `newest`, `oldest`, `comments` and `quietest`.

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
`p3code github PROJECT publish OWNER/REPO --confirm`. It sends no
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
| GH1 | GitHub.com origin discovery, CLI auth, in-app sign-in, cancellation, account switch and sign-out against a mocked `gh` | A live sign-in, token selection, Enterprise hosts, access discovery, stars, lookup, clone and publish |
| GH2 | Local diffs, branches in new worktrees, PR creation request | Stage, commit, push, PR from a thread, writing conventions, branch history, stacked actions and conflicts |
| GH3 | PR and issue lists across projects, state filters, readiness and size sorts, paging, refresh, details, scoped search, sort, saved views and match counts | Suggestions beyond the loaded rows, broader stats, live invalidation and stacked change breakdown |
| GH4 | Patches, commits, checks, reviews, comments, inline reads, mocked replies and resolution | Full file contents and side-by-side diff, viewed status sync and invalidation, activity timeline, comment edits and reactions |
| GH5 | Manual publication, head checks and inline JSON review fixture | Live write assertions, line drafts that survive a restart, stale draft recovery, labels, reviewer candidates and requests |
| GH6 | Three merge choices, mocked squash, refusal on stale head | Live merges, auto-merge and reverts, merge credits preference, fork workflow approval, bulk close and undo before submit |
| GH7 | Many-to-many PR and issue links, verified PR creation in Codex, Claude Code and OpenCode, status refresh on open, CI ownership, failure delivery, local review watches and paired link sync | Active OpenCode delivery, other provider events, complex shell scripts, watch sync, full pagination, background updates outside watched PRs, automatic agent wakes and settle lifecycle |
| GH8 | PR checkout in an isolated desktop project | Resume that PR's worktree thread and verify branch updates, including mobile |
| GH9 | Issue overview and conversation, create and comment fixtures | Project bindings, templates, assignee changes, comment edits, live close and reopen, reactions |
| GH10 | Open | Generate and rewrite ordered review guides in isolated read-only checkouts, customize instructions and ask about selected lines |
| GH11 | Open | Trusted remote read and write scopes, routing identity, offline phone lists, details, guides and diffs, reconnect conflicts |

The other T3 integrations, including issue trackers and other source
control hosts, remain in A1. See [the verification record](progress.md).
