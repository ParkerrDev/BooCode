//! What BooCode knows about the system it runs on: Omarchy.
//!
//! Omarchy describes itself. `omarchy commands --json` lists every command it
//! has (what it does, the arguments it takes, whether it needs sudo), so no
//! part of the command set is written down here to go stale with the next
//! release. This module asks, searches the answer, and turns "pkg add jq" into
//! something the pty can run.
//!
//! None of this is a security boundary. An Omarchy command is a shell script
//! that calls `sudo` itself when it needs root; the credential is still only
//! ever typed into the real `sudo` (see `policy::Policy::program_allowed`),
//! whatever asked for it.

use crate::util;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Omarchy's packaged tree. `$OMARCHY_PATH` points somewhere else while a
/// development checkout is linked in.
const PACKAGED_ROOT: &str = "/usr/share/omarchy";

/// Why Omarchy's command list could not be had.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(
        "this does not look like Omarchy: there is no `omarchy` command under \
         $OMARCHY_PATH or {PACKAGED_ROOT}. BooCode is built for Omarchy; the general \
         tools (sudo_run, run_with_password) still work."
    )]
    NotOmarchy,
    #[error("could not read Omarchy's command list: {0}")]
    Catalog(serde_json::Error),
    #[error("cannot run {}: {why}", .dispatcher.display())]
    Spawn {
        dispatcher: PathBuf,
        why: std::io::Error,
    },
    /// `omarchy commands` ran and failed. Carries what it said.
    #[error("`omarchy commands --json` failed: {0}")]
    Listing(String),
}

/// Where Omarchy lives, if this is an Omarchy system at all.
pub fn root() -> Option<PathBuf> {
    let candidates = [
        std::env::var_os("OMARCHY_PATH").map(PathBuf::from),
        Some(PathBuf::from(PACKAGED_ROOT)),
    ];
    candidates
        .into_iter()
        .flatten()
        .find(|dir| dir.join("bin/omarchy").is_file())
}

/// The `omarchy` command itself, by absolute path.
///
/// # Errors
///
/// Fails when there is no Omarchy on this machine.
pub fn dispatcher() -> Result<PathBuf, Error> {
    root()
        .map(|dir| dir.join("bin/omarchy"))
        .ok_or(Error::NotOmarchy)
}

/// The installed Omarchy version, as Omarchy reports it (`omarchy version`:
/// the package's, or `dev (<commit>)` for a linked checkout). The `version`
/// file in the tree is the fallback, and can lag behind the package.
#[must_use]
pub fn version() -> Option<String> {
    let root = root()?;
    let reported = util::run_capture(
        &root.join("bin/omarchy-version").to_string_lossy(),
        &[],
        None,
    )
    .ok()
    .filter(|out| out.status == 0)
    .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string())
    .filter(|version| !version.is_empty() && version.lines().count() == 1);
    reported.or_else(|| {
        let text = std::fs::read_to_string(root.join("version")).ok()?;
        let version = text.trim();
        (!version.is_empty()).then(|| version.to_string())
    })
}

/// One Omarchy command, as `omarchy commands --json` reports it.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct Command {
    /// How it is typed, e.g. `omarchy pkg add`.
    pub route: String,
    #[serde(default)]
    pub group: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub requires_sudo: bool,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default)]
    pub args: String,
    #[serde(default)]
    pub examples: Vec<String>,
    /// Every spelling the dispatcher accepts, aliases included.
    #[serde(default)]
    pub routes: Vec<String>,
}

#[derive(Deserialize)]
struct Listing {
    commands: Vec<Command>,
}

/// Read the listing that `omarchy commands --json` gives.
///
/// # Errors
///
/// Fails when `json` is not the listing Omarchy gives.
pub fn parse_catalog(json: &[u8]) -> Result<Vec<Command>, Error> {
    serde_json::from_slice::<Listing>(json)
        .map(|listing| listing.commands)
        .map_err(Error::Catalog)
}

/// Every command this Omarchy has, hidden ones included.
///
/// # Errors
///
/// Fails when there is no Omarchy, when its `commands` cannot be run or fail,
/// or when its listing cannot be read.
pub fn catalog() -> Result<Vec<Command>, Error> {
    let dispatcher = dispatcher()?;
    let out = match util::run_capture(
        &dispatcher.to_string_lossy(),
        &["commands", "--all", "--json"],
        None,
    ) {
        Ok(out) => out,
        Err(why) => return Err(Error::Spawn { dispatcher, why }),
    };
    if out.status != 0 {
        return Err(Error::Listing(
            String::from_utf8_lossy(&out.stderr).trim().to_string(),
        ));
    }
    parse_catalog(&out.stdout)
}

