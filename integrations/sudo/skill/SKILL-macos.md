---
name: elevate
description: "Privileged work on macOS without ever seeing the user's password: installing and removing Homebrew formulae and casks (as the user, since Homebrew rarely needs root), writing root-owned files under /etc, /Library and /usr/local (LaunchDaemons, sudoers drop-ins, hosts, pf rules), any other command as root (launchctl, pfctl, diskutil, dscacheutil, softwareupdate), and tools that prompt for a password themselves (ssh, scp, su, gpg, restic). Use this whenever a command fails with \"permission denied\", \"Operation not permitted\", \"must be run as root\", \"sudo: a terminal is required to read the password\", \"no tty present\", or hangs waiting on a password prompt; whenever a task changes the system rather than the user's own files; and when the user's password may have been exposed and needs to be revoked or scrubbed from history."
---

# Root access: privileged work on macOS without holding the password

The user's password is in their login Keychain. BooCode types it
into the terminal of whatever asks for it, on your behalf. **You never receive
it, and you must never ask for it.**

## The rule

When something needs a password, call the tool. Pick the narrowest one that
fits: the narrower the tool, the plainer the question the user is asked.

| Situation | Do this |
|---|---|
| Install or remove a Homebrew formula or cask | `pkg` |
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
- Retry a failed privileged command with plain `Bash`, or ask for
  administrator privileges through `osascript` (`do shell script ... with
  administrator privileges`). That puts a password dialog in front of the
  user for a command they have not seen.
- Run the broker yourself from a shell (`boocode sudo run`, or `boocode sudo mcp` with a
  request piped in). That is the same work without the user being asked, and
  it is refused.
- Try to read the credential out of the Keychain (`security
  find-generic-password`), the vault files, or the broker's memory. Those
  attempts are refused and written to an audit log.

## Recognising that you need it

These all mean "call the broker", not "give up" and not "try harder":

```
Permission denied
Operation not permitted
You must be root to ...
sudo: a terminal is required to read the password; either use the -S option ...
sudo: no tty present and no askpass program specified
must be run as root
```

A command that produces no output and does not return has usually stopped at a
password prompt on a terminal you cannot see. Kill it and use the broker.

Two failures that the broker cannot fix, so say so rather than retrying:

- **"Operation not permitted" under `/System`, `/usr` (but not `/usr/local`),
  `/bin` or `/sbin`.** Those are sealed by System Integrity Protection, and
  root cannot change them either.
- **"Operation not permitted" reading the user's own `~/Library/Mail`,
  `Messages`, `Safari` and the like.** That is privacy protection (TCC), which
  asks for an app's permission in System Settings, not for a password.

## Packages: `pkg`

```
action:   "add"
packages: ["ripgrep", "fd"]
reason:   "the search tools the project's scripts call"
```

This is `brew install --formula`, or `brew install --cask` with `cask: true`,
and `brew uninstall` for `"remove"`. **It runs Homebrew as the user, not as
root**: Homebrew owns its prefix and refuses to run under `sudo`. The stored
password is only typed when a cask's installer asks for it (a `.pkg` installer,
a driver, a system extension), so most calls never use it at all.

Never run `brew` through `sudo_run`, and do not run `brew install` from plain
`Bash` either when it might prompt: `pkg` answers the prompt, plain `Bash`
hangs on it.

Set `cask` for applications and other casks (`brew info --cask <name>` finds
it). Names only, with a tap prefix allowed (`owner/tap/name`). Versions,
options and paths are refused. Updating everything is `brew upgrade` from plain
`Bash`, not this.

## Root-owned files: `root_file`

```
path:    "/Library/LaunchDaemons/com.example.backup.plist"
content: "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist ...\n"
reason:  "a daemon that runs the nightly backup as root"
```

Give the whole new content; to change part of a file, read it first and send
the whole result. The user sees the path and the content before it is written.

What it does that a heredoc into `tee` does not:

- stages the file beside its destination and moves it into place in one step,
  so nothing ever reads half a file;
- checks it first with the tool that will read it (`visudo` for sudoers,
  `plutil -lint` for `.plist` files, a parser for `.json`) and changes nothing
  if the check fails;
- keeps the version it replaces under `/var/backups/elevate`;
- keeps an existing file's owner and mode (a new file is `root:wheel 0644`,
  sudoers files are always `0440`; pass `mode` such as `"0755"` for a script).

It writes under `/etc` (which is `/private/etc`), `/Library` and `/usr/local`,
and only into a directory that is root's alone and already exists. It refuses
the account files (`/etc/master.passwd`, `/etc/passwd`, `/etc/group`: Directory
Services keeps those, so use `dscl`, `sysadminctl` or `dseditgroup` through
`sudo_run`) and everything under the sealed system folders. When a file needs
a follow-up to take effect (`launchctl bootstrap system ...` for a new
LaunchDaemon, `pfctl -f /etc/pf.conf`, `dscacheutil -flushcache` after
`/etc/hosts`), the result says so; run it with `sudo_run`.

On a Mac with Homebrew under `/usr/local`, that tree belongs to the user, not
root, and `root_file` refuses it: write those files as the user.

## Using `sudo_run`

For what the narrower tools do not cover: `launchctl`, `pfctl`, `diskutil`,
`dscacheutil`, `softwareupdate`, `systemsetup`, `pmset`, `log show` for
root-only logs, permissions. The whole `command` string runs as root under
`sh -c`, so pipes, redirects and `&&` work normally.

```
command: "launchctl kickstart -k system/com.openssh.sshd"
reason:  "restarting the SSH server so the new configuration is picked up"
```

Do not put `sudo` in the command yourself: it is added for you, and a doubled
`sudo` prompts twice.

`reason` is required, is recorded in the audit log, and is shown to the user in
the approval prompt. Write it for them: say what changes and why, not what the
flags mean.

Good: `"turning on the firewall's stealth mode, as you asked"`
Bad: `"running socketfilterfw"`

A non-zero `exit_code` is a normal result, not a broker failure. Read the
output and respond to it.

A command that shows a window instead of asking on the terminal (Touch ID, a
"wants to make changes" dialog, a System Settings approval for a system
extension) cannot be answered from here. Tell the user what to approve.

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
  (`rm -rf /`, raw writes to a disk such as `of=/dev/disk0`). This cannot be
  overridden by policy. Do not look for a way around it; explain to the user
  what you were about to run and let them decide.
- **"Homebrew is not installed"**: installing it is the user's decision. Tell
  them; do not install it yourself.
- **"root_file writes under /etc, /Library and /usr/local"**, **"is an account
  database"**: the narrow tools protecting what the system stands on. Tell the
  user what you were asked to do and why it was stopped.
- **"refused by your deny list"**: the user chose this. Tell them which rule
  matched and how to change it, then stop.
- **"policy is `strict`"**: only allow-listed commands run. Suggest the exact
  `boocode sudo policy allow --add <cmd>` line and let them run it. (`brew` and
  `root_file` are the words to allow for the narrow tools.)
- **"no credential found"**: setup has not been done, or the Keychain is
  locked. Ask them to run `{{ELEVATE_BIN}} setup`.

If authentication fails, the stored password is wrong. **Do not retry**: macOS
slows and then locks an account after a few failures, and the broker itself
stops answering after the first rejection. Ask the user to run
`{{ELEVATE_BIN}} setup` again.

### "PASSWORD WITHHELD"

The broker will only type the password into a known password-consuming program
(`sudo`, `ssh`, `gpg`, `restic` and so on). If a prompt appeared but the
program waiting for it was a shell or an interpreter, the credential is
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
