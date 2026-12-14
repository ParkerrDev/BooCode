# Project Actions

## Teach a name format

Ask for a branch name, filename, identifier or release title. Put the phrase in
backticks, or put a colon between the kind of name and its input.

| First request | Reviewed reply | Second request | Reviewed reply |
| --- | --- | --- | --- |
| Branch name: Add Caching | `fix/add-caching` | Branch name: Save Drafts | `fix/save-drafts` |
| Filename: Weekly Report | `weekly_report.md` | Filename: Monthly Budget | `monthly_budget.md` |
| Identifier: Close Window | `closeWindow` | Identifier: Reopen Tab | `reopenTab` |
| Release title: UI-91 restore themes | `Restore themes (UI-91)` | Release title: PDF-37 fix printing | `Fix printing (PDF-37)` |

Open **Actions** on a completed reply. Check the input, output and
example transformation. Choose **Learn once** to review every reply.
**Learn until ready** checks up to eight more matching replies in the
same conversation. It stops when one format explains at least two
distinct inputs. If both inputs were single words, try two words next.
A change in capitalization or punctuation alone adds no evidence.

For the first row above, type `Branch name: Improve Search` in the
composer. **Review Action** fills in the phrase. **Run locally** returns
`fix/improve-search` and leaves the repository alone. No file, branch
or variable is created. This is text formatting, so check language
keywords and project conventions before using a name.

In the terminal, start with `/brain teach status --consent`. Use the
message number it prints. The terminal accepts these commands in the
composer. The CLI takes a thread number after the operation.

```text
/brain teach once MESSAGE --consent
/brain teach until-ready MESSAGE --consent
/brain teach stop --consent
/brain suggest Branch name: Improve Search --consent
/brain menu name Improve Search --consent
/brain pick MENU 1 --consent
/brain run Branch name: Improve Search --consent
p3code brain run 7 'Branch name: Improve Search' --consent
```

A suggestion previews the actual output. Use its ticket immediately.
Opening another menu replaces that ticket. The selector accepts one
listed digit or zero to skip. `consult` asks the local model to confirm
the choice. A mismatch ends the request without running the Action.

**Correcting a rule.** A reply with a different reproducible format
stops automatic learning. The previous rule remains available. Use
**Start a new rule** or `/brain teach restart MESSAGE REVISION --consent`
to replace the current rule with a candidate. Approve another example
before relying on it. In history, inspect the current revision and use
**Review undo in composer** or `/brain undo REVISION --consent` to
restore its parent. Repeat to walk back multiple revisions. History
keeps the earlier evidence. Replaying an old decision fails.

### Keep an issue key in a branch name

Start with `Branch name: CORE-45 Fix Cache` and review the reply
`fix/CORE-45-fix-cache`. A second pair such as `API-52 Add Tests` and
`fix/API-52-add-tests` confirms the rule. Try
`Branch name: P3-007 Retry API`. The result is `fix/P3-007-retry-api`.
It preserves the issue key, including the two leading zeros.

A branch rule can put the key last. Review `work/save_reply/DEV-301`
for `Branch name: DEV-301 Save Reply` and choose **Start a new rule**.
Confirm the new convention with `WEB-5 Reload Page` and
`work/reload_page/WEB-5`. The same request now gives
`work/retry_api/P3-007`. Undo the confirmation to pause replay. Undo
the replacement to restore the previous active rule. A pending review
from either superseded revision expires.

The [issue formatter](../src/brain/naming/program/ticket.rs) accepts
a leading key of 2 to 12 uppercase ASCII letters or digits, starting
with a letter, then a hyphen and 1 to 9 digits. A space separates it
from the title. A second key, a missing title or an invalid key skips
this format. The title must start and end with a letter or digit and
contain at least one letter. Hyphenated terms that look like another
issue, including `build-23`, also cause a skip.

The key and the normalized title must both vary across examples.
The rule stores their hashes separately. It learns a directory prefix,
the position of the key, the separator and the title style. The key
and title can be separated by a slash, hyphen, dot or underscore.
Older plain rules keep their behavior. Each folder has one current
rule per kind of name.