/// The words of a route without the leading `omarchy`.
fn route_words(route: &str) -> Vec<&str> {
    let mut words: Vec<&str> = route.split_whitespace().collect();
    if words.first() == Some(&"omarchy") {
        words.remove(0);
    }
    words
}

/// The command that `words` (what follows `omarchy`) names, and how many of
/// the words are its name rather than its arguments. The longest route wins,
/// so `pkg aur add yay` is `omarchy pkg aur add` with one argument.
pub fn find<'a>(commands: &'a [Command], words: &[String]) -> Option<(&'a Command, usize)> {
    let mut best: Option<(&Command, usize)> = None;
    for command in commands {
        let own = std::iter::once(command.route.as_str());
        for route in own.chain(command.routes.iter().map(String::as_str)) {
            let route = route_words(route);
            if route.is_empty() || route.len() > words.len() {
                continue;
            }
            let matches = route.iter().zip(words).all(|(a, b)| a == b);
            if matches && best.is_none_or(|(_, len)| route.len() > len) {
                best = Some((command, route.len()));
            }
        }
    }
    best
}

/// Commands matching every word of `query` somewhere in their route, summary
/// or group. Hidden ones only when asked for by name.
pub fn search<'a>(
    commands: &'a [Command],
    query: Option<&str>,
    group: Option<&str>,
    sudo_only: bool,
) -> Vec<&'a Command> {
    let needles: Vec<String> = query
        .unwrap_or_default()
        .split_whitespace()
        .map(str::to_lowercase)
        .collect();
    let mut found: Vec<&Command> = commands
        .iter()
        .filter(|c| !sudo_only || c.requires_sudo)
        .filter(|c| group.is_none_or(|g| c.group.eq_ignore_ascii_case(g)))
        .filter(|c| {
            let haystack = format!("{} {} {}", c.route, c.summary, c.group).to_lowercase();
            needles.iter().all(|needle| haystack.contains(needle))
        })
        .filter(|c| !c.hidden || !needles.is_empty())
        .collect();
    found.sort_by(|a, b| a.route.cmp(&b.route));
    found
}

/// A listing an agent can act on: how each command is typed, what it does,
/// and which ones ask for the password.
#[must_use]
pub fn render(found: &[&Command], limit: usize) -> String {
    if found.is_empty() {
        return "No Omarchy command matches that. Try fewer or different words, or call \
                omarchy_commands with no arguments for the groups."
            .into();
    }
    let mut out = String::new();
    for command in found.iter().take(limit) {
        out.push_str(&command.route);
        if !command.args.is_empty() {
            out.push(' ');
            out.push_str(&command.args);
        }
        if PKG_ROUTES.contains(&command.route.as_str()) {
            out.push_str("   [sudo: use pkg]");
        } else if command.requires_sudo {
            out.push_str("   [sudo: use omarchy_run]");
        }
        out.push('\n');
        if !command.summary.is_empty() {
            out.push_str("    ");
            out.push_str(&command.summary);
            out.push('\n');
        }
        if let Some(example) = command.examples.first() {
            out.push_str("    e.g. ");
            out.push_str(example);
            out.push('\n');
        }
    }
    if found.len() > limit {
        util::append(
            &mut out,
            format_args!(
                "\n… and {} more. Narrow it with `query` or `group`.\n",
                found.len().saturating_sub(limit)
            ),
        );
    }
    out
}

/// The groups and how many commands each has: the map to search from.
#[must_use]
pub fn render_groups(commands: &[Command]) -> String {
    let mut counts: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for command in commands.iter().filter(|c| !c.hidden) {
        let entry = counts.entry(command.group.as_str()).or_default();
        entry.0 = entry.0.saturating_add(1);
        entry.1 = entry.1.saturating_add(usize::from(command.requires_sudo));
    }
    let mut out = String::from(
        "Omarchy's commands by group (commands, of which need sudo). Call omarchy_commands \
         again with `group` or `query` for the commands themselves.\n\n",
    );
    for (group, (total, sudo)) in counts {
        let group = if group.is_empty() { "(none)" } else { group };
        util::append(&mut out, format_args!("{group:<16}{total:>4}"));
        if sudo > 0 {
            util::append(&mut out, format_args!("  ({sudo} sudo)"));
        }
        out.push('\n');
    }
    out
}

/// The package commands the `pkg` tool wraps. `omarchy pkg aur add` asks for
/// sudo too (through yay), though Omarchy does not mark it.
const PKG_ROUTES: &[&str] = &["omarchy pkg add", "omarchy pkg aur add", "omarchy pkg drop"];

