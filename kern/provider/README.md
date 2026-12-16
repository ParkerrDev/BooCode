# Provider runs in Kern

This folder ports how P3 runs an agent command line and turns its output into thread events. The Rust code stays the reference.

```sh
kern/provider/check
```

The check builds [claude.kn](claude.kn), [codex.kn](codex.kn) and [grok.kn](grok.kn), runs each on every recorded transcript, plain output or script under three different chunkings and compares its events, and for Codex and Grok the requests it sent, with the Rust reference byte for byte. It runs 108 requests through the runner P3 would pick and compares how each program started: its folder, arguments, environment and input, and the files attached to the turn while it runs and after it ends. It checks serde_json's syntax error messages on 2,588 texts, then that command lines the runners do not handle are refused.

Each runner takes the request's launch options before the program and its arguments, reads the prompt on standard input and writes one JSON event per line:

```sh
claude [--root DIR]... [--thread ID] [--delegated] [--home DIR] [--name NAME] [--lean] [--file NAME PATH]... [--] PROGRAM [ARGS...] < PROMPT
codex  [--root DIR]... --thread ID [--delegated] [--home DIR] [--name NAME] [--lean] [--file NAME PATH]... [--] PROGRAM exec --skip-git-repo-check --sandbox workspace-write [...] - < PROMPT
grok   [--root DIR]... --thread ID [--delegated] [--home DIR] [--name NAME] [--lean] [--file NAME PATH]... [--] PROGRAM --prompt-file /dev/stdin [...] < PROMPT
```

`--root` names the project folders in order, `--thread` the watched thread, `--delegated` a delegated request, `--home` the profile's account folder, `--name` the profile's name, `--lean` the lean launch P3 keeps for each harness, and `--file` a file attached to the turn: its name and the path of its bytes. Codex and Grok need `--thread`, since P3 runs them as such only for a watched turn and as plain command lines otherwise.

## Ported

