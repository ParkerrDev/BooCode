---
name: keep
description: "The person's persistent password manager for agents (the keep MCP server): saved API keys, tokens, passwords and passphrases used by name without ever seeing them. Use whenever a task needs a credential: an API key or token for a command or script (GITHUB_TOKEN, OPENAI_API_KEY, a database URL), a password or passphrase a command prompts for (ssh, gpg, psql, mysql, restic, openssl), a site login to fill in agent-browser, a new password for a sign-up, or making a T3 Code request_secret value permanent. Also when the person asks what secrets are saved, wants one named, described, noted or removed, or asks what used one."
---

# keep: saved secrets, used by name, never seen

keep holds the person's secrets in their login keyring, each under a short
name with a label, an optional username, a note and rules the person set.
You use a secret by handing it to what needs it. **You never receive a value,
and you never ask the person to paste one into the chat.**

## The rule

| Situation | Do this |
|---|---|
| A task may need a credential | `keep_list` first (try a `query`: the service, the site, the variable) |
| It is saved | Use it: `keep_run`, `keep_type` or `keep_fill` |
| It is missing | `keep_ask`: the person gets a notification, clicks, types it in a private window |
| You are in T3 Code and prefer its card | `request_secret` with `delivery: "file"`, then `keep_import` with that file |
| A sign-up or rotation needs a new password | `keep_generate`, then `keep_fill` it into the form |
| A secret's name or note is unclear or out of date | `keep_describe` (rename, label, note) |
| The person wants one gone | `keep_forget` (they confirm on a notification) |
| What used a secret, and when | `keep_audit` |

## Using a secret

- **A command or script** (`keep_run`): the secret is in its item's variable
  (`env`, by default the name in capitals: `github-token` gives
  `GITHUB_TOKEN`). With `as_file: true` it is in a 0600 file whose path is in
  `GITHUB_TOKEN_FILE`, removed afterwards: use that for tools that read a key
  from a file. Several secrets at once: `names: ["a", "b"]`.
  ```
  keep_run names=["github-token"] command="gh api user --jq .login" reason="check which account gh uses"
  ```
  Refer to the variable in the command (`"$GITHUB_TOKEN"`); never write the
  value, and never echo, encode or send it anywhere it was not meant to go.
  Output comes back with every saved secret redacted.
- **A password prompt** (`keep_type`): runs the command on a terminal and
  types the secret once, at the prompt, if the program asking is one the
  secret lists. Prompts keep does not recognise need `prompt_pattern`.
- **A web page** (`keep_fill`): open the page in agent-browser, take a
  snapshot, then fill the field by its `ref`. keep reads the tab's real
  address and fills only on the secret's domains. `field: "username"` fills
  its username.

## Asking for one

`keep_ask` with a plain `name`, a `label` the person will recognise, a
`reason` that says what you are doing, and whatever you know: `username`,
`domains`, `env`, `programs`, `uses` and a `note`. The person sees all of it
before typing, and chooses there whether you must ask before each use. It
waits a few minutes (the tool says how many); `declined` or `timed out` means
carry on without it
and tell the person, not ask again at once.

For something needed only for this task, such as a one-time code or a demo
login, add `hours`: the secret is deleted after that. Without `hours` it lives as
long as the person set, which is for good unless they changed it. The person
sees it and can choose another time. In BooCode the request is a card in its window.

## Naming and notes

Give every secret a short lowercase name that says what it unlocks
(`github-token`, `db-prod`, `aws-personal`, `ssh-jarvis-passphrase`), and a
note with what you learned: where it is used, which account, when it expires,
what script needs it. Update the note with `keep_describe` when that changes.
Notes are shown to every agent, so put context in them, never a value.

## What only the person can change

What a secret may be used for (`uses`), where (`domains`), by what
(`programs`) and whether you must ask each time belong to the person, through
`keep edit NAME` at their own terminal. When a tool refuses because of one of
these, tell the person the exact command, for example:

```
keep edit github-token --programs gh,git
keep edit github-token --trusted        # stop asking before each use
```

They also decide, in BooCode or with `keep settings`, whether you may make
passwords without asking, ask to delete, or see usernames. When a tool says one
is off, or `keep_list` has no usernames, that is their choice: do not look for
the answer elsewhere. `keep_fill` still fills a username you cannot see.

## Secrets they already have in 1Password or Bitwarden

The person can bring them over themselves, in BooCode under Settings, Passwords,
or at their terminal. Tell them the command, and never open, read or convert the
export file yourself: it has every password in it.

```
keep import-file ~/Downloads/export.1pux     # also Bitwarden JSON and any CSV
keep export ~/keep.json                      # the other way, sealed with a password
```

Imported secrets have a note such as "Imported from 1Password, Private", and ask
before each use. One entry can be several items: `github`, `github-note`,
`github-recovery-code`. An item that came with several lines, such as a note or
an SSH key, can only be used with `keep_run`, best with `as_file: true`.

## Never

- Ask the person to type or paste a secret into the chat. `keep_ask` exists
  for that, and a prompt containing a saved secret is stopped before you see it.
- Read keep's items with `secret-tool`, a Secret Service library, or keep's
  hand-over files, or run `keep answer`, `add`, `edit`, `import-file`, `export`
  or `settings` yourself.
  Those are refused and logged.
- Put a value on a command line, in a file you write, in a commit, or in a note.
- Work around `[saved secret: NAME]`. It stands where a value was taken out of a
  message, a file or a tool result. Use the secret by that name instead.
- Retry a use the person turned down. Say what you needed and why.
