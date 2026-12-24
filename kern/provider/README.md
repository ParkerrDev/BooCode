# Provider runs in Kern

Run `bin/guard kern/provider/check` from the repository root on x86-64 Linux.
The check builds `provider.kn` with `--include kern/provider --io --spawn`
and compares stdout, stderr and status against 79 frozen Rust stream traces
and 57 Rust launch traces for Claude, Codex and Grok. The separate
[OpenCode suite](#opencode) adds 27 streams, 14 launches and 13 saved turns.
The check also builds the [reply reducer](#reply-receipt) and compares
16 receipts to rows saved by Rust. The interactive pipe tests
use 16 additional Rust review traces plus eight expiry and failure cases and seven invalid
launches. Two intentional differences are described below.
Eight additional launch checks reject unknown protocols, relative paths,
invalid timeouts, non-UTF-8 prompts and missing executables or directories.
The launch suite checks 37 invalid or stalled inputs before spawn, the
maximum counts, lengths and cancellation after the last field.
Only synthetic children run. They need Python 3 at `/usr/bin/python3`.
The runner clears the inherited environment. The fixtures work in fresh
directories under `/var/tmp`. No accounts are needed.

Run `bin/guard kern/provider/check --arm` to cross-compile both the runner
and receipt reducer for AArch64 Linux. The [replay launcher](../arm_check.py)
uses `slop-cross` or `kern-cross` from the compiler tree and runs each
executable with `qemu-aarch64-static`. The provider fixtures stay local
and run on the host.

## Reference

The ignored Rust test in `src/provider/kern_reference.rs` calls
`provider::execute` and applies `work::Log::record` as in `src/run.rs`.
The fixture directory is the entire PATH of the test subprocess. The
temporary Rust store supplies the watch, launch settings and test files.
No product state is imported.
Run `bin/guard kern/provider/check --rust` to regenerate the reference in
a temporary directory, compare it with the committed files, then run Kern.
For a separate copy to inspect, use the commands below.

```sh
work=$(mktemp -d /var/tmp/provider.XXXXXXXX)
export TMPDIR="$work" P3_PROVIDER_REFERENCE="$work/reference"
export CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2
bin/guard cargo test --locked --offline -p omarchycode --lib -- --ignored --exact provider::kern_reference::freeze
diff -ru kern/provider/reference "$work/reference"
```

The launch suite in `src/provider/kern_reference/launch.rs` uses the
locked Rust code at `c04174a`. It stages synthetic files through
`TurnFiles::save`, selects options through `Store::turn_profile` and
executes the resulting request. The child reports argv, cwd, selected
environment entries, the Claude input bytes and the decoded Codex
requests. Object keys are sorted, duplicate keys rejected and list order
preserved. Only the random fixture and staging directories become
`$BASE` and `$FILES`. The 57 resulting traces live under `reference/launch`.

The original stream reference revision is `bf27a81`. Kern
`8d2f2f0` added child processes, `0219c46` added JSON record I/O and
`a5e100b` and `e02f0a5` corrected number, array and null handling.
Kern `364b3e3` added the source includes used by this task.
Kern `ae36079` added checked writes so a broken pipe can be handled before
the runner exits. Kern `4cbb92a` lets a record use a keyword as a field
name, including the attachment manifest's `bytes` member.

## Boundary

The first three arguments are `claude`, `codex`, `grok` or `opencode`, an absolute executable
path and a deadline in milliseconds (1 to 3,600,000). Two more arguments,
a UTF-8 prompt (up to 131,071 bytes on Linux) and an absolute working
directory, select the original stream runner with no environment entries.

With just the first three arguments the runner reads one watched turn
from stdin. The deadline includes this read. The producer writes native
little-endian Kern records from `provider.kn`. All lengths count bytes.
Text is UTF-8 without a terminator or embedded NUL.

| Order | Record or data |
| --- | --- |
| 1 | `Launch` (40 bytes). Two u32 values for version 1 and flags, a positive i64 thread ID, two u32 counts for roots and files, then four u32 lengths for model, effort, home and prompt. |
| 2 | Model, effort, home and prompt text in that order. Zero lengths omit the first three options. The prompt must contain non-whitespace and fit in 131,072 bytes. |
| 3 | For each root, `RootField` (u32 length) and the path. Supply 1 to 32 distinct directories. The first is the working directory. |
| 4 | For each staged file, `FileField` (four u32 values for name length, MIME length, path length and file size), then name, MIME type and path. Supply up to 100 files. |

Flag 1 enables lean mode and flag 2 requests Codex fast service.
Other bits are invalid. The model ID follows `src/model.rs` (192 bytes).
Effort requires a model. Claude, Codex and Grok accept `low`, `medium`, `high`,
`max` and `xhigh`. Codex also accepts `none`, `minimal`, `ultra` and
`persistent`. The record reader caps each option at 4 KiB before validation.
The runner constructs arguments directly and accepts no arbitrary flags.

Root, home and staged paths must be resolved absolute paths of at most
4,095 bytes with no symlink components. The file name limit is 255 bytes.
The caller owns the staged files, supplies the type and suffix from
`TurnFiles::save` and keeps them alive until exit. Kern checks the type
against the suffix and the regular file's size against the record.
Files are limited to 50 MiB each and 512 MiB combined. Images count
toward both those limits and their own 10 MiB each and 80 MiB combined.
The manifest must fit in fewer than 96 KiB and the roots environment
entry in 128 KiB including the terminator.

In ordinary mode stdin becomes a control pipe after the record, or
immediately in the original form. Any byte cancels the group. EOF leaves the turn running. A partial
or malformed record exits 64. The consumer must drain stdout.
The trace writes text as byte length, colon and UTF-8, preserving newlines.
It ends with idle (exit 0), failed (1), timeout (124) or stopped (130).
Bad arguments exit 64 and a launch failure exits 127.

For [bound preview](../watch/README.md#live-assistant-preview) the watcher
adds `--preview` after the deadline and supplies a private pipe on stderr.
The runner mirrors only decoded assistant deltas as bounded binary records.
The watcher owns the turn header. This option keeps the ordinary launch
record, stdout trace and stop byte.

| Rust behavior | Cases |
| --- | --- |
| Claude preview and authoritative result, split UTF-8, CRLF, ignored thinking, EOF without newline | split |
| No confirmation after a nonzero exit, missing result or blank reply | exit, empty, missing, blank |
| Broken JSON, provider failure and data after a result | malformed, truncated, failed, extra |
| Cancel after a live preview, deadline after both pipes close | cancel, timeout |
| Simultaneous 96,000-byte prompt tail and 176,000 bytes on stderr | pressure |
| Child closes stdin before the 96,000-byte tail finishes and still returns a valid result | earlyclose |
| Claude tool lifecycle, duplicate result, input and cache tokens, per-model costs and first context | tools, models, context |
| Claude missing tool ID, rejected execution, NUL and oversized reply | incomplete, denied, null, big |
| Claude refusal on stderr after a valid result, control and direction characters in tool labels, Unicode whitespace | refusal, labels, whitespace |
| Claude preview and diagnostic overflow | largepreview, diagnostics |
| Codex handshake, prompt escaping, foreign notifications, latest answer and confirmed turn despite exit 9 | live, exit |
| Codex tool states, file names, two rejected approval requests with numeric and string IDs, usage updates | tools, approval, usage |
| Codex interrupted preview, missing or mismatched fields, unsuccessful and incomplete turns | cancel, noanswer, mismatch, failed, missing, closed, startup, unexpected |
| Codex shutdown grace, final line at EOF, malformed response ID and measured zero tokens | shutdown, partial, malformedid, emptyusage |

The timeout trace normalizes Rust's unwatched 20-second timeout to the
same event as Kern's 500 ms test deadline. The other cases use watched
Rust turns and a 5-second Kern deadline. The runner caps the stream at
32 MiB, diagnostics at 8 MiB, individual replies at 2 MiB, and
Claude and OpenCode previews at 2 MiB. Claude, Codex and OpenCode accept
fewer than 262,144 lines per turn.
The cancellation test waits for a live preview before sending a byte.
The Claude, Grok and OpenCode fixtures fork a child holding a lock so
the check can detect a surviving child. A completed Codex or Grok turn
gets up to two seconds to shut down. Additional Kern tests close the
child input pipe before a required RPC response and check the error
and release of a child-held lock. The Grok child also sends a plausible
answer and `end_turn` in the same write as the unanswered request.

## OpenCode

The [offline Rust fixture](../../src/provider/kern_reference/opencode.rs)
runs the stock watched preset from `656bb5a` against a synthetic child.
Its only PATH entry is the test directory. `bin/guard kern/provider/check --rust`
regenerates the [launches, streams and saved rows](reference/opencode)
and compares every byte before running the native checks. The same
command without `--rust` uses the frozen data. No installation or account
is required.

The [native handler](opencode.kn) uses the JSON lines transport. Invoke
`provider opencode ABSOLUTE_EXECUTABLE TIMEOUT_MS` with a version 1
launch record. For watched turns the child receives the following arguments.

```text
run [--model PROVIDER/MODEL] [--file ABSOLUTE_PATH ...] --format json
```

Each staged path gets its own flag. The first project folder is the
working directory. Additional folders travel in the prompt prefix and
the roots environment variable. The thread ID, attachment manifest and
untrusted file notice use the same rules as other watched launches.
The child gets no approval options or elevated permissions. There is
no approval responder, discovery, account home, effort setting, fast
tier, hook, pull request verification or session resumption here.
As in a direct Rust request, a lean flag adds no arguments. The normal
profile has no lean mode. Use flags zero and the default receipt mode.
The caller must supply a trusted executable. Clearing the environment
does not sandbox the child.

Text parts are joined by two newlines, including text before a tool.
Only `step_finish` with `stop` or `end_turn` can complete the response.
A new step, text, tool or `tool-calls` finish reopens it. A valid
nonblank answer, EOF, clean child exit and no diagnostic refusal are
required. The shared preview pipe carries the same text and separators.
Tools use `callID` with an `id` fallback. The usual tool registry pairs
updates, retains the safe file leaf and treats a nonzero shell exit as
a failure. For malformed non-object nested metadata, Kern can use an
outer exit code that Rust ignores. A pending tool becomes interrupted
in the receipt. Unrecognized events do not authorize any action.

A completed step reports one cumulative usage row for the requested
model or an unknown model. An incomplete token pair contributes nothing.
Explicit zero input and output remain measured. Cache reads and writes
are separate. Output includes reasoning. Positive step costs with valid
tokens accumulate in binary64 dollars before rounding to microdollars.
A reported zero price stays unknown. The native decimal reader accepts
up to 18 significant digits and a net decimal exponent from -324 to 6.
Totals above one million dollars fail closed. Extremely small numbers and decimal
rounding boundaries can differ from Rust. OpenCode supplies no first
context event. Do not manufacture one from the first step's tokens.

### Watcher handoff

The [watcher](../watch/README.md#opencode-adapter) and composed store
accept the explicit offline stock preset for one folder. The watcher
keeps the accepted turn binding, drains the runner and uses
`receipt opencode default EXIT_CODE`. A zero runner exit alone cannot
replace a valid receipt. Multiple roots, staged files and a model override
remain standalone runner options. Version 2 adds elapsed time for calls
with an observed start.

## Reply receipt

Use [receipt.kn](receipt.kn) after one runner exits. Keep draining the
runner during the turn, including during Grok review. Give the reducer a
private copy of that turn's stdout, the harness and mode captured at
launch, and the **runner** exit code. Do not infer the mode from the
prompt, a token count, or a setting read after the turn.

```sh
. kern/env.sh
work=$(mktemp -d /var/tmp/provider.XXXXXXXX)
bin/guard "$KERN" --json build kern/provider/receipt.kn --include "$PWD/kern/provider" --io -o "$work/receipt"
bin/guard "$work/receipt" claude default 0 < kern/provider/reference/claude-tools.out > "$work/turn.bin"
```

The three arguments are `claude|codex|grok|opencode`, `default|lean` and
`0|1|124|130`. Use the lean bit of `Launch.flags` for Claude and Codex.
Use default for Grok, OpenCode and the legacy invocation. The reducer has no spawn
or file access. It reads through EOF, validates the whole transcript and
writes a single binary receipt. Accept it only after reducer exit 0,
complete lengths and EOF. Reducer exit 64 means bad arguments, 65 means
invalid or incomplete events and 1 indicates I/O failure. A failed
provider turn can have a valid receipt. Startup errors 64 and 127 have
no terminal event and need separate handling by the caller.

### Timed activity

The runner accepts `--activity` or Grok's `--bound-review-activity`.
Their desktop counterparts, `--desktop` and `--bound-review-desktop`,
raise the text limit and tool marker to 2 MiB for P3P3.
Each adds the [private tool stream](../watch/README.md#live-tool-activity)
to text previews. The transcript ends its events with one
`duration ORDINAL MS` line per observed start, in ascending order,
before the confirmation or terminal record. Durations use the monotonic
clock from the first running event to the first result or turn end.
Repeated events do not reset a timer. Stopped and unfinished calls
keep their duration. A result alone has no duration.

Pass `timed` as the fourth reducer argument for this transcript.
The reducer rejects missing, repeated, out-of-order and unpaired times.
For a turn with calls, version 2 appends a little-endian signed 64-bit
millisecond value per retained tool after the last model, in the same
order. Values range from 0 through 4294967295. Only -1 means unknown.
The largest receipt is 4,220,984 bytes. Empty lists and ordinary streams
still produce version 1.

### Store contract, version 1

[receipt_wire.kn](receipt_wire.kn) defines the little-endian layouts.
Read one 56-byte `Receipt`, then `bodyBytes` of UTF-8, then `retained`
tool records with their text and `models` usage records with their text.
Text lengths count bytes, without padding or terminators. The maximum
receipt is 4,212,792 bytes. [receipt.py](receipt.py) decodes the records
and projects them onto the Rust rows.

| Receipt fields in order | Store mapping |
| --- | --- |
| `version`, `harness`, `lean`, `outcome` (u32 each) | Version 1. Harness 1, 2, 3 maps to `claude`, `codex`, `grok` in `reply_usage.harness`. Harness 4 maps to `opencode` with default mode only. Lean is 0 or 1 even without context. Outcome is the runner exit code. |
| `bodyBytes`, `hasContext` (u32 each), `context` (u64) | Use the final body for `messages.body`. Only when `hasContext=1`, insert `reply_context(message,tokens,lean)` with `min(context,100000000)`. The receipt preserves the first actual measurement including zero. |
| `reportedModels` (i32), `models` (u32) | The former is -1 for no usage event, 0 for an empty report or 1 to 8 for the last report's row count. The latter counts rows ready for `reply_usage`. |
| `tools`, `issues`, `failures`, `retained` (u32 each) | Write the full count to `reply_turns.tools` and positive issues to `turn_issues.problems`. Failures count explicit failed, declined and interrupted calls. Issues also count unfinished calls. Retain the newest 1,024 calls in start order. |

Outcome 0 requires a confirmed body and `idle`. Save an assistant reply
and mark the thread idle. Other outcomes save an error reply. Code 1
uses the failure reason, even after confirmation. Code 130 uses `Stopped`
and marks the thread stopped. Codes 1 and 124 mark it failed. The timeout
body is `Agent timed out` because the stream carries no deadline. Previews,
progress, review text and tickets never supply the body.

Each 16-byte `ReceiptTool` has four u32 fields, `number`, `state`,
`nameBytes`, `detailBytes`, followed by the name and detail. Use activity
source `local:{turn}:{number-1}`, kind `tool_call`, title from the name,
and status 2 completed, 3 failed, 4 declined or 5 interrupted. The
last includes unfinished calls. Save the original one-based number and
detail in `tool_details`. Replays do not create extra calls or issues.
A late finish updates its original call and replaces only nonempty detail.

Each 56-byte `ReceiptUsage` contains seven i64 fields, `modelBytes`, `input`,
`cached`, `cache_write`, `output`, `reasoning`, `cost_micros`, followed by
the model name (0 to 200 bytes). Map -1 to null and preserve zero.
Reasoning is already in output. A token above 10^12 or reasoning above
output makes all five counts unknown. Cost is independent, bounded to
10^12 microdollars. A later report replaces every earlier row. The first
row for each model in that report wins, with a missing name keyed as
empty text. An assistant reply or an explicitly empty report gets one
unknown row if no model remains. A stopped or failed turn without any
usage report gets none.

The store caller owns thread, turn, prompt, reply ID, elapsed time and
wall-clock timestamps. Bind each transcript to its original live turn.
Check the same thread and unfilled reply under the store lock before
committing all rows together. The reducer does not write the store or
estimate timings. Only a timed runner supplies per-tool elapsed time.

### Limits and evidence

A transcript fits in 64 MiB and at most 524,288 top-level events including
one terminal event. A confirmed reply fits in 2 MiB. Labels use the
runner's 256-scalar limit and the registry accepts 4,096 distinct calls.
Malformed UTF-8, embedded NUL, malformed counts, mismatched exit status,
uncleared tickets and trailing data invalidate the transcript. Failure
reasons are uncounted in the existing protocol, so the reducer rejects
multiline reasons and reasons beyond 4 KiB.

The ignored fixture in `src/provider/kern_reference/receipt.rs` runs
`Store::run_notified` from P3 `ae92c95` against isolated Python children.
It reads the committed rows after `Reported::observe`, `work::Log` and
`Store::finish`. Each default and lean pair uses the same prompt. Children
check the real flags or RPC configuration and vary synthetic measurements
accordingly. These numbers test attribution. They do not measure real
savings. Native tests replay the stream fixtures and raw review frames, then
inject duplicate and late reports, stale tool completions, malformed
frames, oversized fields and contradictory outcomes.

## Grok stdio

The isolated Rust test adds the desktop Grok preset to its temporary
store. A watched `grok --prompt-file /dev/stdin` request becomes
`grok agent --no-leader [--model ID [--reasoning-effort LEVEL]] stdio`.
The runner sends JSON-RPC 2.0 calls for `initialize`, `session/new` and
`session/prompt`. The first root is the cwd. Extra roots and the file
manifest travel in the text and explicit environment, with one optional
`GROK_HOME`. The child checks the actual calls including protocol version
1, empty capabilities and MCP server list, session ID and prompt.

`grok.kn` follows `src/provider/grok.rs` and `grok/reply.rs`. A text chunk
is a preview. A new tool ID or a matching permission request separates
progress from a possible answer. Late metadata and completions for known
IDs preserve subsequent text. Only `end_turn` with no running tools and a
nonblank answer after the last boundary can confirm. A failed tool can
still be followed by a valid explanation. A valid reply survives a
nonzero child exit and the two-second shutdown grace period.

| Grok behavior | Stream cases |
| --- | --- |
| Progress, metadata, duplicate completions, out-of-order parallel tools and a failed tool followed by text | complete, duplicate, parallel, failedreply |
| Stale progress, failed or pending tools, a second boundary and disconnect with plausible text | preamble, failed, pending, twice, disconnected |
| Early stop labels, server cancellation and live cancellation with a descendant holding a lock | limit, stopped, reason, cancel |
| Missing, empty and whitespace answers, reply byte limit including progress | none, blank, empty, big, cumulative |
| Reject once, unusable or late options, progress before review and missing details | permission, longchoice, nochoice, emptyreview, nodetails |
| Stale sessions, unsupported methods, hidden content and malformed updates | foreign, badtool, badupdate |
| Incompatible protocol, missing session and errors in each call | incompatible, nosession, initerror, newerror, error |
| Wrong ID, missing result or stop reason, EOF without newline and shutdown | wrongid, missing, nostop, partial, exit, shutdown |

Kern considers the first `reject_once` within the first 32 options.
It cancels if that choice is absent or its ID falls outside 1 to 256
bytes. Foreign or unsupported calls get error -32601. Ordinary launches
never issue tickets, even for a valid `allow_once` offer. Only the explicit
desktop mode below can select that option. The launch suite compares each of the 19 option cases across
all three providers, including a multi-root turn with seven staged files.

## Desktop API for Grok review

For queued sends use [bound watch review](../watch/README.md#bound-grok-review).
The watcher's private runner modes `--bound-review` and
`--bound-review-preview` use the same launch and decision input as
`--review`. They mirror ticket opens and clears to a private stderr pipe
in addition to the usual stdout trace. Only the latter mode also writes
assistant delta records there. The watcher recognizes `P3R1` at record
boundaries, outside the range of valid preview offsets. It never searches
payloads for event names. Native review descriptions containing NUL are
refused in bound mode. The executable receives neither pipe nor ticket.

Use private stdin and stdout pipes for one running turn. Start
`run grok /absolute/path/to/child DEADLINE_MS --review`. Send the normal
version 1 launch record and all of its fields, then append a little-endian
u32 review wait in milliseconds (1 to 120,000) and the active turn's
32 lowercase ASCII hex bytes. Use 120,000 for Rust's two-minute window.
The overall deadline still applies. The thread ID comes from `Launch`.
The desktop owns turn identity. Cancel the old runner on stop or replacement
and discard its pending UI and callbacks. A new turn needs a new process.

Drain stdout continuously. Read payloads by byte count, then consume one
LF. A title can include newlines, quotes or text that looks like an event.
Display the full description as untrusted plain text. Only the permission
event opens a review. Never infer approval from a preview or progress text.

| Stdout frame before the terminating LF | Desktop action |
| --- | --- |
| `permission TICKET N:WHAT` | Retain the thread, turn and ticket together. Show the N UTF-8 bytes of WHAT with separate allow-once and deny actions. |
| `progress N:TEXT` | The same progress text as Rust, including its review hint. This carries no authority. |
| `permission-clear TICKET` | Close the matching review. This consumes the ticket, even if sending the response to the child subsequently fails. |
| `expired Permission request has expired` | A stale decision was ignored. Leave any newer review open. |
| Terminal event, EOF or process failure | Discard the outstanding ticket even if no clear event arrived. |

A ticket is 16 random bytes from `/dev/urandom` encoded as 32 lowercase
hex characters. It belongs to one request and is never sent to Grok.
Write one complete 73-byte decision to stdin after an explicit user action.
The byte layout is `<cq32s32s` in Python struct notation.

| Byte offset | Contents |
| --- | --- |
| 0 | ASCII `Y` for allow once or `N` for deny |
| 1 | Positive signed little-endian i64 thread ID |
| 9 | 32 ASCII hex bytes of the turn ID |
| 41 | 32 ASCII hex bytes of the displayed ticket |

Serialize writers. A single ASCII `!` at a frame boundary stops the turn.
A partial decision grants nothing. An invalid opcode, malformed ID or EOF
inside a frame fails the turn. Stale thread, turn and ticket values leave
the current deadline unchanged. EOF between frames disables review and
denies any outstanding request. Review expiry also denies. Denial selects
`reject_once` if usable and otherwise sends `cancelled`. A broken child
pipe, lost desktop reader or turn timeout stops the process group. A
pending review holds subsequent child events until the decision is sent.

### Review eligibility and limits

A matching request needs a useful tool title or non-null input and an
`allow_once` ID of 1 to 256 bytes. The first matching kind among the first
32 options wins. Persistent choices are never selected. The description
is `Grok · TITLE DETAIL` with a fallback title of `Tool request` and an
empty detail when input is absent. The runner denies descriptions over
8,192 bytes. It compacts validated input, sorts object keys by decoded
UTF-8 and preserves array order. Input objects or arrays beyond 64 KiB
and duplicate object keys fail closed. Numeric tokens retain their wire
spelling, so unusual exponents and floats may differ from Rust's display.

`src/provider/kern_reference/review.rs` exercises the actual Rust watch
and decision API in disposable live turns. `review.py` drives the pipes
and checks the child's selected option. Frozen permission and progress
payloads escape backslashes and LF and end in a vertical bar to preserve
trailing whitespace. Only random ticket values become `TICKET`.

Two differences are asserted explicitly. If approval and rejection share
an ID, Rust selects that ID as a rejection and the synthetic peer interprets
it as approval. Kern cancels. It checks aliases across up to 256 options
and cancels larger offers. On local cancellation Kern emits a clear event
before `stopped` when the desktop is still connected. Rust drops the
pending wait and relies on turn cleanup. Kern keeps tickets in memory
only. No desktop, account or store integration is required to run the tests.

## Scope

`wire.kn` defines the JSON layouts. `claude.kn` follows
`src/provider/native.rs` and `src/statistics/parse.rs`. `codex.kn` follows
`src/provider/codex.rs` and its activity module. `launch.kn` builds the
prompt, Claude, OpenCode and Grok arguments and the explicit environment for roots, thread,
optional home and attachments. Codex gets the requested model, effort,
service tier, lean overrides, writable roots and supported local images.
The sandbox stays `workspace-write` with approval policy `never`.
Unsolicited Codex requests receive the same refusal as Rust. The fixture reads and checks
each response before continuing. `activity.kn` pairs tool events by ID as
in `src/work.rs`. Timing is excluded from the traces. Usage rows carry
model, uncached input, cached input, cache writes, output, reasoning and
cost in microdollars. A question mark denotes an absent measurement.

This standalone task limits thread and turn IDs and model names to 4 KiB,
the tool registry to 4,096 calls and 8 MiB of labels and IDs, and the
outgoing queue to 2 MiB. It accepts up to eight listed models. Claude costs use
fixed-point notation with at most six decimal places. Its decoded
arena is 32 MiB including nested values. The Rust product still handles
profile storage, model catalogs, persistence, file staging, notices,
steering, hooks, other providers and persisted permission state.
This runner covers watched stock profiles only. Unwatched Grok and
custom argument lists use a different path in Rust. Grok counts up to
262,144 lines per call and 2 MiB across all text previews. Its session
ID shares the 4 KiB bound. The shared tool registry holds fewer IDs
than Rust's 262,144 and can retain more visible rows than Rust's 1,024.
Malformed JSON and exhausted record or stream buffers can produce
different diagnostics. Other open differences include malformed Codex
diagnostics, lossy UTF-8 handling in stderr refusals and long model names.
The runner does not inspect file contents, pin paths against later
changes or inherit account credentials.