| Piece | Rust source | Kern | Proved by |
| --- | --- | --- | --- |
| Running Claude Code with stream-json, or OpenCode with JSON: start it in its own process group, write the prompt while reading both output streams, cap standard error at 8 MiB, require a zero exit, report a refused approval | `communicate`, `refused` in `src/provider.rs` | `run`, `feed`, `pump`, `drain`, `refused`, `main` in [claude.kn](claude.kn) | 148 transcripts |
| Cancelling a turn: before the provider starts, or while it runs, after which its whole process group is killed and the turn ends with `Stopped` | `execute`, `cancelled` in `src/provider.rs` | `cancel_fd`, `cancelled`, `run`, `stop` | `cancel_*` |
| The hour limit: a watched turn still running after 3600 seconds ends with `Agent exceeded 3600 seconds` and its process group is killed, whatever it has shown so far | `execute` | the deadline in `run` (Claude) and `wait_for` (Codex and Grok), then `stop` | [transcripts/limit](transcripts/limit) for Claude, OpenCode, a plain command line and Codex, against a reference recorded over a real hour |
| Reading the stream: lines of at most 32 MiB in all, tokio's UTF-8 errors, Unicode blank lines, 262,144 lines at most | `read` in `src/provider/native.rs` | `split`, `line`, `check_utf8`, `blank`, `finish_stream` | `bad_utf8*`, `blank_lines`, `stream_limit*`, `*_events*` |
| Claude events: context of the first request, previews within 2 MiB, tool calls and results, the result, the model from `init`, data after the result | `Answer::claude`, `claude_tool`, `first_request`, `Answer::finish` | `event`, `stream_event`, `first_request`, `content`, `tool_use`, `tool_result`, `result`, `system` | `basic`, `tools`, `context_*`, `start_with_delta`, `result_*`, `*_reply` |
| OpenCode events: steps, texts joined by a blank line within 2 MiB, tool parts with their state, file, exit code and duration, an error, a stop for any other reason, and a reply only after a finished step | `Answer::opencode`, `opencode_tool`, `elapsed`, `Answer::finish`; `metadata` in `src/provider/native/creation.rs` | `oc_line`, `oc_event`, `oc_text`, `oc_finish`, `oc_tool`, `oc_status`, `oc_path`, `oc_code`, `oc_exit`, `oc_elapsed` | 40 `opencode_*` transcripts |
| OpenCode usage: each step's tokens, with reasoning added to output, cache reads and writes, and positive costs, added up across steps and shown after each finished one with the requested model | `Answer::spend`, `requested_model`; `opencode_step` in `src/statistics/parse.rs`; `Tokens::add` | `oc_spend`, `sat`, `emit_spend` | `opencode_basic`, `_steps`, `_usage*`, `_cost_only_late`, `_duplicates`, `_model*` |
| Tool labels and file names | `label`, `Tool::include_file` in `src/work/tool.rs` | `label`, `include_path` | `tools`, `opencode_tools` |
| Usage per model or for the turn, and costs read as serde_json reads them | `claude_result`, `dollars` in `src/statistics/parse.rs`; `f64_from_parts` in serde_json 1.0.157 without `float_roundtrip` | `usage`, `models`, `dollars`, `as_f64`, [pow10.kn](pow10.kn) | `usage_*`, `costs_*` |
| Format detection and the stream-json flags: the profile's command compared as written and found on PATH, `claude -p` with its pairs as stream-json, `opencode run` with its `--model` pairs as OpenCode's JSON, every other command line as plain text; P3's own command is refused | `Format::detect`, `Format::flags`, `requested_model`, `executable` | `program`, `command` | the fake checks its arguments; `opencode_model*`; `claude_*`, `opencode_*`, `codex_exec`, `grok_prompt` in `plain`; `check` refuses 6 command lines |
| Plain-text command lines: the prompt on standard input, or for Antigravity (`agy`) without a print flag as one `--print=` argument under 120,000 bytes, the output read 8 KiB at a time into at most 2 MiB and shown as text once it is valid UTF-8, with tokio's UTF-8 errors counted from the first byte not shown | `command`, `communicate`, `decode`, `stream` in `src/provider.rs` | `print_arg`, `pump_plain`, `emit_text` | 79 outputs in [transcripts/plain](transcripts/plain); `agy_*` |
| Starting the program as `prepare_command` does: every project folder checked to be a directory at its canonical path, the program run in the first, `OMARCHYCODE_THREAD` set for a watched turn and removed otherwise, `OMARCHYCODE_ROOTS` as serde_json writes the list, `OMARCHYCODE_ATTACHMENTS` removed or set to the turn's manifest, a delegated request started from the 20 whitelisted variables alone, and an account folder checked, set as `CODEX_HOME`, `CLAUDE_CONFIG_DIR` or `GROK_HOME` with the API keys removed; then `--add-dir` for each further folder (Codex, Claude Code and Antigravity) and the `Project folders:` line before the prompt, counted in Antigravity's and the brainshell's argument limits | `prepare_command`, `restrict_environment`, `configure_home`, `command` in `src/provider.rs`; `verify` in `src/folder.rs` | `l_options`, `l_folder`, `l_verify`, `l_home_ok`, `l_edits`, `l_list`, `l_prefix` in [launch.kn](launch.kn); `add_dirs`, `launchable` in each runner | `root_*`, `roots_*`, `delegated*`, `home_*`, `agy_roots_*`, `bs_roots*` in [transcripts/launch](transcripts/launch) |
| Attached files: each checked as `stage_in` checks it (a name of 1 to 255 bytes without a slash, backslash or control character and not `.` or `..`, 50 MiB, 10 MiB for an image), its type told from its bytes as `mime` tells it (PNG, JPEG, GIF, WebP, HEIC, HEIF, AVIF, UTF-8 text without NUL, or other bytes), at most 100 files, 512 MiB in all and 80 MiB of images, written as `file-N.SUFFIX` with mode 600 into a new `tasto-files-XXXXXX` folder with mode 700 in TMPDIR, the manifest as serde_json writes it under 96 KiB, listed after the prompt; `--image` for each PNG, JPEG, WebP and GIF before the final `-` of `codex exec`, `--file` for every file after `opencode run`'s arguments, and the folder removed when the run ends, however it ends | `stage_in`, `mime`, `TurnFiles::save`, `images`, `include` in `src/files.rs`; `image_type` in `src/attachment_type.rs`; `arguments`, `prepare_command` in `src/provider.rs` | `l_stage`, `l_kind_of`, `l_save`, `l_folder_make`, `l_write`, `l_listed`, `l_discard` in [launch.kn](launch.kn), with the records of [launch_layouts.kn](launch_layouts.kn) written by `jsonwrite`; `file_args` in [claude.kn](claude.kn) | `files_*` in [transcripts/launch](transcripts/launch) |
| What stops a launch: no folder (`Provider pipe unavailable`), a program that cannot start (`Could not launch NAME in this project:` and Rust's text for the errno), a missing `bs` named after the profile, and the order `execute` checks them in, the brainshell's `--help` run first in the first folder with only the whitelist applied | `execute`, `absent` and `available` in `src/provider/structured.rs` | `l_message`, `l_strerror`, `probe` | `missing_*`, `noexec`, `badexec`, `name_odd`, `bs_missing`, `bs_none`, `bs_*_bad`, `bs_delegated` |
| The lean launch: `--strict-mcp-config --disable-slash-commands` after Claude Code's stream-json flags, and Codex's thread started with its plugins, apps, browser, computer use, goals, image generation and MCP servers switched off, beside the writable folders, in serde_json's key order | `configured` in `src/provider.rs`, `start` in `src/provider/codex.rs`, `CLAUDE_FLAGS`, `codex_overrides` in `src/harness.rs` | `command` in [claude.kn](claude.kn), `config`, `config_key` in [codex.kn](codex.kn) | `lean_*` in [transcripts/launch](transcripts/launch) |
| A request without a watched thread: plain text whatever the command line, and 20 seconds instead of the hour | `execute`, `Format::detect`, `codex::active`, `grok::options` | `command`, `run` | `unwatched*` |
| The legacy brainshell (`bs`): its usage from `bs --help`, which must exit within 12 seconds with at most 1 MiB of UTF-8, the structured protocol only when the usage names both `bs protocol` and `bs rpc`, the prompt as a `Task: ` argument under 120,000 bytes, and the output decoded: plain lines shown as they come, tool lines marked done or failed as tools without ids, time and call footers dropped, other lines held until they end | `available`, `rpc::bounded`, `command`, `decode`; `Decoder`, `tool`, `summary` in `src/provider/brainshell.rs` | `probe`, `help_run`, `hint`, `line_hint`, `task_arg`, `bs_push`, `bs_end_line`, `bs_text`, `bs_tool`, `bs_summary`, `bs_finish` | `bs_*` in `plain`, with every footer and tool line near miss; `check` refuses 2 structured ones |
| How a plain run ends: a failed exit or a blank reply becomes `Provider ended (STATUS). HINT`, with the status as Rust's `ExitStatus` shows it, signal names included, and the last line of standard error that is not blank, lossy and within 512 characters; then a refused approval | `ended`, `refused`; `ExitStatus`'s `Display` in Rust's std | `ended`, `signal_name`, `last_line`, `diag_blank`, `lossy`, `refused` | `empty`, `blank`, `exit*`, `signal_*`, `hint_*`, `refused*` |
| Codex's app server: the `initialize`, `thread/start` and `turn/start` requests with the model, effort and service tier, the thread and turn ids, sorted keys and serde_json's string escapes; for several folders the thread's `sandbox_workspace_write.writable_roots`, and a `localImage` input for each attached PNG, JPEG, WebP and GIF | `communicate`, `start`, `setting`, `requested_model`, `Session::response`, `Session::inputs` in `src/provider/codex.rs` | `send_init`, `send_start`, `writable`, `send_turn`, `response`, `keep_thread`, `keep_turn` in [codex.kn](codex.kn) | 92 scripts; every request line is compared; `roots_codex`, `home_codex`, `files_codex*` in [transcripts/launch](transcripts/launch) |
| Approvals: every request from the server is refused with JSON-RPC error -32601, its id echoed | `communicate` | `refuse` | `approval*` |
| Cancelling a Codex turn, also while a finished server gets its two seconds | `execute`, `cancelled` | `cancel_fd`, `wait_for`, `settle`, `stop` | `codex/cancel_*` |
| Codex notices: previews, the answer within 2 MiB, the first request's input and the turn's token total, the completion with its checks | `Session::notice`, `measure`, `completed`; `codex_total` in `src/statistics/parse.rs` | `notice`, `measure`, `keep_answer`, `completed`, `emit_usage` | `basic`, `usage_*`, `answer_*`, `ignored`, `turn_*`, `mismatched_turn` |
| Codex tool items: commands with their first action and exit status, file changes, MCP, dynamic and subagent calls, web search and images, their states and durations | `from_item`, `state`, `command`, `files`, `symbol`, `filename` in `src/provider/codex/activity.rs` | `emit_tool`, `state`, `tool_parts`, `command_tool`, `files_tool`, `symbol`, `leaf` | `tools` |
| The Codex stream: lines as tokio reads them, 32 MiB in all, 262,144 lines, closing, and the two seconds a finished server gets to exit | `communicate` | `next_line`, `fill`, `line_at`, `settle` | `closed_*`, `crlf*`, `bad_utf8*`, `event_limit*`, `stream_limit*`, `completed_*` |
| The Codex profile shape | `active`, `known_options` | `shape`, `command` | `check` refuses 12 other shapes |
| Grok's stdio agent: the profile shape, `initialize` with the protocol version check, `session/new` in the project folder and `session/prompt` with the prompt and the session id, in sorted keys and serde_json's string escapes | `options`, `communicate`, `Client::call`, `Client::send` in `src/provider/grok.rs` | `shape`, `command`, `send_init`, `send_new`, `send_prompt`, `call`, `protocol`, `keep_session` in [grok.kn](grok.kn) | 74 scripts in [transcripts/grok](transcripts/grok); every request line is compared; `check` refuses 10 other command lines |
| Grok's requests: a permission request P3 would not put to the user is answered with its `reject_once` option or `cancelled`, every other request with -32601, ids echoed. Whether P3 would ask depends on the size of `rawInput` as serde_json writes it, measured from Kern's sorted compact JSON | `Client::incoming`, `decide`, `option` | `incoming`, `decide`, `option`, `differ`, `answer`, `unsupported`, `echo_id`, `raw_len`, `serde_len` | `permission_*` (`permission_edge_*` at 8,193 bytes), `unsupported`, `early_request`; the 8,192-byte twins in [transcripts/grok_ask](transcripts/grok_ask) are refused |
| Grok updates and the reply: message chunks within 2 MiB in all, tool calls tracked by id, a break before each new tool or request, only the text after it as the answer, and how a turn ends | `Client::update`; `Reply::push`, `boundary`, `tool`, `finish` in `src/provider/grok/reply.rs` | `update`, `update_tool`, `push`, `boundary`, `find_slot`, `tool`, `emit_tool`, `finish`, `stopped_early`, `blank` | `basic`, `tools`, `parallel`, `tool_*`, `stopped_*`, `reply_*`, `*_reply`, `*_chunk`, `many_tools` |
| The Grok stream: lines as tokio reads them, 32 MiB in all, 262,144 lines per request, a failed request as `Grok METHOD · MESSAGE` within 400 characters, and the two seconds a finished agent gets to exit | `Client::call`, `communicate` | `next_line`, `fill`, `line_at`, `handle`, `rpc_error`, `settle` | `stream_limit`, `event_*`, `last_line_open`, `bad_utf8`, `crlf`, `blank_line`, `invalid`, `error*`, `wrong_id`, `string_id`, `disconnect*`, `settle_hang`, `exit_failure` |
| Cancelling a Grok turn, also while it asks or while a finished agent gets its two seconds | `execute`, `cancelled` | `cancel_fd`, `wait_for`, `settle`, `stop` | `grok/cancel_*` |
| A Codex or Grok line that is not JSON ends the turn with serde_json's message: the kind and the line and column of the first error, as serde_json 1.0.157 reports them reading a `Value` from a `str`, with its 128-level nesting limit and its number range | `Error::Data` in `src/lib.rs`; `from_str`, `deserialize_any`, `parse_integer` and the other number parsers, `f64_from_parts`, the list and map access and `end` in serde_json's `de.rs`; `parse_str_bytes`, `parse_escape`, `parse_unicode_escape`, `decode_hex_escape` and `position_of_index` in its `read.rs` | `sj_check`, `sj_message` in [serde.kn](serde.kn), used by both `handle`s | 2,588 texts in [serde/inputs.jsonl](serde/inputs.jsonl); `invalid_*`, `deep_ok` |

## How the reference is made

[fake/claude](fake/claude) stands in for the Claude Code and OpenCode command lines, and for any plain one, `bs --help` included. It checks its arguments, with the flags P3 adds for the case's `command`, and its prompt, then replays a transcript from [transcripts](transcripts) in chunks of random size, with optional standard error, exit status or signal from the transcript's `.case` file, or waits with its streams open until it is killed. No live account is used.

`src/provider/kern_reference.rs` runs every transcript through the real `communicate` and `native::read` with the fake as a child process. It writes each output event as one JSON line, ending with the reply or the error text, to [reference](reference). Strings longer than 4096 bytes are stored as their length and FNV-1a hash. Without `P3_KERN_REFERENCE=write` the test compares instead, so `cargo test` fails when the Rust behavior drifts from the frozen reference.

```sh
P3_KERN_REFERENCE=write bin/guard cargo test --lib kern_reference
```

A case with `cancel`, for either provider, runs through the whole `execute` instead, which finds the command on the path. The test runs it in a child test process whose path starts with the fake. With `"before"` the turn is cancelled before it starts. With `"hung"` it is cancelled 300 ms after the fake has written its transcript and waits, so every line it wrote is read first on both sides. Any other value, such as `"never"`, runs the whole `execute` without cancelling, for what `command` adds to a command line, such as Antigravity's prompt argument.

[fake/codex](fake/codex) stands in for `codex app-server`. Its scripts under [transcripts/codex](transcripts/codex) say when to read a request line, which lines to send and whether to wait, exit or close its output. It appends every request line it reads to the file `FAKE_LOG` names. The scripts read each request before they send anything that depends on it, so the log does not depend on timing. The reference test `codex_runs_match_the_kern_reference` runs each script through the real `codex::communicate`, as `configured` starts the server, and appends the logged requests to the events as `sent` lines, with the project folder written as `@ROOT@`.

The same fake stands in for Grok's `agent stdio`. [grok_inputs.py](grok_inputs.py) writes its scripts to [transcripts/grok](transcripts/grok), each with the profile's arguments and the arguments the fake must get, and `grok_runs_match_the_kern_reference` runs them through the real `grok::communicate`. A permission request P3 would put to the user waits for an answer from its approval channel, which the reference cannot give, so those scripts go to [transcripts/grok_ask](transcripts/grok_ask) and the check requires the runner to refuse each. A Grok case with `cancel` runs through `execute` like the others, with `grok` on the path leading to this fake.

[serde_inputs.py](serde_inputs.py) writes the texts in [serde/inputs.jsonl](serde/inputs.jsonl): a text for each error serde_json names, the edges of its numbers, escapes, nesting and positions, and seeded mutations of the transcript lines. The test `serde_messages_match_the_kern_reference` records what P3 reports for each, `ok` or its `Invalid JSON:` message, in [reference/serde.jsonl](reference/serde.jsonl). [serde_main.kn](serde_main.kn) runs [serde.kn](serde.kn) on every text for the check.

[plain_inputs.py](plain_inputs.py) writes [transcripts/plain](transcripts/plain): each `NAME.out` holds what the fake writes to standard output for a command line that is not stream-json, and `NAME.case` the profile's command and arguments, standard error, exit status or signal. The test `plain_runs_match_the_kern_reference` runs them through the same `communicate`, joining consecutive text events because where a read splits the output follows the pipe's timing; [compare.py](compare.py) joins the runner's text events the same way. Cases that test a UTF-8 error's index, which counts from the first byte not yet shown, write their output in one write or after a pause, so the reads split it the same way on both sides. [claude_inputs.py](claude_inputs.py) and [codex_inputs.py](codex_inputs.py) write [transcripts](transcripts) and [transcripts/codex](transcripts/codex) the same way; rerun one after editing it, then write the reference again.

[launch_inputs.py](launch_inputs.py) writes [transcripts/launch](transcripts/launch): each case is a request, with the profile's command, arguments, name and account folder, its project folders, whether it is watched or delegated, the programs to take away, the files attached to it, its TMPDIR and the folders to make first. `launches_match_the_kern_reference` in `src/provider/kern_reference/launch.rs` lays out a fresh folder for each, with folders, a link, a file, a folder whose name JSON must escape, and a `bin` folder where every command name leads to [fake/launch](fake/launch), beside a program without execute permission and one that is not a program. It runs the request through the whole `execute` in a child test process whose environment is exactly a fixed list: its path is that `bin` folder alone, so no real provider can be found, and stale or placeholder values show which variables are set, kept or removed. Attached files are staged with `Store::stage_in` and saved with `TurnFiles::save` for a message, as `run_with_files` does before `execute`. fake/launch appends its arguments, folder, environment, input and what TMPDIR holds (each entry's mode, size and SHA-256) to a report and answers in the shape the command line expects; as `codex app-server` it answers the handshake and the turn, and reports the four requests it read. The reference holds the events, then the report, then anything still in TMPDIR after the run, with the folder written as `@BASE@` and the random part of the files' folder as `XXXXXX`; [compare.py](compare.py) lays out the same folder, writes each attached file's bytes under it for `--file`, and runs the runner P3 would pick.