[Read the two-run comparison](branch-actions.md) or run
`python3 -B tests/branch_actions.py ~/.local/bin/p3code` offline.

### Keep an issue key in a release title

Teach the two titles above in the same project. Open **Actions** and choose
**Release title**. Try `P3-007 retry API`. The preview shows
`Retry API (P3-007)`. Choose **Run locally** or use the terminal.

```text
/brain suggest Write a release title for P3-007 retry API --consent
/brain run Release title: P3-007 retry API --consent
```

To move the issue ID to the front, review a new reply such as
`[IOS-14] Edit drafts`. Choose **Start a new rule** and confirm a second
distinct ID and title in the same format. Undo both approvals to restore
the original. With all four formats active, a name menu can offer four
choices. Use the number in the current preview.

The [title rule](../src/brain/naming/program/release.rs) can put one
issue ID first or last, bare or in parentheses or square brackets. It
keeps the original spelling or capitalizes the first character. Include
a lowercase initial in a teaching example to distinguish those options.
Repeated issue IDs or normalized titles do not count as independent
examples. Use single spaces, omit the final period and put a literal title
in backticks if it includes a phrase like “and publish”. An unquoted
follow-up can look like part of the title. Review the preview.

[Try both formats](../website/index.html#title-demo) and
[inspect the replies and timings](release-titles.md).

### Limits

The Rust [learner](../src/brain/naming/program.rs) tests
lowercase, uppercase, capitalized words and lower camel case with
compatible separators. It learns fixed prefixes and suffixes of up to
32 bytes each. It intersects candidate rules from whole replies and
stores normalized input hashes in the rule record. A provider can wrap
a single name in backticks or bold Markdown. Explanations and unrelated text do not qualify.
The original messages still follow normal conversation storage. Rules
stay in the local project folder's history. Word insertion, deletion,
translation and singularization are outside this grammar.

The [installed test](../tests/action_naming.py) checks the output, call
log, project files and recorded revisions. [Local model trials](../tests/naming_model.py)
use a separate new thread per answer and a stated project convention.
Only answers that match a prewritten reference qualify as training
examples in that benchmark. A person makes that decision in the app.

## Decisions, December 12

1. Give the host one typed description of the operation and its inputs.
   `src/run.rs` marked evidence with SQL pattern matching. `src/brain.rs`
   accepted a single file and reconstructed the provider prompt separately.
   The bundled engine at `7f7e202` also supports sums across two files and
   line counts with a literal filter. Each accepted example must match the
   latest unedited request and answer exactly. Both the host and the engine
   check the result independently.
2. Resolve project files from an open directory, one component at a time.
   The host checked paths before reopening them and allowed hidden files
   that the engine would reject. A rejected observation could consume the
   user's example before it reached the engine.
3. Bind a short selection to a preview. The old `run` command requires a
   complete request. A bare index into a changing list can silently choose a
   different Action. Save one expiring menu per thread, with explicit
   inputs and current revisions, then consume its ID once. The host chooses
   the shape, validates the number and supplies the selected text. No model
   output or pasted shell command has permission to execute.
4. Keep the review and execution paths local. A missing Action should
   explain how to teach it. A changed menu should ask for a fresh preview.
   Neither case should start a provider. Desktop and terminal composers
   handle local commands before dispatch. The shared provider entry point
   rejects them too, including through CLI send and remote requests.

## Teach a count

### From a conversation

Ask **How many lines are in a.txt?** in a conversation with one working
folder. When the answer is a decimal number, open **Actions**. The preview
shows the count, filename and answer. Opening it sends no example.
**Learn once** checks the answer against the file and submits one example
to the local engine. **Learn until ready** does that and checks up to
eight more matching replies. Try **How many lines does b.txt have?**
A second verified file can activate the count. Run it from a new draft
with **Review Action** and **Run locally**.

Type `/brain teach status --consent` in either composer. From a shell,
replace 7 with the thread and 18 with the returned `example.message`.
The approval applies to that exact reply. Use `once` in place of
`until-ready` to review each example yourself.

```sh
p3code brain teach 7 status --consent
p3code brain teach 7 until-ready 18 --consent
```

**Stop learning** or `/brain teach stop --consent` ends future checks.
Stopping during an agent turn leaves the turn running. It cannot recall
an example already sent to the engine. Use the history to review or undo
a learned revision. Learning also stops on promotion, a failed recount
or a changed candidate. The budget survives an app restart. A failed
agent turn contributes no example. The next successful reply can still
qualify.

The [host](../src/brain/learning.rs) binds the decision to this computer,
conversation, selected folder, provider configuration, model settings and
edit history. It excludes attachments, quotes, delegated turns, inbox
alerts, failed tools and BrainShell. Choose a single working folder for a
multi-root project. The engine receives only the normalized count, typed
inputs, provider name and checked answer. A local message link is consumed
before submitting the example. A lost response requires a history review.
Setting `PBRAIN_LEARN=off` or `PBRAIN_RECORD=off` prevents learning.

### Check the installed commands

Run these in the checkout. They use temporary homes, a counted test
provider and the installed engine. The second test starts a terminal
session. The third drops replies after the engine writes its records.

```sh
python3 tests/action_learning.py ~/.local/bin/p3code --trials 20
python3 -B tests/terminal_learning.py ~/.local/bin/p3code
python3 -B tests/action_learning_recovery.py ~/.local/bin/p3code
```

See the [installed measurements](action-learning-checks.json) for the
build hashes and [progress](progress.md#actions-from-completed-replies-december-12)
for timings and limits.

### Explicit inputs

Ask a provider that can read the selected project and returns a decimal
number. Use an idle conversation. For a two-file total, send each plain
request, then use its local command after the answer arrives.

```text
total words in intro.txt and notes.txt
/brain observe words intro.txt and notes.txt --consent
total words in summary.txt and changes.txt
/brain observe words summary.txt and changes.txt --consent
```

For a filter, vary the word and the file.

```text
count lines containing ERROR in build.log
/brain observe lines build.log containing ERROR --consent
count lines containing WARN in test.log
/brain observe lines test.log containing WARN --consent
```

Each input must vary across verified examples. Reusing the same word in
every example keeps the filter in candidate status. The local command
shares the provider name, exact request, expected answer and typed file
operations with the local engine. It never shares a transcript. File
contents stay within the local checks. The provider used for the original
request still has its normal permissions.

Files must be regular, visible project files containing UTF-8 text up to
8 MiB each. Use relative names with letters, digits, dots, underscores,
hyphens and folder separators. A literal filter uses up to 96 ASCII
letters, digits, dots, underscores or hyphens and cannot start with a dot.
Matching is case sensitive. Several matches on one line count once.

## Ask for a count

Type **How many words are in release.md?** in an idle desktop pane. Choose
**Review Action** above your question. Check the folder, inputs and revision.
**Run locally** reads the current file. The result shows the answer, Action
revision and model tokens used. Closing the panel leaves the draft in place.
Pressing Enter in the composer still sends an ordinary prompt to the agent.
Queued messages, quotes, attachments and organizer requests hide the shortcut.

The hint checks the shape of the question as you type. It uses no model and
reads no files. Opening the panel checks for a verified Action in this folder.
If you have yet to teach it, the draft stays put. The desktop rechecks
the folder, provider, reviewed inputs and active revision before running.
It saves both your question and the expanded request in the prompt catalog.

You can also request a preview from the desktop or terminal.

```text
/brain suggest How many words are in release.md? --consent
/brain suggest Total lines across src/lib.rs and src/main.rs --consent
/brain suggest Count lines in build.log containing ERROR --consent
```

For the CLI, use `p3code brain suggest 7 'How many words are in release.md?' --consent`.
Check the returned request and use the menu ID and number as described below.
Only that number and zero are valid for this preview. A skipped request has no ID.
Use one English question, relative file names and an explicit unit. Put backticks
around names without a dot or slash. README, LICENSE and Makefile work directly.
Conversions, separate results per file, regexes and compound tasks need other tools.

Replacing `suggest` with `consult` asks the local model on port 8082 to
confirm a match. This sends the question, including its names and literal,
and numbered labels to that model. The model receives no file contents.
A disagreement, extra text, incomplete answer, error or timeout leaves the
request unselected. Execution always needs a separate decision.

### Examples of complete requests

The same learned count can answer different questions. These are
examples of the requests a verified rule can handle.

| Request | Local operation |
| --- | --- |
| How many lines in build.log contain ERROR? | Count each matching line once, even if the text occurs twice. |
| How many bytes are in old.txt and new.txt together? | Add the two UTF-8 byte lengths. |
| Can you please give me the word count of the file release.md? | Count the words in that file. |
| How many lines in build.log contain ERROR twice? | Skip. The rule has no occurrence limit. |
| Count distinct words across old.txt and new.txt. | Skip. The rule cannot remove duplicates. |

The [parser](../src/brain/intent.rs) reads at most 30 words, accepts
one complete operation and keeps file paths and filter text in their
original case. Review the exact request before running it. A match
checks the question against a grammar. It cannot tell whether you
meant to name a different file.

Run `python3 -B tests/action_requests.py "$HOME/.local/bin/p3code"`
to exercise the seven counts in a disposable project. The test teaches
each one from two examples and removes the fixture provider. Then it
checks the selected operation, arguments, output and requests that
must be declined. A model never sees the follow-up questions.

## Repeat locally

In **Actions**, choose a verified Action and fill in its file names or
filter. **Run locally** uses an empty composer. **Insert into prompt**
adds an editable request to the current draft and leaves it unsent.

A direct request also works in either composer.

```text
/brain run total words in draft.txt and changes.txt --consent
/brain run count lines containing TODO in src/lib.rs --consent
```

## Choose by number

Open a menu with one file, a pair of files or a filter. In the CLI use
the thread ID after the operation. These examples use thread 7.

```sh
p3code brain menu 7 draft.txt and changes.txt --consent
```

The JSON contains a local menu ID, the full choices for inspection and a
short `selector` string. The selector omits paths, filter values and IDs.
For example, if both totals have been learned, the selector can read

```text
0 skip
1 total lines
2 total words
```

Use the number in the current list. Substitute the returned ID for MENU.

```sh
p3code brain pick 7 MENU 2 --consent
```

In a composer the equivalent commands are `/brain menu draft.txt and
changes.txt --consent` and `/brain pick MENU 2 --consent`. Picking zero
closes the menu without reading the project files. The host accepts one
ASCII digit. It never interprets model output as a command. An integration
can request a digit from a selector and keep the decision to grant the
read separate. A digit's token count depends on the tokenizer.

A preview lists active and optimized counts only. Empty results have no
menu ID. The local workspace keeps at most one menu per thread and saves
the input names in its SQLite database. Opening a new menu removes expired
entries and replaces the prior menu for that thread. The ID expires after
five minutes. A selection consumes it before checking current choices and
running the count. If another turn arrives or the project folder, account
or listed revisions change, request a fresh preview. A concurrent revision change during an
engine read discards the result. Counts use the current contents of the
named files. A successful selection saves the expanded request in the
prompt catalog.

### Fix a failed count

If a file moved, open **Actions** again. The original draft stays in the
composer. Change the file name, choose **Update draft** and check the
request. Undo restores your original wording. **Run locally** runs the
new request. If the file came back at the old location, choose **Retry
locally** to use the same inputs.

The CLI keeps the same distinction between reviewing and running.
For a failed count, `brain suggest` and `brain consult` return
`selected: 0`, the affected number as `retry` and the number of failures
as `failed_attempts`. Reviewing this request skips the model and the file
read. To try it again, use `brain pick` with the new menu ID and the
retry number. In a full menu, `retry` maps choice numbers to failure
counts. Those choices stay visible for review and drop out of the short
list sent to the selector.

P3 compares the engine's revision and answer with a separate count
of the current file contents. The verifier accepts up to 8 MiB of UTF-8
text per file and refuses symlinks. A file change between the reads
can make a correct earlier result fail this check. Verify the file and
retry. There is no automatic retry or message to the provider.

A successful retry clears the warning for that exact request. Changing a
path leaves the old warning in place. Rephrasing a request that resolves
to the same count keeps the warning. Each conversation remembers up to
64 unresolved inputs. The counter stops at 255. The failure table stores
a digest of the project root, provider, revision and canonical request
along with the conversation ID and counter. Menus and the prompt catalog
still store text. Disabling learning stops new failure records.

Run `bin/retry-results` to check the [recorded samples](action-retry-checks.json).
To collect five fresh projects on a machine, choose a new output file.

```sh
python3 -B tests/action_failures.py "$HOME/.local/bin/p3code" --output "$new_file"
```

For a fresh comparison, use two P3 binaries with the same compatible
count engine. Pick a new output file. The command runs the same 164
requests in both orders three times and verifies every choice and answer.
The [recorded comparison](../website/retry-paired.json) uses the
[earlier](pre-retry-checks.json) and [installed](installed-checks.json)
Omarchy builds. Each timed execution includes process startup.

```sh
bin/retry-results --compare "$previous_cli" "$HOME/.local/bin/p3code" \
  "$HOME/.local/bin/pbraincode-engine" "$new_file"
```

### What P3 Code learns from a choice

When the same Action comes up again, `/brain suggest` and
`/brain consult` show how often you picked it in this thread.
For example, four picks and one skip show **Picked 4 of 5 times in
this thread** and **Estimated pick rate 71%**. The CLI includes those
values in `history` as `picked`, `skipped` and `estimated_pick_percent`.

Only a one-choice preview with a valid ticket counts. Choosing the
listed number counts as a pick once P3 rechecks the menu. It still
counts if the file read then fails. Choosing 0 counts as a skip.
Closing the preview, using an expired ticket, sending an unrelated
request, picking from the full menu and running an Action directly
leave this history alone. P3 continues to require review even after
many picks. The estimate describes selection behavior. Verify the
inputs and output separately.

The [estimator](../src/brain/decisions.rs) uses the most recent
64 explicit decisions in this thread. It groups them by folder path,
provider, Action, revision and selection mode. It stores the thread ID,
a hash of the group and the decision locally. The history table
contains no prompt, file name or result. It stays on this device.
P3 shows counts first. At five decisions for a group, it adds one
hypothetical pick and one hypothetical skip and rounds to a whole
percentage. This keeps a short streak from yielding 0% or 100%.
The [replay test](../tests/action_choices.py) checks expiration,
concurrent decisions, switching conversations and the history limit.

### How quickly the estimate changes

[Five scripted histories](../bin/bench-choices) each started in a
disposable project with two verified count examples. The CLI suggested
one Action, exposed its estimate and then received a pick or a skip.
Each history ran 128 times on [Linux](choices-linux.json) and
[macOS](choices-mac.json). The counter fixture saw only the two
teaching requests. Neither platform issued estimates before the
sixth choice. All 615 issued percentages matched across the builds.

The scores below are mean squared probability errors. For example,
a 71% forecast followed by a pick contributes (0.71 minus 1) squared.
Each row averages 123 predictions. Lower is better. Last 8 and All use
the same smoothing and rounding on a shorter or longer history.
The fixed forecast always predicts 50%. All alternatives use only
decisions that precede the one being scored.

| Next choice | P3, last 64 | Fixed 50% | Last 8 | All |
| --- | ---: | ---: | ---: | ---: |
| Frequent picks | 0.0866 | 0.2500 | 0.0915 | 0.0849 |
| Rare picks | 0.1061 | 0.2500 | 0.1113 | 0.1056 |
| Even odds | 0.2542 | 0.2500 | 0.2685 | 0.2554 |
| Alternating picks and skips | 0.2551 | 0.2500 | 0.2511 | 0.2565 |
| Frequent, then rare | 0.1953 | 0.2500 | 0.1002 | 0.2559 |

For repeatability the script takes the first byte of SHA-256 of
`P3 picks i`, substituting the zero-based index for `i`. It picks
below 224, 32 or 128 in the frequent, rare and even cases. The
change at choice 65 switches from 224 to 32. The alternating case
starts with a skip. The five scripts share inputs. They do not
represent five independent samples of user behavior.

The shorter history adapted faster after the change. A fixed 50%
forecast beat the current estimator for alternating choices and even
odds. This experiment measures scripted preference changes only.
Calibration with new tasks and real choices is still open.

To check the archived predictions, run `bin/bench-choices`.
To measure another binary, use a new output path on each machine.
The [installed build](installed-checks.json) records the current hashes.
The [original trial](choice-checks.json) links to the December 12 samples.

```sh
bin/bench-choices --measure "$HOME/.local/bin/p3code" --output "$new_file"
```

## What the digit costs

On December 12 the [local comparison](../bin/bench-actions) used the
installed Linux release and Qwen4-35B-A3B Geode Q4I on strixy.
The [raw results](../website/measurements.json) are under `selector`.
Each format saw the same 32 new requests. Sixteen asked for supported
counts and 16 required a skip. Inputs were already bound. This measures
selection, with no credit for inferring paths or extracting arguments.

| Measure | Number | Full command |
| --- | ---: | ---: |
| Supported operations chosen correctly | 16/16 | 16/16 |
| Correct skips | 11/16 | 13/16 |
| Wrong choices on unsupported inputs | 5 | 2 |
| Invalid responses | 0 | 1 |
| Input tokens | 4,312 | 5,044 |
| Output tokens | 64 | 280 |
| Median menu creation | 13.45 ms | 12.60 ms |
| Median model request | 445.26 ms | 496.78 ms |
| Median dispatch for a valid count | 17.82 ms | 17.10 ms |
| Median sum of the three stages per trial | 477.48 ms | 529.00 ms |

The server reported two completion tokens for each digit. The combined
token reduction was 17.8%. The number selector chose byte counts for a
longest-line query, kilobytes, words per line and a difference between two
file sizes. It chose a line count when asked to list line numbers. All
five mistakes would have produced a misleading answer. Keep a person in
control of the read. A single digit does not establish confidence.

The driver executed only independently verified selections, consuming
all other menus with zero. Wrong selections count as errors, even when
the driver skipped execution. Dispatch includes a fresh CLI, stored
menu validation, the engine and a local read or skip. The end-to-end
figure includes both counts and skips. A separate exact request for
each of the 16 supported operations returned the verified answer without
any model tokens. Median CLI time was 10.97 ms including process startup.
This is a different measurement from timing an in-process lookup.

To reproduce, run the loopback model on port 8082 and use
`bin/bench-actions target/release/omarchycode --local`. The fixture
teaches seven operations from two examples apiece, then removes the
teaching provider. It warms each format once, alternates their order
and uses temperature zero, thinking disabled and a 48-token cap. A full
command must match a listed entry exactly. The numbered form uses the
actual selector printed by the host. Neither accepts truncated output.
Only synthetic questions and choices go to the local model.

The first development pass got 19/32 numbered and 13/32 full-command
decisions right. The model sometimes tried to solve the request itself.
The revised prompt separates the request from the options and states
that the inputs are already bound. Use `--development` to exercise the
original question set with the current prompt. The table uses a separate
set of phrasings. Use new examples to check future revisions.

## Finding the inputs

The [routing test](../bin/bench-routing) adds 40 synthetic prompts with
new wording, half supported. We wrote these cases after the initial grammar.
They exercise the same seven operations as the development set. The
[data](../website/measurements.json) under `routing.first` preserve the first
run, before we expanded the grammar to cover three misses.

| First run | Counts found | Correct skips | Model calls | Total tokens | Median successful count |
| --- | ---: | ---: | ---: | ---: | ---: |
| Local grammar | 17/20 | 20/20 | 0 | 0 | 25.82 ms |
| Grammar with model confirmation | 17/20 | 20/20 | 17 | 2,291 | 438.52 ms |
| Model with inputs supplied | 20/20 | 7/20 | 40 | 5,428 | 105.65 ms |

The grammar had to recover paths and literal filters from the request.
The model alone started from an already bound menu. The driver rotated
method order and withheld execution on a mismatch. Credit required the
expected operation, inputs and result, or a valid zero for a skip.
The last column includes CLI startup, selection, validation, dispatch and
local reads, excluding the time a person spends reviewing a choice. It
uses successful counts only, so the sample sizes differ. This is a
single-machine test with warm caches and variable load.

The original misses were short unit questions, a combined byte total and
a filter phrased as “How many lines of report.log include ERROR?” After
adding these forms, both local methods passed 40/40 on the repeat.
The unguarded model selected 16 unsupported operations on that run.
The `routing.regression` rows show the rerun, including the second model
result. The repeated prompts measure regression coverage. To measure
generalization again, use a new set with independently supplied wording.

Run `bin/bench-routing target/release/omarchycode --local` with the same
loopback model. Omit `--local` for grammar alone. The model sees synthetic
prompts at temperature zero with thinking disabled. The original numbered
selector allows 48 output tokens and confirmation allows eight. Both
require a complete single digit. Observed replies used two tokens each
including the stop token. No unattended execution is enabled.

## Verification

Run `cargo test --locked -p omarchycode --lib brain::` and
`cargo test --locked -p omarchycode-desktop actions::` for the
typed input, menu and Rune interaction checks. Build the CLI and run
`bin/check-knowledge target/debug/omarchycode` with the packaged engine
or the pinned pbrain executable on PATH. It uses temporary homes, removes
the test provider before replay, and checks stale menus, thread isolation,
expiry, single use, changing both inputs and zero model tokens.

The count interface covers read-only counts. Ranking by calibrated task correctness,
unattended execution, sharing composite Actions and learning arbitrary
scripts remain outside this implementation.

### Results from December 12

The [164 requests and exact answers](../website/action-requests.json)
come from three suites with 104 cases, a new set of 36 and a set of
24 that mix the phrasing with different units and qualifiers. The
previous CLI got 48 counts right. It declined the other 34. The
revised releases got all 82 right on Omarchy and macOS. Every version
declined all 82 requests outside the supported operations. We used
these cases to change the grammar. These scores cannot predict accuracy
on a new project's questions.

### Paired regression timing

Use two independent projects per group on the same computer, one
for each release. Give both the same engine executable. Alternate
which build goes first on every request, then reverse the starting
order in group two. Include the CLI process and database work in
each timing. Keep every trial. Compare checks for the same answer
separately from decisions to skip. For the matched counts compare
selection and redeeming the ticket separately. Report median and
nearest-rank p95 for each group. A timing win requires both to be
lower in both groups. Exclude additional successful counts from the
speed comparison because the older version did less work.

| Group and task | Earlier median | Revised median | Earlier p95 | Revised p95 |
| --- | ---: | ---: | ---: | ---: |
| 1 · Select | 11.65 | 12.01 | 31.87 | 30.30 |
| 1 · Redeem | 16.11 | 15.16 | 38.52 | 36.64 |
| 1 · Skip | 7.31 | 6.91 | 13.49 | 14.41 |
| 2 · Select | 12.15 | 11.62 | 26.22 | 33.43 |
| 2 · Redeem | 15.16 | 15.45 | 32.78 | 35.14 |
| 2 · Skip | 5.92 | 6.17 | 12.20 | 11.66 |

All times in milliseconds. No task met the speed criterion across both
groups. Each group includes 48 matched selections, 48 redemptions and
82 matched skips per build. The [raw records](../website/paired-requests.json)
use the order of the request suites and store the chosen digit, selection
time and optional redemption time in microseconds. The first key in
each pair identifies which version ran first. Other benchmarks ran on
the machine at the same time.

```sh
bin/bench-requests "$previous_cli" "$revised_cli" "$engine" "$new_file"
bin/request-results
```

The [validator](../bin/request-results) reconstructs the input files'
expected line, word and UTF-8 byte totals, checks the order, rejects
missing decisions and verifies [build and sample digests](request-checks.json).
