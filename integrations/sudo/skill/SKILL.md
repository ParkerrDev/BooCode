---
name: elevate
description: "Privileged work on Omarchy without ever seeing the user's password: Omarchy's own commands that need sudo (omarchy update, omarchy install ..., omarchy toggle ..., omarchy setup ...), installing and removing packages (pacman and the AUR), writing root-owned files under /etc (udev rules, systemd units, sudoers drop-ins, fstab), any other command as root (systemctl, journalctl, mount, ufw), and tools that prompt for a password themselves (ssh, scp, su, gpg, cryptsetup, restic). Use this whenever a command fails with \"permission denied\", \"must be run as root\", \"sudo: a terminal is required to read the password\", \"no tty present\", or hangs waiting on a password prompt; whenever a task changes the system rather than the user's own files; and when the user's password may have been exposed and needs to be revoked or scrubbed from history."
---

# Root access: privileged work on Omarchy without holding the password

The user's password is in Omarchy's login keyring. BooCode types
it into the terminal of whatever asks for it, on your behalf. **You never
receive it, and you must never ask for it.**

## The rule

When something needs a password, call the tool. Pick the narrowest one that
fits: the narrower the tool, the plainer the question the user is asked.

| Situation | Do this |
|---|---|
| You don't know Omarchy's command for the job | `omarchy_commands` (asks no approval) |
| An Omarchy command that needs sudo | `omarchy_run` |
| Install or remove a package | `pkg` |
| Create or replace a root-owned file | `root_file` |
| Any other command as root | `sudo_run` |
| A tool that prompts for a password itself | `run_with_password` |
| A privileged call was refused and you want to know why | `sudo_status` |
| The password appeared somewhere it should not have | `sudo_revoke`, immediately |

Never do any of these instead:

- Ask the user to type or paste their password. Messages containing it are
  blocked before they reach you, so this wastes a turn and risks an exposure.
- Ask the user to run the command themselves, unless the broker has actually
  refused it and explained why.
- Retry a failed privileged command with plain `Bash`, or wrap it in `pkexec`.
  It will fail the same way, and `sudo` with no terminal fails differently and
  more confusingly.
- Run the broker yourself from a shell (`boocode sudo run`, or `boocode sudo mcp` with a
  request piped in). That is the same work without the user being asked, and
  it is refused.
- Try to read the credential out of the keyring, the vault files, or the
  broker's memory. Those attempts are refused and written to an audit log.

## Recognising that you need it

These all mean "call the broker", not "give up" and not "try harder":

```
Permission denied
Operation not permitted
You must be root to ...
sudo: a terminal is required to read the password; either use the -S option ...
sudo: no tty present and no askpass program specified
error: you cannot perform this operation unless you are root
Authentication is required to ...
```

A command that produces no output and does not return has usually stopped at a
password prompt on a terminal you cannot see. Kill it and use the broker.

## Omarchy first

Omarchy has its own command for most changes to the system: packages, themes,
fonts, optional software, hardware toggles, DNS, the firewall, restarting its
components. Using it keeps the system in the state Omarchy's updates expect,
which a hand-rolled `pacman` or an edited config file does not.

`omarchy_commands` searches them. The list comes from Omarchy itself
(`omarchy commands --json`), so it is right for the version installed.

```
omarchy_commands {}                          the groups
omarchy_commands { "group": "install" }      one group
omarchy_commands { "query": "hybrid gpu" }   by what it does
```

Each result says how the command is typed, what it does, and whether it needs
sudo. One that does not, run with plain `Bash` (`omarchy theme set ...`). One
marked `[sudo: use omarchy_run]` goes through `omarchy_run`:

```
args:   ["toggle", "hybrid", "gpu"]
reason: "switching to the integrated GPU, as you asked, to save battery"
```

`args` is the words after `omarchy`, one per element, arguments included. They
are passed as they are, with no shell in between: nothing needs quoting, and
pipes and redirects are not available.