[limit_inputs.py](limit_inputs.py) writes [transcripts/limit](transcripts/limit): turns that show part of an answer, then wait with their streams open for longer than the hour. The ignored test `time_limits_match_the_kern_reference` runs them side by side through the whole `execute` and takes the hour, so it runs only when asked, with the test binary copied out of the build folder so that it does not hold `bin/guard`:

```sh
P3_KERN_REFERENCE=write ./tests --exact provider::kern_reference::time_limits_match_the_kern_reference --ignored
```

`check` builds copies of [claude.kn](claude.kn) and [codex.kn](codex.kn) whose limit is 3 seconds and compares them with that reference.

The runner learns of a cancellation through the descriptor named by `P3_CANCEL_FD`: the turn is cancelled once that descriptor is readable, with data or at its end. [compare.py](compare.py) passes a pipe and closes its write end at the same moments.

| Event | Fields |
| --- | --- |
| `context` | `tokens` |
| `preview`, `confirmed`, `reply` | `text` |
| `tool` | `name`, `state`, `detail`, `id` |
| `usage` | `rows`, followed by that many `model_usage` lines with `model`, `uncached`, `cached`, `cache_write`, `output`, `reasoning` and `cost` (the binary64 bits) when known |
| `error` | `message` |

Rust keeps a tool's id only as its BLAKE3 hash. The generator finds the transcript string with that hash, so the reference carries the id itself. A brainshell tool has no id, and its event no `id`.

