# Upstream reviews

Open **Upstream reviews** in the sidebar, press **Ctrl I** or run
`p3code upstream open` on the review host. Select a commit to see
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
p3code upstream list
journalctl --user -u pbraincode-upstream.service -n 20
```

Use `p3code upstream list BEFORE_ID` for older items. To queue a specific
commit from either repository, run `p3code upstream include REPO SHA`
with its full hash. This leaves the live checkpoint and prior decisions
intact. The foreground
alternatives are `p3code upstream watch` and a single read and review
pass with `p3code upstream check`. To pause automation, first let any
active job finish, then run
`systemctl --user disable --now pbraincode-upstream.service`.

### After a Linux update

The installer and the Linux update package check whether either running
watcher still holds the deleted CLI. They refresh only active P3 user
services at their standard paths, with the expected command and no
systemd overrides. Both old service names remain valid.

An active review, port, GitHub Actions poll or pull request poll can defer
its service's refresh. Run `~/.local/share/omarchycode/refresh-watchers`
when it finishes. The helper rechecks the running process while holding
both locks for that service. It releases them when that process exits so
the new one can poll immediately. It never accepts a review.

On Omarchy, build the release binaries, then run `bin/package-update`
and `bin/check-update`. The [test](../tests/watchers.py) runs isolated
copies of the CLI and substitutes a recording service manager. It checks
each lock, a different state directory, current and inactive processes,
custom units, the first poll and a repeat install. See the
[live check](watcher-checks.json) for the two services on strixy.

The Linux archive includes the lazy MCP proxy. The installer updates an
existing proxy in a P3 integration directory with its ownership marker.
The [upgrade test](../bin/check-update) runs a server in a temporary home,
withdraws a pending request and checks that the installer leaves a custom
symlink and an unmarked directory alone.

### Checking a recommendation against the clients

The reviewer sees a sample of the upstream patch. Check the proposed
local target before approving. For example, the phone has a composer
and no terminal emulator. Copying a soft-wrapped URL in an iOS terminal
would require a different screen.

The [December 13 comparison](upstream-replay.json) replayed 15 T3 changes
and one Herdr change. Each pair used the same saved commit sample and
model, once with the current instructions and once with a short
[description of the clients](../tests/review_platform.txt). Eight cases
informed the description. The other eight were held back. Selection
favored questionable platform assumptions. These results cannot estimate
overall accuracy. The description remains experimental.

| Change | Current instructions | With client details | Local assessment |
| --- | --- | --- | --- |
| iOS terminal selection | Adapt | Skip | Save the soft wrap and explicit newline test for a future terminal. |
| Two right-to-left label fixes | Adapt both | Adapt both | Inspect mixed Arabic and Latin project and provider names on each client. Test the actual label with its surrounding punctuation. |
| Long branch name | Adapt | Skip | First locate an equivalent commit dialog. |
| Trackpad pinch | Adapt | Skip | Confirm an image viewer accepts these gestures before proposing code. |
| Repeated bootstrap reads | Adapt | Adapt | Count actual requests per refresh. A phone message read does not refresh projects. |
| Legal page inset | Adapt | Skip | The suggested WebView property has no confirmed native target. |
| Long composer suggestion | Adapt | Adapt | Compare the narrowest editor and a long unbroken word. Check visible placeholder text separately from input. |
| Machine names, held back | Adapt | Adapt | The reviewer switched to project labels. Paired grants show scope and ID. Find the requested machine label before adapting. |
| Tapping during sync, held back | Adapt | Adapt | Verify which list actually refreshes while a finger is down. |
| Windows quoting, held back | Adapt | Skip | The requested clients do not launch Windows command scripts. |
| iOS usage chart, held back | Adapt | Skip | No matching SwiftUI chart bridge. Check native safe areas directly. |
| Idle repaints, held back | Adapt | Skip | The framework differs. Measure idle frame counts before ruling out an equivalent problem. |
| Scheduled task editor, held back | Adapt | Skip | No matching phone editor was shown. The review inferred absence across every client from incomplete evidence. |
| Shared mobile terminal, held back | Skip | Skip | No matching phone terminal. |
| Herdr preview documentation, held back | Skip | Skip | No client behavior changed in the sample. |

`python3 -B tests/review_architecture.py --check` validates the recorded
inputs and pair structure offline. On the original review host, use
`--verify-samples` to match the model, saved decisions and commit sample
hashes. To repeat the inference locally, use the following commands.
Only the comparison contains the hashes and recommendations. The four
temporary files also contain model prose. Outputs may vary between runs.

```sh
work=$(mktemp -d)
python3 -B tests/review_architecture.py --replay --baseline > "$work/tuning-baseline.jsonl"
python3 -B tests/review_architecture.py --replay > "$work/tuning-candidate.jsonl"
python3 -B tests/review_architecture.py --replay --holdout --baseline > "$work/holdout-baseline.jsonl"
python3 -B tests/review_architecture.py --replay --holdout > "$work/holdout-candidate.jsonl"
python3 -B tests/review_architecture.py --compare "$work"
```

### Four T3 reviews from December 13

The review host recommended adapting all four commits. These are the
local findings. All four decisions were still open when checked.

| Review | Recommendation for P3 Code |
| --- | --- |
| [353. Grok tool inputs](https://github.com/pingdotgg/t3code/commit/7a42ea8c947dc588d1511017b228758c2463ab39) | Skip as a fix for interrupted turns. The patch recovers arguments for an HTML preview. P3 tracks the outer call ID, status and final answer. Test rendering separately if we add that preview. |
| [350. Configurable swipes](https://github.com/pingdotgg/t3code/commit/12de944f251877f793000a0d6962b4332d08e8f1) | Defer until we test sideways gestures on the phone. Keep scrolling and expanding a family independent of stopping a child. A swipe alone should never cancel work. |
| [344. Keeping the host awake](https://github.com/pingdotgg/t3code/commit/d34f17949804498817131aa8bbdfcd7339d75b01) | Consider an opt-in setting. A child can outlive its parent. Test sleep after the last child exits, a crash and a detached server before enabling an automatic hold. |
| [360. Merging history pages](https://github.com/pingdotgg/t3code/commit/f16f82a2cf1a688481708e9d0a6d411e02ee6c61) | Skip for the phone. [The phone](../remote/phone/src/main.rs) replaces the visible page and keeps a stack of cursors. It has no equivalent interleaving step. Check other clients separately. |

The [offline test](../tests/grok_tool_inputs.py) sends the same tool
events three ways. It starts with the ordinary fixture, then adds a
nested HTML request under `arguments` or `tool_input`. It exercises the
gateway, CLI and terminal, including a restart with a waiting follow-up.
Run it from the checkout on each computer.

```sh
python3 -B tests/grok_tool_inputs.py ~/.local/bin/p3code
```

All three variants [passed on both computers](grok-turn-checks.json).
These tests check turn completion. They do not load the HTML or identify
the cause of the original interruption.

## After approval

The worker clones the fork's published master into a separate directory
under `ports/ID/source` in the P3 Code state directory. It supplies the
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
