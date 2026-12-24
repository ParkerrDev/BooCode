# Branch conventions that change

P3 Code learned to turn `P3-007 Retry API` into `fix/P3-007-retry-api`.
After two approved examples of a revised format, the same request gave
`work/retry_api/P3-007`. Undo restored the first rule. The Action
returns text and leaves Git alone.

[Try both rules](../website/index.html#issue-demo) or
[teach one in a project](action-language.md#keep-an-issue-key-in-a-branch-name).

## Results on Omarchy, December 13

Two disposable projects used the same six held-out titles before and
after a change. That gives 24 decisions over six distinct titles.
Qwen4 35B Geode Q4I received the convention and a worked example in
each new thread. We counted an exact match after trimming whitespace.
An answer with extra Markdown or prose missed even if it contained the
right name.

| Path | Exact names | Provider input tokens | Provider output tokens | Median per request |
| --- | ---: | ---: | ---: | ---: |
| Ask Qwen | 14/24 | 2,956 | 743 | 1,113.25 ms |
| Preview and confirm locally | 24/24 | 0 | 0 | 26.67 ms |
| Run the approved rule directly | 24/24 | 0 | 0 | 10.14 ms |

Local preview alone took a median 12.775 ms. Formatting inside the
direct command took a median 9.107 microseconds. Process startup,
storage and validation account for much of the difference. The preview
and confirmation path starts two commands. The Qwen path starts a
command and a Python provider, calls the warmed loopback model and saves
the reply. Times exclude human review, setting up each new thread and
model warmup. We alternated whether the provider or local paths came
first. Another build was finishing during the first run.

| Run | Qwen, original | Qwen, revised | Teaching replies | Teaching tokens | Local skips |
| --- | ---: | ---: | ---: | ---: | ---: |
| 1 | 6/6 | 2/6 | 4 | 522 | 24/24 |
| 2 | 5/6 | 1/6 | 9 | 1,387 | 24/24 |

Teaching used **1,909 tokens** across 13 replies. We approved eight
and rejected five. One approved reply in the second run placed the
whole name in bold. Only one name, optionally in backticks or bold,
qualifies for review. The benchmark approves it only if it matches the
reference answer. The app leaves approval to the user. A fenced block
and replies with additional prose were declined.

Every local preview, confirmation, direct run and undo left the
provider call log unchanged. Across the two projects the log shows
13 teaching turns and 24 comparison turns. Each project skipped twelve
invalid or ambiguous requests per format, rejected stale decisions,
restored all six original names after two undos and left the project
files unchanged.

## What went wrong

The previous installed release offered no Action review on four
issue-key examples. After adding the new grammar, the first cold
model request exceeded 15 seconds. The harness now allows up to three
minutes to load the weights before measuring any replies.

An early comparison then stopped when just one of the five revised
format replies qualified. One other name was correct but bold. Its
five recorded replies cost 816 tokens. Only this part of that
incomplete attempt survived. It is separate from both full runs.
The updated learner accepts a single bold name for review and the
test permits up to eight attempts per format. Qwen replies varied
at temperature zero. This small, synthetic experiment measures one
kind of formatting with a local model. It leaves general coding,
other providers and automatic script repair unmeasured.

## Reproduce

```sh
python3 -B tests/branch_actions.py ~/.local/bin/p3code
bin/request-results --installed
bin/branch-results
bin/goal --benchmarks
```

To collect a fresh comparison, serve the model on the local loopback
endpoint at port 8082 and run the following twice. Each invocation
prints its observations and discards its temporary project.

```sh
python3 -B tests/branch_actions.py ~/.local/bin/p3code --model
```

The [fixed workload](../tests/branch_workload.py) lists the prompts,
answers and teaching instructions. The [driver](../tests/branch_actions.py)
records token counts returned by the provider. The
[record](branch-checks.json) ties the [raw results](../website/branches.json)
to the release binary. The [offline audit](../bin/branch-results)
checks every answer against its reference, the trial order, teaching
approvals, revisions, skips, restored answers and timing units.