## Limits that differ from Rust

Each is an explicit failure with a message on standard error and status 2, never a different result.

For Codex:

- Every line is checked by [serde.kn](serde.kn) before Kern's decoder reads it. A line serde_json accepts but the decoder rejects is refused; the only known one holds a number within one unit of the largest binary64 value (see gaps).
- serde_json writes a request id again from its own reading of it, so an id that is a fraction, an object or a list is refused. Strings, integers, booleans and null are echoed exactly.
- The prompt holds at most 16 MiB, a thread, turn or model id 1 MiB, and one request 104 MiB of JSON.
- An object of command actions with more than 256 members is refused.
- `execute` also steers a turn with inbox notices, whose tag it writes to `GIT_REFLOG_ACTION`, and pull request checks follow commands that create one. Neither is ported yet.

For Grok:

- A permission request P3 would put to the user is refused: answering it needs an approval channel through the store (`structured::permission`), which is not ported.
- When that decision depends on the size of a `rawInput` holding a fraction, an exponent or an integer beyond 64 bits, which serde_json writes in its own float form, or more than 8 MiB of compact JSON, the request is refused as of unknown size.
- Request ids are echoed as for Codex. The prompt holds at most 16 MiB, the session id 1 MiB, and option and model values cannot be empty (see gaps).
- The runner is given the program to start; P3 runs `grok` from the path with the stock profile, and the caller decides that.

