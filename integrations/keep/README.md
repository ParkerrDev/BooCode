# keep

A password manager for AI agents on [Omarchy](https://omarchy.org). Agents use
your API keys, tokens and passwords by name and never see them. You type a
secret once, and it stays saved in your login keyring.

```
You:    deploy the site
Agent:  [keep_list] netlify-token: "Netlify deploy token", note: used by deploy.sh
        [keep_run]  names=[netlify-token] command="./deploy.sh"
        → notification: "An agent wants to use Netlify deploy token"  [Allow] [Deny]
        exit 0, output with the token redacted
```

T3 Code's `request_secret` asks for a value, uses it once and forgets it.
keep is the same idea, except the secret is kept.

## What the agent gets

| Tool | What it does |
|---|---|
| `keep_list` | names, labels, notes, usernames, domains and rules. Never values |
| `keep_ask` | sends you a notification. Click it and a floating terminal opens, you type the value with echo off, and it is saved |
| `keep_import` | takes over a file written by T3 Code's `request_secret` (`delivery: "file"`), then deletes the file |
| `keep_generate` | makes a random password and saves it, for sign-ups |
| `keep_run` | runs a command with secrets in environment variables, or in 0600 files that are removed afterwards. The output is scrubbed |
| `keep_type` | types a secret at a password prompt (ssh, gpg, psql, openssl) on a pty |
| `keep_fill` | types a password or username into an agent-browser tab, only on the secret's domains |
| `keep_describe` | renames a secret, or changes its label or note |
| `keep_forget` | deletes a secret, after you confirm on a notification |
| `keep_audit` | lists what used which secret, when and why |

Every secret has a name, a label, an optional username, a **note** (context
such as where it is used and when it rotates) and rules that only you can
change:

- **uses**: any of `run`, `type` and `fill`.
- **domains**: the sites it may be filled into. A domain covers its subdomains.
- **programs**: when set, the only programs it may be given to. `keep_run`
  then runs the program directly, with no shell.
- **ask or trusted**: whether every use needs your Allow on a notification.
  New secrets ask.
- **temporary**: an end, in hours. After it the secret is deleted the next
  time keep looks. An agent can ask for a temporary one, and you decide.

## Your commands

```
keep ls                                  what is saved
keep add github-token --label "GitHub token for gh" --programs gh,git
keep edit github-token --trusted         stop asking before each use
keep edit github-token --domains github.com --uses run,fill
keep add demo-login --hours 24           gone after a day
keep rm github-token
keep log                                 the last uses
keep import-file ~/export.1pux           bring in another password manager's export
keep export ~/keep.json                  write what is saved, sealed with a password
keep settings request_minutes 15         what keep does by itself
```

`add`, `edit`, `rm`, `import-file`, `export` and `settings` only work at a real
terminal.

## Coming from 1Password or Bitwarden

`keep import-file PATH`, or Settings, Passwords in BooCode, reads:

- 1Password's `.1pux` and CSV
- Bitwarden's JSON, plain or password-protected, its zip and its CSV
- keep's own exports
- any CSV with a password column and a name, website or username column

It shows what it found and saves nothing until you say so. Bitwarden's
account-restricted export can only be opened by the account it came from, so
export the password-protected kind.

- **One secret, one item.** A login's password, its hidden fields and its note
  each become an item of their own: `github`, `github-recovery-code`,
  `github-note`. Notes can hold secrets, so their text is never put where an
  agent can read it.
- **Everything asks.** Each imported secret needs your Allow before every use
  unless you pass `--trusted`.
- **Names that are taken** are left alone. `--taken rename` saves the new value
  beside the old one, and `--taken replace` puts it in its place and keeps your
  rules.
- **Two-factor secrets** go to `twofa` with `--twofa`, when it is installed and
  unlocked. twofa lets agents use the codes of accounts added this way, until
  you turn that off for each with `twofa agent NAME off`. Without `--twofa`,
  each one is listed as not imported.
- **Left out, and listed by name:** archived and deleted entries, documents,
  passkeys, plain fields such as an expiry date, and any value over 1023 bytes,
  which is the most keep holds. An RSA key or a long note is over that. Old
  passwords in an entry's history are not brought over or listed.

Delete the export afterwards. Every saved secret is redacted from what agents
read, so a very common password also takes that word out of ordinary text.

## Taking it elsewhere

`keep export PATH` writes Bitwarden's password-protected JSON, which Bitwarden
and 1Password import. `keep export PATH --csv` writes Bitwarden's CSV, which
anyone who has the file can read. Name items to write only those. Both keep each
item's rules in a custom field called `keep`, so importing the file into keep
gives the same items back. Pass `--trusted` then, or all of them ask. An existing
file is never written over.

## Settings

`keep settings` shows them, `keep settings NAME VALUE` changes one, and BooCode
has them under Settings, Passwords. They are in `~/.config/keep/settings.json`.
If that file is damaged, agents get the cautious choice until you set it again.

| Setting | Default | What it does |
|---|---|---|
| `ask_each_use` | `true` | a newly saved secret asks before every use |
| `agent_hours` | `0` | how long a secret an agent asks for lives when it does not say, 0 for good |
| `clipboard_seconds` | `45` | how long a copied value stays on the clipboard, 10 to 300 |
| `request_minutes` | `5` | how long an agent's request waits for you, 1 to 60. The notification itself closes after 2 minutes unless this is over 5 |
| `agents_generate` | `true` | agents make and save new passwords without asking. When off, you get a notification |
| `agents_forget` | `true` | agents may ask you to delete a secret. When off, they cannot |
| `agents_list_usernames` | `true` | agents see the username beside each secret |

## Install

keep comes with BooCode: `bin/install` builds it, links `~/.local/bin/keep` to
it and links the skill and the OpenCode plugin where they are missing. BooCode
hands its agents keep's hooks for each run. For Claude Code used by itself,
add `keep hook pre-tool-use`, `post-tool-use` and `user-prompt-submit` to its
settings. Register `keep mcp` as a stdio MCP server, which the MCP sync does
from its manifest, with a timeout of at least 7 minutes, because `keep_ask`
waits up to 2 minutes for a click and 5 for you to type. Raise it when you
raise `request_minutes`.

It needs `secret-tool` (libsecret), `notify-send` and, for `keep_fill`,
agent-browser. It shares BooCode's sudo broker (`integrations/sudo`): the locked
page each secret is held in, the scrubber that knows a secret's encodings,
and the pty that types into a prompt.

## How a secret stays out of the agent

- Values only travel to `secret-tool` on stdin and come back on stdout. They
  never go on a command line, in a log or in a tool's answer. Every buffer
  that held a value is wiped.
- Each item's description is stored as attributes on the keyring item itself.
  There is no index file an agent could edit to widen a secret's rules.
- Every tool answer, every line of the audit log, and the output of every
  command run with a secret is scrubbed of all saved secrets. That includes
  their base64, hex, percent and JSON-escaped forms, each replaced by a marker
  of the same length.
- Hooks: `PreToolUse` refuses `secret-tool lookup`/`search` on keep's items,
  direct Secret Service libraries, keep's hand-over files and settings, and
  running `keep answer`, `add`, `edit`, `import-file`, `export` or `settings`
  by hand. `PostToolUse` rewrites any tool
  result that holds a saved secret. `UserPromptSubmit` stops a message with
  a saved secret in it before the model sees it.
- OpenCode gets the same rules from `plugin/opencode/keep.js`. Codex takes
  `keep hook post-tool-use --codex` as a hook. BooCode passes it by itself.
- `keep_fill` asks the browser where the tab really is before typing, so a
  page cannot pass itself off as another domain.

## When one gets out

Every time a hook or an app takes a saved secret out of a text, keep writes a
line to `~/.local/state/keep/exposures.jsonl`: which secret, where it was, when,
and whether a model had read it by then. The line has no value in it. It goes
away when you save a new value or say that you know.

## In BooCode

BooCode uses keep as its password manager when it is installed. You answer an
agent's request on a card in the window, see, change, import and export what is
saved under Settings, Passwords, and get a notice for each exposure. Every
message, attached file and reply goes through `keep app`, which takes one JSON
request on standard input. Anyone may ask it whether a text holds a secret. The
rest only works when BooCode itself is the program that started it, and no
answer holds a value.

## What it does not protect against

keep runs as you, and so does the agent. A determined agent with a shell can
reach your keyring the way keep does. The hooks catch the obvious ways and the
honest mistakes, not every spelling of them. A command you allow
`keep_run` to run gets the secret. A command written to leak it, for example
by sending it to a server or encoding it in a way the scrubber does not know,
will leak it. Read the command on the Allow notification before you click.
Mark a secret trusted only when you would let the agent run anything with it.

## Checks

```sh
scripts/check    # fmt, clippy with every warning an error, tests, text rules
```

The pre-push hook runs the same script (`git config core.hooksPath .githooks`).
