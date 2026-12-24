//! The marketplace: extensions, skills, MCP servers and actions. Some come
//! with the app, the rest from GitHub and the official MCP registry. The
//! person sees what something does before it is added, and exactly the files
//! they saw are what is added.
mod bundled;
mod fetch;
mod registry;
#[cfg(test)]
mod tests;

use crate::{
    Error, Result, Store, check,
    extensions::{Manifest, Server, Setting, valid_id},
    rpc::invalid,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Shop {
    #[default]
    Extensions,
    Skills,
    Servers,
    Actions,
}

impl Shop {
    pub const ALL: [Self; 4] = [Self::Extensions, Self::Skills, Self::Servers, Self::Actions];

    #[must_use]
    pub fn title(self) -> &'static str {
        match self {
            Self::Extensions => "Extensions",
            Self::Skills => "Skills",
            Self::Servers => "MCP servers",
            Self::Actions => "Actions",
        }
    }

    /// What people put on a GitHub repository to be found here.
    #[must_use]
    pub fn topic(self) -> &'static str {
        match self {
            Self::Extensions => "boocode-extension",
            Self::Skills => "boocode-skill",
            Self::Servers => "boocode-mcp",
            Self::Actions => "boocode-actions",
        }
    }

    /// The file that marks one in a repository.
    fn marker(self) -> &'static str {
        match self {
            Self::Extensions | Self::Servers => crate::extensions::FILE,
            Self::Skills => "SKILL.md",
            Self::Actions => "actions.json",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Origin {
    /// Comes with the app.
    Bundled(String),
    /// A folder of a GitHub repository.
    Repo {
        repo: String,
        path: String,
    },
    Server {
        server: Server,
        /// Variables the person has to fill in, and what they are.
        asks: Vec<(String, String)>,
    },
    Action {
        say: String,
        run: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Offer {
    pub shop: Shop,
    /// Unique in its shop.
    pub id: String,
    pub name: String,
    pub about: String,
    /// Who made it.
    pub by: String,
    pub stars: Option<u64>,
    pub link: Option<String>,
    pub origin: Origin,
    /// It is here already.
    pub have: bool,
}

/// One that was fetched and can be added.
#[derive(Debug)]
pub struct Ready {
    pub offer: Offer,
    /// When something runs, and what.
    pub does: Vec<(String, String)>,
    /// Its text files, to read.
    pub files: Vec<(String, String)>,
    /// The exact version that was looked at.
    pub commit: Option<String>,
    folder: Option<tempfile::TempDir>,
}

#[derive(Deserialize)]
struct Catalog {
    /// Repositories whose skills are listed.
    skills: Vec<String>,
    servers: Vec<Known>,
    actions: Vec<ActionRow>,
}

#[derive(Deserialize)]
struct Known {
    name: String,
    about: String,
    by: String,
    link: String,
    #[serde(flatten)]
    server: Server,
}

#[derive(Deserialize)]
struct ActionRow {
    say: String,
    run: String,
    #[serde(default)]
    about: String,
}

fn catalog() -> Result<Catalog> {
    Ok(serde_json::from_str(include_str!("market/catalog.json"))?)
}

/// A name as a folder: "Shadcn UI" is shadcn-ui.
fn folder_name(name: &str) -> String {
    let mut out = String::new();
    for c in name.to_lowercase().chars().take(60) {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_owned()
}

fn matches(offer: &Offer, words: &str) -> bool {
    let all = format!("{} {} {}", offer.name, offer.about, offer.by).to_lowercase();
    words
        .to_lowercase()
        .split_whitespace()
        .all(|word| all.contains(word))
}

/// "owner/repo" or its address on GitHub.
fn named_repo(words: &str) -> Option<String> {
    let words = words.trim().trim_end_matches('/').trim_end_matches(".git");
    let short = words
        .strip_prefix("https://github.com/")
        .or_else(|| words.strip_prefix("github.com/"))
        .unwrap_or(words);
    let (owner, name) = short.split_once('/')?;
    let plain = |part: &str| {
        !part.is_empty()
            && part.len() <= 100
            && !part.starts_with(['-', '.'])
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
    };
    (plain(owner) && plain(name)).then(|| short.to_owned())
}

fn action_offer(row: &ActionRow, by: &str, link: Option<String>) -> Offer {
    Offer {
        shop: Shop::Actions,
        id: folder_name(&row.say),
        name: row.say.clone(),
        about: if row.about.is_empty() {
            row.run.clone()
        } else {
            row.about.clone()
        },
        by: by.to_owned(),
        stars: None,
        link,
        origin: Origin::Action {
            say: row.say.clone(),
            run: row.run.clone(),
        },
        have: false,
    }
}

/// A server as an extension: agents get it while that is on.
fn server_manifest(
    offer: &Offer,
    server: &Server,
    asks: &[(String, String)],
) -> (String, Manifest) {
    let short = offer.name.rsplit('/').next().unwrap_or(&offer.name);
    let id = folder_name(short);
    let mut server = server.clone();
    let mut settings = Vec::new();
    for (name, about) in asks {
        let key = name.to_lowercase();
        server.env.insert(name.clone(), format!("${key}"));
        settings.push(Setting {
            key,
            title: if about.is_empty() {
                name.clone()
            } else {
                about.clone()
            },
            start: "".into(),
            choices: Vec::new(),
        });
    }
    let manifest = Manifest {
        name: offer.name.clone(),
        about: offer.about.clone(),
        author: offer.by.clone(),
        servers: BTreeMap::from([(id.clone(), server)]),
        settings,
        ..Manifest::default()
    };
    (id, manifest)
}

/// A server someone wrote down elsewhere. `asks` are the values that did not
/// come along and have to be given before it can start.
pub(crate) fn plain_server(name: &str, server: &Server, asks: &[String]) -> (String, Manifest) {
    let offer = Offer {
        shop: Shop::Servers,
        id: name.into(),
        name: name.into(),
        about: String::new(),
        by: String::new(),
        stars: None,
        link: None,
        origin: Origin::Bundled(name.into()),
        have: false,
    };
    let asks: Vec<_> = asks.iter().map(|a| (a.clone(), String::new())).collect();
    server_manifest(&offer, server, &asks)
}

fn home() -> Result<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| invalid("Your home folder is unknown"))
}

/// Where agents look for skills. The first holds the files.
const SKILLS: [&str; 3] = [".agents/skills", ".claude/skills", ".codex/skills"];

/// Copies a skill to where every agent finds it.
fn add_skill(home: &Path, from: &Path, name: &str) -> Result<()> {
    check(valid_id(name), "Its name cannot be a folder")?;
    let [first, rest @ ..] = SKILLS;
    let place = home.join(first).join(name);
    let taken = SKILLS
        .iter()
        .any(|s| home.join(s).join(name).symlink_metadata().is_ok());
    check(!taken, "You have a skill with that name")?;
    fetch::copy(from, &place)?;
    for other in rest {
        let dir = home.join(other);
        if dir.is_dir() {
            std::os::unix::fs::symlink(&place, dir.join(name))?;
        }
    }
    Ok(())
}

impl Store {
    fn mark_owned(&self, offers: &mut [Offer]) -> Result<()> {
        let extensions: Vec<String> = self.extensions()?.into_iter().map(|e| e.id).collect();
        let actions: Vec<String> = match crate::actionshell::ActionShell::installed() {
            Some(shell) if offers.iter().any(|o| o.shop == Shop::Actions) => {
                let all = shell.list().unwrap_or_default();
                all.into_iter().map(|a| a.name).collect()
            }
            _ => Vec::new(),
        };
        let home = home()?;
        for offer in offers {
            offer.have = match offer.shop {
                Shop::Extensions => extensions.contains(&offer.id),
                Shop::Servers => {
                    let short = offer.name.rsplit('/').next().unwrap_or(&offer.name);
                    extensions.contains(&folder_name(short))
                }
                Shop::Skills => SKILLS
                    .iter()
                    .any(|s| home.join(s).join(&offer.id).join("SKILL.md").is_file()),
                Shop::Actions => actions.contains(&offer.id),
            };
        }
        Ok(())
    }

    fn market_home(&self) -> PathBuf {
        self.directory().join("market")
    }

    /// What a shop has for some words. "owner/repo" shows what a repository
    /// on GitHub has.
    /// # Errors
    /// Reports what could not be reached when there is nothing to show.
    pub fn market(&self, shop: Shop, words: &str) -> Result<Vec<Offer>> {
        let words = words.trim();
        let mut all = if let Some(repo) = named_repo(words) {
            fetch::repo(&self.market_home(), shop, &repo)?
        } else {
            let mut all = self.known_offers(shop)?;
            all.retain(|o| matches(o, words));
            let more = match shop {
                Shop::Servers if words.len() > 1 => registry::search(words),
                Shop::Servers => Ok(Vec::new()),
                Shop::Skills | Shop::Extensions | Shop::Actions => fetch::topic(shop, words),
            };
            match more {
                Ok(more) => all.extend(more),
                Err(error) if all.is_empty() => return Err(error),
                Err(_) => (),
            }
            all
        };
        let mut seen = std::collections::BTreeSet::new();
        all.retain(|o| seen.insert(o.id.clone()));
        all.truncate(200);
        self.mark_owned(&mut all)?;
        Ok(all)
    }

    fn known_offers(&self, shop: Shop) -> Result<Vec<Offer>> {
        Ok(match shop {
            Shop::Extensions => bundled::offers()?,
            Shop::Skills => {
                let mut all = Vec::new();
                let mut lost = None;
                for repo in catalog()?.skills {
                    match fetch::repo(&self.market_home(), shop, &repo) {
                        Ok(found) => all.extend(found),
                        Err(error) => lost = Some(error),
                    }
                }
                match lost {
                    Some(error) if all.is_empty() => return Err(error),
                    _ => all,
                }
            }
            Shop::Servers => catalog()?
                .servers
                .into_iter()
                .map(|k| Offer {
                    shop,
                    id: folder_name(&k.name),
                    name: k.name,
                    about: k.about,
                    by: k.by,
                    stars: None,
                    link: Some(k.link),
                    origin: Origin::Server {
                        server: k.server,
                        asks: Vec::new(),
                    },
                    have: false,
                })
                .collect(),
            Shop::Actions => catalog()?
                .actions
                .iter()
                .map(|row| action_offer(row, "BooCode", None))
                .collect(),
        })
    }

    /// Fetches one and says what it does. Nothing of it runs.
    /// # Errors
    /// Reports one that cannot be fetched or read.
    pub fn look_at(&self, offer: &Offer) -> Result<Ready> {
        let mut ready = Ready {
            offer: offer.clone(),
            does: Vec::new(),
            files: Vec::new(),
            commit: None,
            folder: None,
        };
        match &offer.origin {
            Origin::Action { say, run } => ready.does.push((say.clone(), run.clone())),
            Origin::Server { server, asks } => {
                let (_, manifest) = server_manifest(offer, server, asks);
                ready.does = manifest.does();
                for (name, about) in asks {
                    ready
                        .does
                        .push((format!("Asks you for {name}"), about.clone()));
                }
            }
            Origin::Bundled(id) => {
                let folder = tempfile::tempdir()?;
                bundled::write(id, folder.path())?;
                ready.folder = Some(folder);
            }
            Origin::Repo { repo, path } => {
                let (folder, commit) = fetch::folder(&self.market_home(), offer.shop, repo, path)?;
                ready.folder = Some(folder);
                ready.commit = Some(commit);
            }
        }
        if let Some(folder) = &ready.folder {
            ready.files = fetch::texts(folder.path());
            if matches!(offer.shop, Shop::Extensions | Shop::Servers) {
                ready.does = Manifest::read(folder.path())?.does();
            }
        }
        Ok(ready)
    }

    /// Writes a server down as an extension of its own. It is on at once
    /// unless something has to be given first.
    pub(crate) fn add_server(
        &self,
        (id, manifest): (String, Manifest),
        source: &str,
    ) -> Result<()> {
        check(valid_id(&id), "Its name cannot be a folder")?;
        let folder = self.extension_home().join(&id);
        check(!folder.exists(), "You have one with that name")?;
        std::fs::create_dir_all(&folder)?;
        let text = serde_json::to_string_pretty(&manifest)?;
        std::fs::write(folder.join(crate::extensions::FILE), text)?;
        self.note_extension(&id, source)?;
        if manifest.settings.is_empty() {
            self.set_extension(&id, true)?;
        }
        Ok(())
    }

    /// Adds what was looked at. An extension stays off until it is turned on,
    /// a server is on at once unless it asks for something first.
    /// # Errors
    /// Reports a name that is taken and files that cannot be written.
    pub fn add_offer(&self, ready: &Ready) -> Result<()> {
        let offer = &ready.offer;
        let source = match (&offer.origin, &ready.commit) {
            (Origin::Repo { repo, .. }, Some(commit)) => format!("{repo}@{commit}"),
            (Origin::Bundled(_), _) => "BooCode".into(),
            _ => offer.link.clone().unwrap_or_default(),
        };
        match (&offer.origin, &ready.folder) {
            (Origin::Action { say, run }, _) => {
                let shell = crate::actionshell::ActionShell::installed()
                    .ok_or_else(|| invalid("Actions need ActionShell, which is not here"))?;
                shell.save(None, say, run).map(drop)
            }
            (Origin::Server { server, asks }, _) => {
                self.add_server(server_manifest(offer, server, asks), &source)
            }
            (_, Some(folder)) if offer.shop == Shop::Skills => {
                add_skill(&home()?, folder.path(), &offer.id)
            }
            (_, Some(folder)) => {
                check(valid_id(&offer.id), "Its name cannot be a folder")?;
                let place = self.extension_home().join(&offer.id);
                check(!place.exists(), "You have one with that name")?;
                std::fs::create_dir_all(self.extension_home())?;
                fetch::copy(folder.path(), &place)?;
                self.note_extension(&offer.id, &source)
            }
            _ => Err(Error::Invalid("Look at it first".into())),
        }
    }
}