For Claude:

- The prompt holds at most 16 MiB and one argument 128 KiB.
- One event's JSON holds at most 64 MiB, so a 32 MiB tool id made of control characters cannot be written.
- A `modelUsage` object is sorted in a 64 MiB buffer with 8,388,608 words of workspace, about 700,000 members.
- An empty argument, as in `--tools ""` or `opencode run --model ""`, cannot be passed yet (see gaps).
- A `bs` whose usage offers the structured protocol is refused, since that path is not ported. P3's own command is refused. The notice hooks and pull request checks are not ported yet.
- A plain provider that dies by a signal whose default action dumps core is refused after it is stopped, because `reap` does not say whether it dumped core and Rust's status text says so.

For every runner:

- The launch options hold at most 1 MiB, 256 project folders and one argument of 128 KiB each. Folders and the profile name must be UTF-8, as Rust's strings are.
- A program that cannot start, a files' folder that cannot be made or a file that cannot be written is reported with Rust's text for 19 common errnos; any other errno stops the runner.
- The folder check is the same comparison, made one component at a time without following links, so a folder that changes while it is checked can be judged at a different moment than Rust would.
- An attached file's bytes come from the path `--file` names, read whole into a buffer one byte larger than 50 MiB, and must not change while they are saved. What happens before that in P3 belongs to the store: a draft's token, the 512 MiB limit on all drafts, and committing the file to the message. At most 256 files can be given. A name must be UTF-8, and a name holding NUL cannot be given at all, since an argument cannot carry it, where `stage_in` would reject it as invalid.
- TMPDIR, or `/tmp` when it is unset, must be an absolute UTF-8 path without control characters, links or `..`. Rust follows links and resolves `..` when it canonicalizes the files' folder, and joins an empty or relative TMPDIR to the working folder; the runner refuses these. When the folder cannot be made, the message names its path as Rust's `Debug` does for such a path, with quotes and backslashes escaped.
- The 512 MiB total and the 80 MiB of images are checked as `save` checks them, but no case reaches them, since that takes hundreds of MiB of files.
- When the run ends the runner removes the files it wrote and then the folder, so the folder stays if the provider left something in it, where dropping a `TempDir` removes everything.
- The check runs the time limit's cases on test builds whose limit is 3 seconds, so it shows what a turn ends with but not that the hour itself is kept; the reference behind it did run for the hour. Grok's limit is the same code without a case of its own. Rust checks for a cancellation every 50 ms and the runner at once, which no case can observe.

