# Learn a project convention

After the agent writes a release title the way you want it, open **Actions → Skills**.
Check the question and answer under **Latest exchange**. Choose **Suggest a
skill**, read the proposed instructions and choose **Save skill** or **Discard**.

For example, a good rule for a title like `Restore drafts (SYNC-24)` would be
“Use sentence case. End with the original issue ID in parentheses.” Discard any suggestion that includes issue details you don’t want to reuse.

Read the start of the proposed rule. P3 asks the model whether the next
task calls for the original words in a different format, a single answer
such as a label, or a more general response. For the first two it adds a
short output instruction to the proposal. You can see it before saving.
If the work needs an explanation or Markdown, discard a proposal that
would prevent that. P3 does not rewrite existing skills on upgrade.

In a new thread for the same project, type your next request. Under **Skills**,
choose **Add to draft**. The instructions appear above the request. You can
edit the whole draft, undo the insertion or send it with another provider.
Selecting a skill sends nothing.

## Change a rule

After an exchange that demonstrates a different convention, choose **Improve**
on the old rule. Compare the current and proposed versions. The proposal
replaces the whole rule. P3 retries once without the previous text when
a proposal fails validation or starts by copying the whole old rule and
then appends another sentence. The second proposal can keep the old rule
and add an instruction if the new example supports both. Check the two
versions before approving. A retry can leave out a requirement. Choose **Undo** and **Confirm undo** on a
saved revision to go back. Already sent messages and existing drafts stay as
they were.

The panel lists up to eight skills from the current project folder. P3 checks
the revision again when you use or change it. If a message, active project,
provider or revision changes during review, refresh and check the latest
exchange. Discard a stale proposal before requesting another.

## What stays local

P3 reads the last completed plain request and reply in the thread. It skips
edited or imported messages, attachments, quotes, turns with recorded issues
and text over 4,096 bytes for the request or 8,192 for the reply. The model
only sees the selected pair and, when improving a rule, the selected revision.
P3 uses the first model returned by `http://127.0.0.1:8082/v1/models` and posts
to `/v1/chat/completions` on the same host. The service needs to support
structured JSON output. Check the service and its logging policy before
using it with private material.

The proposal stays in the conversation database until saved or discarded.
The project knowledge store keeps the approved text and revision history.
The model can make mistakes or include private information. P3 rejects some
copied identifiers, verbatim examples and short numeric results absent
from the original request, but it cannot recognize every
secret. Review the draft again before sharing it with any provider.
Set `PBRAIN_LEARN=off` or `PBRAIN_RECORD=off` to disable proposals and
approval. The older `BS_LEARN` and `BS_RECORD` controls also work.

## Terminal and CLI

Use `/brain skill status --consent` in the terminal to see the latest reply ID
and saved revisions. Each operation needs explicit consent. For example,
with reply 42 and an existing skill named `release-titles` at revision 3,

```text
/brain skill propose 42 release-titles 3 --consent
```

Omit the name and revision for a new skill. Use the approve or discard
command shown in the review. To insert revision 4 into an empty terminal
draft, enter `/brain skill use release-titles 4 --consent`. To revert the
saved change, enter `/brain skill undo release-titles 4 --consent`.

For scripts use `p3code brain skill THREAD OPERATION ARGUMENTS --consent`.
The response is JSON. The `use` operation returns the draft prefix. P3
does not automatically run instructions or turn the text into an executable
Action.

## What changed on December 13

We ran 36 requests twice on each of two Omarchy builds. The first pass
started with the [previous build](browser-release-checks.json) and the
second started with the [updated build](installed-checks.json). The engine
and local Qwen4 model stayed the same. Each request got three new threads,
one for each way of asking. Each reply had to match the expected text.

| Measure | Previous | Updated |
| --- | ---: | ---: |
| Request only | 2/72 | 2/72 |
| Written instructions | 52/72 | 52/72 |
| Approved skill | 68/72 | 66/72 |
| Correct reply after Undo | 11/12 | 12/12 |
| Input tokens with approved skills | 8,624 | 7,376 |
| Output tokens with approved skills | 366 | 527 |
| Proposal input and output tokens | 11,719 | 9,905 |
| Median time with a skill | 550 ms | 530 ms |
| 95th percentile with a skill | 725 ms | 793 ms |

In the [three original projects](../tests/skill_transfer.py), the request
supplied the whole new rule. Approved skills went from 34 to 32 correct
answers out of 36. The updated build missed four release titles. Three
of those replies included extra commentary.