/// Packages an Omarchy system does not boot, log in or update without, and
/// why. Removing one is a decision, not a step: the `pkg` tool will not do it.
#[must_use]
pub fn protected_package(name: &str) -> Option<&'static str> {
    const EXACT: &[(&str, &str)] = &[
        ("omarchy", "it is Omarchy"),
        ("omarchy-settings", "it is Omarchy's system configuration"),
        ("omarchy-keyring", "Omarchy's packages are verified with it"),
        ("base", "it is the base system"),
        ("glibc", "every program is linked against it"),
        ("systemd", "it is the init system"),
        ("pacman", "nothing can be installed or repaired without it"),
        ("sudo", "it is the way to root"),
        ("limine", "it is the boot loader"),
        ("mkinitcpio", "the boot image is built with it"),
        ("cryptsetup", "the encrypted system drive is opened with it"),
        (
            "btrfs-progs",
            "the system's filesystem and snapshots depend on it",
        ),
        ("linux-firmware", "most of the hardware needs it to start"),
        ("hyprland", "it is the desktop's compositor"),
        ("uwsm", "the desktop session is started through it"),
        ("sddm", "it is the login screen"),
        (
            "quickshell",
            "Omarchy's bar, menus and lock screen run on it",
        ),
        ("networkmanager", "it is the network"),
        (
            "gnome-keyring",
            "it is the login keyring, where BooCode's own credential lives",
        ),
    ];
    if let Some((_, why)) = EXACT.iter().find(|(package, _)| *package == name) {
        return Some(why);
    }
    // A kernel: `linux`, or `linux-<flavour>` without a further suffix such as
    // -headers or -docs.
    let flavour = name
        .strip_prefix("linux")
        .map(|rest| rest.trim_start_matches('-'));
    match flavour {
        Some("" | "omarchy" | "lts" | "zen" | "hardened") => Some("it is a kernel"),
        _ => None,
    }
}