## Kern gaps

| Gap | State |
| --- | --- |
| Tasks could not start a child process, talk to it through pipes or keep a deadline | Closed by Kern 8d2f2f0 (`spawn`, `reap`, `kill`, `waitfds`, `monotonic`, `getenv`) |
| JSON lines could not become records, nor records JSON | Closed by Kern 0219c46 (`json`, `jsonmap`, `jsonwrite` on layouts), a5e100b (numbers beyond binary64 rejected as serde_json does), e02f0a5 (elements past the last row counted, nulls present) |
| Sorting and deduplicating object members | Used the compact writer's sorted mode (`jsonwrite` mode 2), already in Kern |
| UTF-8 checks and Unicode white space | Used `utf8` and `text/props/white_space.kn`, already in Kern |
| A list or table holds at most 256 values | Worked around: [pow10.kn](pow10.kn) splits serde_json's 309 powers of ten in two lists |
| A spawn spec cannot hold an empty argument, because an empty field starts the environment edits | Open |
| `reap` reports a signal but not whether it dumped core, which Rust's `ExitStatus` shows | Open: the plain path refuses a death by a signal that can dump core |
| Kern's JSON decoder rejects a number exactly when it exceeds binary64, while serde_json without `float_roundtrip` rejects it when its approximate product overflows. A line with a number within one unit of the largest binary64 value can be accepted by one and rejected by the other. The runners match serde_json for the costs they read and for the numbers it rejects | Open |
| A task string literal has no escapes, so a request's quotes and brackets come from `jsonwrite` on layouts, with single bytes written for the joins a layout cannot express (a list of objects) | Worked around in `send_turn` |
| Kern's JSON decoder reports only an errno for malformed input, not the kind and position that serde_json's message names | Worked around: [serde.kn](serde.kn) checks each line as serde_json does and names its first error. A byte offset from `json` would still help other programs say where a line breaks |
| No shortest round-trip binary64 formatting, which serde_json uses to write a float again | Open: Codex refuses fractional request ids |
| A repeated nested object member is reset before the later one is decoded, as serde_json keeps only the last | Confirmed in Kern; the `duplicate_keys` script relies on it |
| A task map keys only 32-bit integers (`map32`), so a set of byte strings such as tool ids needs its own table | Worked around in `find_slot`: an open table of 524,288 slots probed from an FNV-1a hash (`wrap_mul`, `bxor`), with every id kept whole and compared |
| No way to resolve a path to its canonical form, which `folder::verify` compares a project folder with | Worked around in `l_folder`: each component inspected with `filemark`, which does not follow links |
| No text for an errno, which Rust's `io::Error` shows after a failed start | Worked around in `l_strerror`: glibc's text for 19 errnos a start or a write can report |
| A task cannot include another file, its globals must all come before its procedures, and layouts come before the task, so a fragment with globals and records of its own is spliced in three parts | Worked around by `check`'s `splice`, with [launch_layouts.kn](launch_layouts.kn), [launch_vars.kn](launch_vars.kn) and [launch.kn](launch.kn) |
| No random numbers in a task, which name the attached files' folder | Worked around in `l_random`, which reads `/dev/urandom` with `open` and `read` |
| Kern's compact JSON writer escapes DEL as `\u007f`, which serde_json writes as is, and keeps each number's text, which serde_json rewrites for floats | Worked around in `serde_len`, which counts the escape as one byte and refuses floats. A serde_json-compatible spelling would let other programs write JSON byte for byte |

## Next

A runner that refuses a line or a limit kills the provider's process group before it exits, and `check` fails if any fake outlives its run.

The runners share [launch.kn](launch.kn), spliced in after its globals from [launch_vars.kn](launch_vars.kn) and its layouts from [launch_layouts.kn](launch_layouts.kn). Their process and line code is still shared by copy (`bad_length`, `check_utf8`, `label`, `shut`, `cancel_fd`, and `wait_for`, `send`, `next_line` and `settle` between Codex and Grok) and could move into fragments the same way.

1. Let a spawn spec carry empty arguments, then accept `--tools ""`, and let `reap` report a core dump; both wait for another agent's uncommitted changes to the Kern process files.
2. Port the structured RPC providers in `src/provider/structured.rs`, which can reuse [grok.kn](grok.kn)'s frame and [serde.kn](serde.kn). Their permission requests, and Grok's, wait for the store agent's approval channel.
3. Port `execute`'s dispatch between the runners, which compare.py's `launch_command` now does by hand, then the inbox: its tag in `GIT_REFLOG_ACTION`, the notices it adds before the prompt and Claude Code's `--input-format stream-json` when it steers a turn.
