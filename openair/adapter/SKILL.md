# BooCode sessions

Use the paired host's OpenAir plugin permission. Each action runs the
host's installed BooCode command through its `tasto` compatibility link.
The plugin never receives prompts, account details or shell commands.

- `activity` takes `{}` and counts running and total threads.
- `inspect` takes `{"thread":7}` and reports status, live turn ID, whether
  OpenAir can stop that turn, and whether a stop is pending.
- `launch` takes `{"thread":7,"ticket":"<one-time code>"}`. Only do this
  for a launch the host owner has requested. The owner prepares the
  exact prompt on the host with `boocode openair-ready 7 < prompt.txt`.
  Use the thread and ticket from the first output line. Keep that process
  running. The ticket lasts up to 120 seconds and can start one turn.
  A successful result means the host accepted the turn. Use `inspect` to
  follow it, including after a lost reply. Never repeat a launch on an
  uncertain result. An edit, a different provider or another intervening
  turn requires a new preparation.
- `stop` takes `{"thread":7,"turn":"<live ID>"}`. Use only on a request to
  stop that exact task. The local owner can use `boocode openair-stop
  7 TURN allow` or replace `allow` with `deny` to revoke. The grant expires
  on use or when the turn ends. A successful request queues cancellation.
  Call `inspect` again to check the outcome. A task may have finished first.

Launching grants no stop permission. The owner can cancel a pending
launch by exiting the foreground command before a request arrives.
Keep the code private. The owner can set a shorter window with
`boocode openair-ready 7 30 < prompt.txt` for 30 seconds.
