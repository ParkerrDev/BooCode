# Provider runs in Kern

This folder ports how P3 runs an agent command line and turns its output into thread events. The Rust code stays the reference.

```sh
kern/provider/check
```

The check builds [claude.kn](claude.kn), runs it on every recorded transcript under three different chunkings and compares its events with the Rust reference byte for byte. It then checks that command lines the runner does not handle are refused.

## Ported

| Piece | Rust source | Kern | Proved by |
| --- | --- | --- | --- |
| Running Claude Code with stream-json: start it in its own process group, write the prompt while reading both output streams, cap standard error at 8 MiB, require a zero exit, report a refused approval | `communicate`, `refused` in `src/provider.rs` | `run`, `feed`, `pump`, `drain`, `refused`, `main` in [claude.kn](claude.kn) | 108 transcripts |
| Cancelling a turn: before the provider starts, or while it runs, after which its whole process group is killed and the turn ends with `Stopped` | `execute`, `cancelled` in `src/provider.rs` | `cancel_fd`, `cancelled`, `run`, `stop` | `cancel_*` |
| Reading the stream: lines of at most 32 MiB in all, tokio's UTF-8 errors, Unicode blank lines, 262,144 lines at most | `read` in `src/provider/native.rs` | `split`, `line`, `check_utf8`, `blank`, `finish_stream` | `bad_utf8*`, `blank_lines`, `stream_limit*`, `*_events*` |
| Claude events: context of the first request, previews within 2 MiB, tool calls and results, the result, the model from `init`, data after the result | `Answer::claude`, `claude_tool`, `first_request`, `Answer::finish` | `event`, `stream_event`, `first_request`, `content`, `tool_use`, `tool_result`, `result`, `system` | `basic`, `tools`, `context_*`, `start_with_delta`, `result_*`, `*_reply` |
| Tool labels and file names | `label`, `Tool::include_file` in `src/work/tool.rs` | `label`, `include_file` | `tools` |
| Usage per model or for the turn, and costs read as serde_json reads them | `claude_result`, `dollars` in `src/statistics/parse.rs`; `f64_from_parts` in serde_json 1.0.157 without `float_roundtrip` | `usage`, `models`, `dollars`, `as_f64`, [pow10.kn](pow10.kn) | `usage_*`, `costs_*` |
| Format detection and the stream-json flags | `Format::detect`, `Format::flags`, `requested_model` | `command` | the fake checks its arguments; `check` refuses other shapes |

## How the reference is made

[fake/claude](fake/claude) stands in for the Claude Code command line. It checks its arguments and prompt, then replays a transcript from [transcripts](transcripts) in chunks of random size, with optional standard error, exit status or signal from the transcript's `.case` file, or waits with its streams open until it is killed. No live account is used.

`src/provider/kern_reference.rs` runs every transcript through the real `communicate` and `native::read` with the fake as a child process. It writes each output event as one JSON line, ending with the reply or the error text, to [reference](reference). Strings longer than 4096 bytes are stored as their length and FNV-1a hash. Without `P3_KERN_REFERENCE=write` the test compares instead, so `cargo test` fails when the Rust behavior drifts from the frozen reference.

```sh
P3_KERN_REFERENCE=write bin/guard cargo test --lib kern_reference
```

A case with `cancel` runs through the whole `execute` instead, which finds Claude Code on the path. The test runs it in a child test process whose path starts with the fake. With `"before"` the turn is cancelled before it starts. With `"hung"` it is cancelled 300 ms after the fake has written its transcript and waits, so every line it wrote is read first on both sides.

The runner learns of a cancellation through the descriptor named by `P3_CANCEL_FD`: the turn is cancelled once that descriptor is readable, with data or at its end. [compare.py](compare.py) passes a pipe and closes its write end at the same moments.

| Event | Fields |
| --- | --- |
| `context` | `tokens` |
| `preview`, `confirmed`, `reply` | `text` |
| `tool` | `name`, `state`, `detail`, `id` |
| `usage` | `rows`, followed by that many `model_usage` lines with `model`, `uncached`, `cached`, `cache_write`, `output`, `reasoning` and `cost` (the binary64 bits) when known |
| `error` | `message` |

Rust keeps a tool's id only as its BLAKE3 hash. The generator finds the transcript string with that hash, so the reference carries the id itself.

## Limits that differ from Rust

Each is an explicit failure with a message on standard error and status 2, never a different result.

- The prompt holds at most 16 MiB and one argument 128 KiB.
- One event's JSON holds at most 64 MiB, so a 32 MiB tool id made of control characters cannot be written.
- A `modelUsage` object is sorted in a 64 MiB buffer with 8,388,608 words of workspace, about 700,000 members.
- An empty argument, as in `--tools ""`, cannot be passed yet (see gaps).
- Only the stream-json Claude command line runs here. The plain-text path, the notice hooks, pull request checks and OpenCode are not ported yet.
- The time limit is P3's 3600 seconds and is not covered by the reference. Rust checks for a cancellation every 50 ms and the runner at once, which no case can observe.

## Kern gaps

| Gap | State |
| --- | --- |
| Tasks could not start a child process, talk to it through pipes or keep a deadline | Closed by Kern 8d2f2f0 (`spawn`, `reap`, `kill`, `waitfds`, `monotonic`, `getenv`) |
| JSON lines could not become records, nor records JSON | Closed by Kern 0219c46 (`json`, `jsonmap`, `jsonwrite` on layouts), a5e100b (numbers beyond binary64 rejected as serde_json does), e02f0a5 (elements past the last row counted, nulls present) |
| Sorting and deduplicating object members | Used the compact writer's sorted mode (`jsonwrite` mode 2), already in Kern |
| UTF-8 checks and Unicode white space | Used `utf8` and `text/props/white_space.kn`, already in Kern |
| A list or table holds at most 256 values | Worked around: [pow10.kn](pow10.kn) splits serde_json's 309 powers of ten in two lists |
| A spawn spec cannot hold an empty argument, because an empty field starts the environment edits | Open |
| Kern's JSON decoder rejects a number exactly when it exceeds binary64, while serde_json without `float_roundtrip` rejects it when its approximate product overflows. A line with a number within one unit of the largest binary64 value can be accepted by one and rejected by the other. The runner matches serde_json for the costs it reads | Open |

## Next

1. Let a spawn spec carry empty arguments, then accept `--tools ""`.
2. Port the plain-text path (`decode`, `stream`, `ended`) for command lines that are not stream-json.
3. Cover the time limit with a reference that does not need an hour.
4. Port the OpenCode format, then Codex's app server, Grok and the structured RPC providers.