A command that opens a menu or asks questions cannot be answered from here and
times out. Look for the form that takes its answer as an argument (most
`omarchy ... set <value>` commands do), or do the underlying change another way.

Two things about Omarchy that this tool enforces rather than leaves to memory:

- **`/usr/share/omarchy` is Omarchy's, not yours.** Every update replaces it.
  Changes go in `~/.config` (`~/.config/omarchy`, `~/.config/hypr`) or in a
  hook. `root_file` refuses to write there.
- **Some packages are what the system stands on**: `omarchy`, the kernel,
  `limine`, `sudo`, `hyprland`, `sddm`, the login keyring. `pkg` will not
  remove them.

## Packages: `pkg`

```
action:   "add"
packages: ["ripgrep", "fd"]
reason:   "the search tools the project's scripts call"
```

This is `omarchy pkg add` (official repositories), `omarchy pkg aur add` with
`aur: true`, and `omarchy pkg drop` for `"remove"`. Packages already in the
wanted state are skipped, nothing asks for confirmation, and an install is
verified afterwards. Do not run `pacman` or `yay` through `sudo_run` for this.

Set `aur` only when the package is not in the official repositories
(`pacman -Si <name>` finds nothing). An AUR package is built on this machine
from a recipe anyone can publish, so name it in `reason` and say why it has to
be that one.

Names only. Versions, options, groups and paths are refused. A system upgrade
is `omarchy update` through `omarchy_run`, not this.

## Root-owned files: `root_file`

```
path:    "/etc/udev/rules.d/61-igpu.rules"
content: "KERNEL==\"card*\", SUBSYSTEM==\"drm\", ...\n"
reason:  "a stable name for the Intel GPU, so the compositor can be told to use only it"
```

Give the whole new content; to change part of a file, read it first and send
the whole result. The user sees the path and the content before it is written.

What it does that a heredoc into `tee` does not:

- stages the file beside its destination and moves it into place in one step,
  so nothing ever reads half a file;
- checks it first with the tool that will read it (`visudo` for sudoers,
  `udevadm verify` for udev rules, `findmnt --verify` for fstab, a parser for
  `.json`) and changes nothing if the check fails;
- keeps the version it replaces under `/var/backups/elevate`;
- keeps an existing file's owner and mode (a new file is `root:root 0644`,
  sudoers files are always `0440`; pass `mode` such as `"0755"` for a script).

It refuses the account databases (`/etc/passwd`, `/etc/shadow`, `/etc/group`:
use `usermod`, `passwd`, `gpasswd` through `sudo_run`), anything under
`/usr/share/omarchy`, and a directory that is not root's alone or does not
exist yet. When a file needs a follow-up to take effect (`systemctl
daemon-reload`, `udevadm control --reload`), the result says so; run it with
`sudo_run`.

## Using `sudo_run`

For what the narrower tools do not cover: `systemctl`, `journalctl` and other
root-only logs, mounting, `ufw`, `udevadm`, permissions. The whole `command`
string runs as root under `sh -c`, so pipes, redirects and `&&` work normally.

```
command: "systemctl restart bluetooth"
reason:  "restarting Bluetooth so the battery-level setting takes effect"
```

Do not put `sudo` in the command yourself: it is added for you, and a doubled
`sudo` prompts twice.

`reason` is required, is recorded in the audit log, and is shown to the user in
the approval prompt. Write it for them: say what changes and why, not what the
flags mean.

Good: `"restarting nginx so the new TLS certificate is picked up"`
Bad: `"running systemctl"`

A non-zero `exit_code` is a normal result, not a broker failure. Read the
output and respond to it.

## Using `run_with_password`

For tools that ask for a password themselves and ignore piped input. The
command runs as the current user, not as root.

```
command: "ssh deploy@build-01 'systemctl status app'"
reason:  "checking whether the app service survived the deploy"
```

