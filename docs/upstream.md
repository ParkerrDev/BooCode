# Upstream reviews

Open **Upstream reviews** in the sidebar, press **Ctrl I** or run
`pbraincode upstream open` on the review host. Select a commit to see
the source link, model, recommendation, reasoning, risks, implementation
plan and tests. **Copy link** gives you the complete commit on GitHub.
**Latest** reloads the local list. Use **Older reviews** to page back.

**Approve port and push** is one decision for the displayed upstream
commit. It authorizes a coding agent to write a port, run checks and
publish the checked commit directly to `ParkerrDev/pBrainCode` on
`master`. No second confirmation follows. Choose **Decline** to close
the review without starting a job. Closing the view leaves it undecided.
A recommendation alone cannot authorize changes.

## What runs

The Omarchy review host checks the default branches of
[pingdotgg/t3code](https://github.com/pingdotgg/t3code) and
[herdrdev/herdr](https://github.com/herdrdev/herdr) every two minutes
after the previous pass finishes. It starts at the current tip of each.
Newly reachable commits on those branches are queued by repository and
full SHA. PR-only branches are outside this feed. A failed comparison
preserves the checkpoint. Divergent history and gaps over 3,200 commits
need inspection. The other feed can continue.

GitHub reads use `gh`. The reviewer sends the commit message, statistics
and a bounded sample of up to 12 patches to the first model advertised at
`http://127.0.0.1:8082/v1`. Each patch contributes up to 1,800 characters.
The reviewer has no execution tools. Long and binary diffs can be incomplete.
Treat the assessment as advice. Up to six commits are reviewed per pass.
Malformed replies and failed reads remain queued with backoff. An Omarchy
notification opens the review list. Reviews and approvals are local to
this host and separate from the Actions failure inbox.

## Installation and operation

Use one review host. It needs GitHub CLI read access, curl and a local
OpenAI-compatible chat service supporting JSON output. The approved
implementation stage needs a signed-in Codex CLI, Git push access to
the fork, Bubblewrap, the Rust toolchain and the cached dependencies
and proof kernel used by this repository's local CI.

```sh
bin/install
systemctl --user daemon-reload
systemctl --user enable --now pbraincode-upstream.service
pbraincode upstream list
journalctl --user -u pbraincode-upstream.service -n 20
```

Use `pbraincode upstream list BEFORE_ID` for older items. To queue a specific
commit from either repository, run `pbraincode upstream include REPO SHA`
with its full hash. This leaves the live checkpoint and prior decisions
intact. The foreground
alternatives are `pbraincode upstream watch` and a single read and review
pass with `pbraincode upstream check`. To pause automation, first let any
active job finish, then run
`systemctl --user disable --now pbraincode-upstream.service`.

## After approval

The worker clones the fork's published master into a separate directory
under `ports/ID/source` in the pBrainCode state directory. It supplies the
review and commit sample to a workspace-scoped coding agent. The agent may
use your configured account allowance. Uncommitted work in your ordinary
checkout stays untouched. The worker checks paths, stages changes, runs
[local CI](../bin/port-ci) without network access and verifies the tested
tree before committing. A normal Git push must succeed and the remote head
must match. The worker never force pushes.

A no-op, protected file, failed check or moved master stops publication.
Inspect `ports/ID/job.log` and the isolated checkout. A stopped or interrupted
job is never automatically replayed. Check GitHub before resolving an
uncertain push. The UI shows the result and commit link when available.
The runner handles source, tests and documentation in the supported
directories. Dependency, packaging and automation changes need manual
review. A successful push does not replace the running app or modify
the user's working copy.