In the [three new projects](../tests/skill_changes.py), only one part of
the rule changed. Shelf labels switched separators, one build status
changed color and a contributor credit switched from a full given name
to an initial. The written control had the complete rule each time. Both
builds scored 34/36 with an approved skill. The updated build missed a
comma in two credits.

Written guidance used 5,204 input tokens on each build. Approved skills
still cost more. The updated build scored 35/36 and 31/36 in successive
passes. The previous build scored 33/36 and 35/36. This sample cannot
establish a consistent quality or speed advantage. Other tests ran on
the same machine. Review time and the cost of teaching and proposing a
rule are separate from the time to use it.

Run `bin/skill-results` to check the [raw observations](../website/skill-comparison.json),
including teaching corrections and retries. For a new comparison, put each
CLI beside its matching `pbraincode-engine` and supply an unused file.

```sh
python3 -B tests/skill_compare.py "$PREVIOUS_CLI" ~/.local/bin/p3code /tmp/skill-comparison.json
python3 -B tests/skill_outputs.py ~/.local/bin/p3code
```

## Reproduce the checks

Run `bin/skill-results` to score the [first](../website/skill-transfer-first.json),
[second](../website/skill-transfer.json), [third](../website/skill-transfer-third.json),
[fourth](../website/skill-transfer-fourth.json) and [fifth](../website/skill-transfer-fifth.json)
runs. Across 90 requests, the bare prompt matched 5 answers exactly, written
rules matched 78 and approved skills matched 72. Three of the four skill misses on the third
run added Markdown formatting. The third run used 2,333 input
tokens for skills and 1,337 for written rules. A first attempt at that run
timed out before finishing and was repeated in fresh projects.
On the fourth run, the approved revision kept the old seconds rule and
made the new minutes and seconds format conditional on a reminder. All
three new duration requests got the old format. The revised skill used
2,171 input tokens across the 18 trials. Written instructions used 1,337.
In the fifth run the learned rule missed four release titles. It got
all six duration answers right without triggering the retry. Restoring
an earlier revision succeeded in all 15 project checks across five
runs. The model followed the restored rule in ten.

For a new run use an empty output path and the same local model.

```sh
python3 -B tests/project_skills.py ~/.local/bin/p3code
python3 -B tests/terminal_learning.py ~/.local/bin/p3code
python3 -B tests/skill_transfer.py ~/.local/bin/p3code /tmp/project-skills.json
```

With a paired Mac available, `python3 -B tests/paired_skills.py mac` checks
transfer in both directions over SSH. The fixture uses temporary folders
and synthetic exchanges. An imported rule stays inactive until verified.
Receiving a new version while a local rule is active reports a conflict.
The [recorded check](paired-skills.json) binds both sides to installed
CLI and engine versions.

The [experiment](../tests/skill_transfer.py) creates separate projects for
release titles, support routing and formatting durations. Each project
changes conventions once. The first profile teaches from a correct answer.
If it fails, the harness records that answer and gives it one correction
with the expected output. The harness approves the returned text to measure
what the model wrote. It never edits that text. A second profile on the
same local model handles three unseen inputs per convention. Each call
starts a new thread. The order rotates between the bare request, the written
rule and the approved skill. The answer must match exactly. Each rollback
also gets one new call under the restored rule.

Elapsed times include local processes and model generation. Adding a skill
includes its lookup. The teaching and proposal calls are separate.
No human review time is included. The result measures short instructions on
one model. It cannot establish transfer between different models or the
quality of generated programs.

## Replay a conflicting revision

The [duration replay](skill-revision.json) isolates one failure from the fourth
run. The original rule required seconds. The revision copied that requirement
and reserved the new format for users who asked for it twice.

[The test](../tests/skill_revision.py) reuses the recorded proposals in two
temporary projects. It calls the local model for the revision retry and for
the answers after approval. It checks that the old rule stays active until
approval and that Undo restores it. The first build matched 0 of 3 answers.
The revision build matched 3 of 3. The retry adds one inference call when
reviewing a proposal. This replay is separate from the 90 fresh requests.

To repeat it on Omarchy, supply the CLI from each release alongside its
matching engine. Use an unused output path with the same local model.
The [previous](catalog-release-checks.json) and [revision](revision-release-checks.json)
records contain the binary digests.

```sh
python3 -B tests/skill_revision.py "$PRIOR_CLI" "$REVISION_CLI" /tmp/p3-rule.json
```