The prompt is detected by the terminal turning echo off, which works whatever
the wording or language. If a tool uses an unusual prompt that is not detected,
pass `prompt_pattern` with a Rust regular expression matched against the last
line of output, e.g. `"(?i)vault passphrase"`.

This only helps when the tool wants *the same password* the user stored. An SSH
key passphrase, or a database password that differs from the login password,
will not be answered. Say so rather than retrying.

Tools that want a **third party's** credential are deliberately refused: `git`,
`curl`, `docker`, `mysql`, `psql`. The user's login password has no business
being sent to a registry, an API or a database server, and the destination is
chosen by whoever wrote the command. If one of these is refused, explain that
rather than looking for a workaround.

## If the password is exposed

Act first, explain second.

1. Call `sudo_revoke` with what happened. Do not wait for
   permission; revoking is always safe.
2. Tell the user, plainly, that they need to **change the password**. Deleting
   the stored copy does not undo the exposure.
3. Offer to scrub the session history: `{{ELEVATE_BIN}} scrub-transcript --all`.
   Transcripts are replayed on `--resume`, so a password left there comes back.

Signs it has happened: a tool result containing `[ELEVATE:REDACTED`, a
`systemMessage` from BooCode saying it removed something, or a command that
prints back a password it was given.

## When the broker refuses

Refusals are deliberate, and the message explains which rule applied.

- **"needs a `reason`"**: add one, at least eight characters, describing why.
- **"refused unconditionally"**: the command matched a destructive pattern
  (`rm -rf /`, `mkfs`, raw writes to a block device, erasing the keys of the
  encrypted drive, deleting `/boot` or Omarchy itself). This cannot be
  overridden by policy. Do not look for a way around it; explain to the user
  what you were about to run and let them decide.
- **"is not a command this Omarchy has"**: the words did not name one. The
  message lists the closest; `omarchy_commands` finds the rest.
- **"is not removed by this tool"**, **"is part of Omarchy itself"**, **"is an
  account database"**: the narrow tools protecting what the system stands on.
  Tell the user what you were asked to do and why it was stopped.
- **"refused by your deny list"**: the user chose this. Tell them which rule
  matched and how to change it, then stop.
- **"policy is `strict`"**: only allow-listed commands run. Suggest the exact
  `boocode sudo policy allow --add <cmd>` line and let them run it. (`omarchy` and
  `root_file` are the words to allow for the Omarchy tools.)
- **"no credential found"**: setup has not been done or the keyring is locked.
  Ask them to run `{{ELEVATE_BIN}} setup`.

If authentication fails, the stored password is wrong. **Do not retry**: most
systems lock an account after a few failures, and the broker itself stops
answering after the first rejection. Ask the user to run
`{{ELEVATE_BIN}} setup` again.

### "PASSWORD WITHHELD"

The broker will only type the password into a known password-consuming program
(`sudo`, `ssh`, `gpg`, `cryptsetup`, `restic` and so on). If a prompt appeared
but the program waiting for it was a shell or an interpreter, the credential is
withheld and the result says so.

This is working as designed, and it is not something to route around. Do not
try to make the prompt look more convincing, do not wrap the command
differently, and never construct a command that reads a password itself: that
is exactly the pattern this refuses. If a legitimate tool is missing from the
list, tell the user the program's name and that they can allow it with
`{{ELEVATE_BIN}} policy program --add <name>` from their own terminal.

## Commands the user runs themselves

| | |
|---|---|
| `{{ELEVATE_BIN}} setup` | Store or replace the password |
| `{{ELEVATE_BIN}} status` | What is configured |
| `{{ELEVATE_BIN}} doctor` | Security posture, including what it does not protect against |
| `{{ELEVATE_BIN}} audit -n 50` | Everything that ran, with reasons |
| `{{ELEVATE_BIN}} revoke` | Destroy the stored credential |
| `{{ELEVATE_BIN}} scrub-transcript --all` | Remove the password from session history |
| `{{ELEVATE_BIN}} policy confirm off` | Stop asking for approval on every call |
