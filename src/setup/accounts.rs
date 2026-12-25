//! The accounts a person can start with: those T3 Code has on, each with its
//! own login folder, and every other agent whose command is here.
use super::t3::{self, Instance};
use crate::{Profile, Result, Store};
use std::{collections::BTreeSet, path::Path};

/// The agents this app runs, by command, with how each is called and started.
const AGENTS: [(&str, &str, &[&str]); 5] = [
    ("claude", "Claude", &["-p"]),
    (
        "codex",
        "Codex",
        &[
            "exec",
            "--skip-git-repo-check",
            "--sandbox",
            "workspace-write",
            "-",
        ],
    ),
    ("opencode", "OpenCode", &["run"]),
    ("grok", "Grok", &["--prompt-file", "/dev/stdin"]),
    ("agy", "Antigravity", &["--disable-slash-commands"]),
];

/// One account to choose.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Account {
    /// Unique here, and the same at every look.
    pub id: String,
    pub name: String,
    pub command: String,
    /// It was set up in T3 Code.
    pub t3: bool,
}

pub(super) struct Offer {
    pub shown: Account,
    pub profile: Profile,
}

/// How an agent is called, by its command.
pub(super) fn called(command: &str) -> &str {
    AGENTS
        .iter()
        .find(|(known, ..)| *known == command)
        .map_or(command, |(_, name, _)| name)
}

fn profile(command: &str, name: &str) -> Option<Profile> {
    let (_, _, args) = AGENTS.iter().find(|(known, ..)| *known == command)?;
    Some(Profile {
        name: name.into(),
        command: command.into(),
        args: args.iter().map(|a| (*a).to_owned()).collect(),
        home: None,
        usage_file: None,
        usage_account: None,
    })
}

fn here(command: &str) -> bool {
    crate::companion::find(command, "").is_some()
}

/// An account of T3 Code's. None when its folder is gone or its agent is not
/// one this app runs.
fn theirs(home: &Path, instance: &Instance) -> Option<Offer> {
    let command = t3::command(&instance.driver)?;
    let mut made = profile(command, &instance.name)?;
    match command {
        "codex" => made.home = Some(crate::accounts::login_folder(home, &instance.config).ok()?),
        "claude" if t3::text(&instance.config, "homePath").is_some() => {
            made.home = Some(crate::accounts::login_folder(home, &instance.config).ok()?);
        }
        "claude" | "opencode" => (),
        _ if !here(command) => return None,
        _ => (),
    }
    Some(Offer {
        shown: Account {
            id: format!("t3:{}", instance.id),
            name: instance.name.clone(),
            command: command.into(),
            t3: true,
        },
        profile: made,
    })
}

pub(super) fn offers(home: &Path) -> Vec<Offer> {
    let mut all: Vec<Offer> = Vec::new();
    for instance in t3::instances(home) {
        let Some(offer) = theirs(home, &instance) else {
            continue;
        };
        let (command, folder) = (&offer.profile.command, &offer.profile.home);
        if !all
            .iter()
            .any(|o| o.profile.command == *command && o.profile.home == *folder)
        {
            all.push(offer);
        }
    }
    for (command, name, _) in AGENTS {
        if all.iter().any(|o| o.shown.command == command) || !here(command) {
            continue;
        }
        all.extend(profile(command, name).map(|profile| Offer {
            shown: Account {
                id: format!("here:{command}"),
                name: name.into(),
                command: command.into(),
                t3: false,
            },
            profile,
        }));
    }
    let place = |command: &str| AGENTS.iter().position(|(known, ..)| *known == command);
    all.sort_by_key(|o| place(&o.shown.command));
    all
}

impl Store {
    /// Set up the chosen accounts and switch the others off. Returns how many
    /// agents are ready to use.
    pub(super) fn bring_accounts(
        &self,
        home: &Path,
        chosen: Option<&BTreeSet<String>>,
    ) -> Result<usize> {
        let offers = offers(home);
        let wanted = |o: &Offer| chosen.is_none_or(|ids| ids.contains(&o.shown.id));
        let codex: Vec<&str> = offers
            .iter()
            .filter(|o| o.shown.command == "codex" && wanted(o))
            .filter_map(|o| o.shown.id.strip_prefix("t3:"))
            .collect();
        if !codex.is_empty() {
            // No usable account there is not a reason to stop.
            let _linked = self.link_codex(home, Some(&codex));
        }
        for offer in offers.iter().filter(|o| wanted(o)) {
            if self.known(offer)?.is_none() {
                self.add_profile(offer.profile.clone())?;
            }
        }
        if chosen.is_some() {
            for on in [true, false] {
                for offer in offers.iter().filter(|o| wanted(o) == on) {
                    if let Some(name) = self.known(offer)? {
                        self.set_enabled(&name, on)?;
                    }
                }
            }
            self.switch_off_unasked(&offers)?;
        }
        Ok(self.profiles()?.len())
    }

    /// An agent this app starts with that was not among the choices, such as
    /// one that is not installed, is off too.
    fn switch_off_unasked(&self, offers: &[Offer]) -> Result<()> {
        for made in crate::accounts::builtins() {
            let offered = offers
                .iter()
                .any(|o| o.profile.command == made.command && o.profile.home == made.home);
            let ours = AGENTS.iter().any(|(known, ..)| *known == made.command);
            let on = self.profiles()?;
            if ours && !offered && on.len() > 1 && on.contains(&made) {
                self.set_enabled(&made.name, false)?;
            }
        }
        Ok(())
    }

    /// The account here that has this one's login.
    fn known(&self, offer: &Offer) -> Result<Option<String>> {
        let same = |p: &Profile| {
            p.command == offer.profile.command && p.home.as_ref() == offer.profile.home.as_ref()
        };
        Ok(self.configured()?.into_iter().find(same).map(|p| p.name))
    }
}
