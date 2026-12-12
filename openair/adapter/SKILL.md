# OmarchyCode sessions

Use the paired host's OpenAir plugin permission. Each action runs
`~/.local/bin/omarchycode` against the host's default workspace.

- `activity` takes `{}` and counts running and total threads.
- `inspect` takes `{"thread":7}` and reports status, live turn ID, whether
  OpenAir can stop that turn, and whether a stop is pending.
- `stop` takes `{"thread":7,"turn":"<live ID>"}`. Use only on a request to
  stop that exact task. The local owner can use `omarchycode openair-stop
  7 TURN allow` or replace `allow` with `deny` to revoke. The grant expires
  on use or when the turn ends. A successful request queues cancellation.
  Call `inspect` again to check the outcome. A task may have finished first.

No action grants itself permission, returns conversation text, paths or
account names, or accepts a command. A stale ID cannot stop a new turn.
