# Project release titles

Try the [interactive example](../website/index.html#title-demo) or
[teach a project rule](action-language.md#keep-an-issue-key-in-a-release-title).
Two approved replies can teach the position of an issue key, its punctuation
and whether to capitalize the first character. A project can keep this rule
alongside a branch rule for the same issue.

## What changed

Four title answers missed in the earlier [project skill trial](project-skills.md).
A written instruction still leaves the choice of words to a provider. For projects
that only need formatting, the [local rule](../src/brain/naming/program/release.rs)
copies both fields from the request. It cannot invent a different issue key.
A rule does not activate until distinct examples agree on one transformation.
If a review changes the convention, older menus expire. Undo restores the
previous revisions in order.

Choosing a local Action is explicit. Sending an ordinary chat message still
runs the selected provider. An unfamiliar input yields no local suggestion.
The rule cannot summarize a change or decide what a release should say.

## Omarchy, December 13

Two fresh projects each used the same eight new titles under two conventions.
Each request started with “Write a release title for”. We compared the whole
trimmed reply to a fixed answer. The 32 observations include repeated titles.

| Path | Exact | Input tokens | Output tokens | Median | p95 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Ask Qwen | 28/32 | 3,732 | 325 | 483.40 ms | 526.23 ms |
| Preview and pick | 32/32 | 0 | 0 | 14.40 ms | 17.53 ms |
| Run locally | 32/32 | 0 | 0 | 5.02 ms | 7.11 ms |

Qwen4 35B Geode Q4I ran locally at temperature zero with thinking disabled.
Each new thread received the convention and a worked example. The model
copied the example ID instead of CORE-76 twice, translated a French title
and added a Markdown heading. Both runs returned 14 exact titles out of 16.

An [initial trial](../website/titles.json) with only the convention returned
one usable example in four requests and used 321 tokens. We added a worked
example and an explicit instruction to copy the words before testing either
path on the eight titles. Teaching then took eight replies across both
projects and formats, with 924 input tokens and 72 output tokens.
Both projects rejected all eight invalid requests under both conventions.
After two undo operations, each recovered all eight original titles.

The command timer includes startup. Model turns also launch a Python provider,
make a loopback request and save a reply. Local preview and pick launch two
commands. The median time inside the local formatter alone was 3.85 microseconds.
The table excludes model loading, setup and human review. The 95th percentile
uses the 31st sorted observation. These measurements cover one model and one
machine. The [older skill results](../website/skill-comparison.json) remain
a separate comparison.

## Reproduce

Run the first three commands against a loopback model at `127.0.0.1:8082`.
The remaining checks run offline in temporary projects. For the upgrade test
use the previous installation's CLI with its sibling `pbraincode-engine`.

```sh
python3 -B tests/title_actions.py ~/.local/bin/p3code --pilot
python3 -B tests/title_actions.py ~/.local/bin/p3code --model
python3 -B tests/title_choices.py ~/.local/bin/p3code
python3 -B tests/title_actions.py ~/.local/bin/p3code
python3 -B tests/title_upgrade.py /path/to/previous/omarchycode ~/.local/bin/p3code
python3 -B tests/action_learning_desktop.py ~/.local/bin/p3code /tmp/p3-title --title
bin/title-results
```

On Omarchy and macOS the [upgrade test](../tests/title_upgrade.py) starts
with two filename revisions and a menu from schema 3. Eight threads open
the same project through separate clients. Schema 4 preserves both rows
and the existing menu. After teaching a title, the older client still runs
the filename format, treats the new rule as retired and cannot undo it.
The new client then runs the title again. [Migration tests](../tests/migration.rs)
interrupt the row copy, verify rollback, retry the upgrade and reject a
future database version before changing its schema.

The [terminal test](../tests/title_actions.py) selects the fourth item,
checks single use and confirms no additional provider calls during replay.
The [Rune test](../tests/action_learning_desktop.py) reviews a first answer,
checks the second and runs a new title with only the two original provider calls.

## How much does one digit cost?

The [selection trial](../website/title-choices.json) used scripted teaching
replies for all four formats. It compared local selection with asking Qwen
to confirm the number. All nine earlier naming requests and all eight new
titles returned the expected answer on both paths. The local model reported
2,050 input tokens and 34 output tokens. Each accepted reply contained one
digit after trimming, yet the provider counted two output tokens. Local
selection used zero. Eight invalid title requests skipped inference.

The median through selection and replay was 21.48 ms locally and 432.54 ms
with confirmation. These timings include CLI startup during a workspace test
run. They are separate from the full-title trials above. Run
`bin/check-website` to verify the observed selections and token counts.