/// A package name pacman and the AUR would accept, and nothing a shell or
/// pacman could read as anything else (an option, a path, a glob).
#[must_use]
pub fn valid_package(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|first| first.is_ascii_alphanumeric())
        && name.len() <= 128
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '@' | '.' | '_' | '+' | '-'))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{"commands":[
      {"route":"omarchy pkg add","binary":"omarchy-pkg-add","group":"pkg","name":"add",
       "summary":"Install Arch packages if they are missing","requires_sudo":true,"hidden":false,
       "args":"<packages...>","examples":["omarchy pkg add jq ripgrep"],"aliases":[],
       "filename_route":"omarchy pkg add","routes":["omarchy pkg add"]},
      {"route":"omarchy pkg aur add","binary":"omarchy-pkg-aur-add","group":"pkg","name":"aur add",
       "summary":"Add the named packages from the AUR","requires_sudo":false,"hidden":false,
       "args":"<packages...>","examples":[],"aliases":[],"routes":["omarchy pkg aur add"]},
      {"route":"omarchy update","binary":"omarchy-update","group":"update","name":"update",
       "summary":"Update Omarchy and system packages","requires_sudo":true,"hidden":false,
       "args":"","examples":[],"aliases":["upgrade"],"routes":["omarchy update","omarchy upgrade"]},
      {"route":"omarchy launch shell","binary":"omarchy-launch-shell","group":"launch",
       "summary":"Launch the Omarchy shell","requires_sudo":false,"hidden":true,
       "args":"","examples":[],"aliases":[],"routes":["omarchy launch shell"]}
    ]}"#;

    fn sample() -> Vec<Command> {
        parse_catalog(SAMPLE.as_bytes()).unwrap()
    }

    fn words(text: &str) -> Vec<String> {
        text.split_whitespace().map(str::to_string).collect()
    }

    #[test]
    fn reads_what_omarchy_reports_and_ignores_fields_it_does_not_need() {
        let commands = sample();
        assert_eq!(commands.len(), 4);
        assert!(commands[0].requires_sudo);
        assert_eq!(commands[0].args, "<packages...>");
    }

    #[test]
    fn the_longest_route_names_the_command() {
        let commands = sample();
        let (command, used) = find(&commands, &words("pkg aur add yay")).unwrap();
        assert_eq!(command.route, "omarchy pkg aur add");
        assert_eq!(used, 3);

        let (command, used) = find(&commands, &words("pkg add jq ripgrep")).unwrap();
        assert_eq!(command.route, "omarchy pkg add");
        assert_eq!(used, 2);
    }

    #[test]
    fn an_alias_finds_its_command() {
        let commands = sample();
        let (command, used) = find(&commands, &words("upgrade")).unwrap();
        assert_eq!(command.route, "omarchy update");
        assert_eq!(used, 1);
    }

    #[test]
    fn words_that_name_no_command_find_nothing() {
        let commands = sample();
        assert!(find(&commands, &words("pkg")).is_none());
        assert!(find(&commands, &words("rm -rf /")).is_none());
        assert!(find(&commands, &[]).is_none());
    }

    #[test]
    fn search_matches_every_word_and_hides_the_hidden_until_asked() {
        let commands = sample();
        assert_eq!(search(&commands, None, None, false).len(), 3);
        assert_eq!(
            search(&commands, Some("aur packages"), None, false).len(),
            1
        );
        assert_eq!(search(&commands, None, Some("PKG"), false).len(), 2);
        assert_eq!(search(&commands, None, None, true).len(), 2);
        // hidden, but asked for by name
        assert_eq!(
            search(&commands, Some("launch shell"), None, false).len(),
            1
        );
    }

    #[test]
    fn the_listing_says_which_commands_want_the_password() {
        let commands = sample();
        let found = search(&commands, Some("pkg"), None, false);
        let text = render(&found, 10);
        assert!(text.contains("omarchy pkg add <packages...>   [sudo: use pkg]"));
        assert!(text.contains("e.g. omarchy pkg add jq ripgrep"));
        // yay asks for sudo even though Omarchy does not mark the command
        assert!(text.contains("omarchy pkg aur add <packages...>   [sudo: use pkg]"));
        let update = search(&commands, Some("update"), None, false);
        assert!(render(&update, 10).contains("omarchy update   [sudo: use omarchy_run]"));
    }

    #[test]
    fn a_long_listing_says_how_much_was_left_out() {
        let commands = sample();
        let found = search(&commands, None, None, false);
        assert!(render(&found, 1).contains("and 2 more"));
    }

    #[test]
    fn what_the_system_stands_on_is_not_removed_in_passing() {
        for name in [
            "omarchy",
            "linux",
            "linux-omarchy",
            "linux-lts",
            "limine",
            "sudo",
            "gnome-keyring",
            "hyprland",
        ] {
            assert!(protected_package(name).is_some(), "{name}");
        }
        for name in [
            "linux-headers",
            "linux-omarchy-headers",
            "omarchy-nvim",
            "jq",
            "steam",
            "linuxconsole",
            "sudo-rs",
        ] {
            assert!(protected_package(name).is_none(), "{name}");
        }
    }

    #[test]
    fn package_names_cannot_be_options_paths_or_shell() {
        for good in [
            "jq",
            "ripgrep",
            "lib32-vulkan-intel",
            "gtk4",
            "python-pip",
            "qt6ct-kde",
            "r8168-dkms",
            "libc++",
        ] {
            assert!(valid_package(good), "{good}");
        }
        for bad in [
            "",
            "-Syu",
            "--noconfirm",
            "../etc",
            "a b",
            "jq;reboot",
            "$(id)",
            "a/b",
            "pkg*",
        ] {
            assert!(!valid_package(bad), "{bad}");
        }
    }

    #[test]
    fn the_groups_are_listed_with_how_many_commands_and_how_many_want_sudo() {
        let text = render_groups(&sample());
        assert!(text.starts_with(
            "Omarchy's commands by group (commands, of which need sudo). Call \
             omarchy_commands again with `group` or `query` for the commands themselves.\n\n"
        ));
        // The hidden command's group is not on the map.
        assert!(text.ends_with(&format!(
            "\n\npkg{}2  (1 sudo)\nupdate{}1  (1 sudo)\n",
            " ".repeat(16),
            " ".repeat(13)
        )));
    }

    #[test]
    fn a_listing_with_nothing_in_it_says_what_to_try() {
        assert_eq!(
            render(&[], 10),
            "No Omarchy command matches that. Try fewer or different words, or call \
             omarchy_commands with no arguments for the groups."
        );
    }

    #[test]
    fn the_failures_say_what_was_looked_for_and_what_still_works() {
        assert_eq!(
            Error::NotOmarchy.to_string(),
            "this does not look like Omarchy: there is no `omarchy` command under \
             $OMARCHY_PATH or /usr/share/omarchy. BooCode is built for Omarchy; the general \
             tools (sudo_run, run_with_password) still work."
        );
        assert!(parse_catalog(b"not json")
            .unwrap_err()
            .to_string()
            .starts_with("could not read Omarchy's command list: "));
        assert_eq!(
            Error::Listing("no such command".into()).to_string(),
            "`omarchy commands --json` failed: no such command"
        );
    }
}
