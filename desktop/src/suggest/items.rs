//! The rows for a word, in T3 Code's order and with its words.
use super::{Item, What};
use crate::Studio;
use omarchycode::{
    abilities::{Command, Skill},
    suggest::{self, Kind, Trigger},
};
use std::collections::BTreeSet;

/// Rows a list can hold.
const ROWS: usize = 200;
const PATHS: usize = 80;
const NAMED: usize = 5;
const PULLS: usize = 20;

/// The app's own commands: name, what it says, what it does.
const COMMANDS: [(&str, &str, What); 7] = [
    (
        "model",
        "Switch response model for this thread",
        What::Model,
    ),
    ("goal", "Keep going until something is done", What::Goal),
    (
        "secret",
        "Add a key or password, kept out of chat",
        What::Secret,
    ),
    (
        "organize-threads",
        "Group and rename your conversations",
        What::Organize,
    ),
    ("side", "Ask a side question in a new pane", What::Side),
    ("fork", "Fork from the last response", What::Fork),
    ("clear", "Start a fresh thread in this project", What::Clear),
];

fn named(label: &str, id: String, detail: String, what: What) -> Item {
    Item {
        id,
        label: label.to_owned(),
        detail,
        what,
    }
}

const ORGANIZE: &str = "organize-threads";

/// Grouping conversations is asked for like a skill, and is always there.
fn organize_row(query: &str) -> Option<Item> {
    let detail = "Group and rename your conversations";
    suggest::skill(ORGANIZE, detail, "", query)?;
    Some(named(
        ORGANIZE,
        format!("skill:{ORGANIZE}"),
        detail.to_owned(),
        What::Organize,
    ))
}

fn skill_row(skill: &Skill) -> Item {
    named(
        &skill.name,
        format!("skill:{}", skill.name),
        skill.detail.clone(),
        What::Skill(skill.name.clone(), skill.origin),
    )
}

fn command_row(command: &Command) -> Item {
    let detail = if command.detail.is_empty() {
        "Run provider command".to_owned()
    } else {
        command.detail.clone()
    };
    named(
        &format!("/{}", command.name),
        format!("command:{}", command.name),
        detail,
        What::Command(command.name.clone()),
    )
}

/// Best first, ties by name.
fn ranked<T>(mut rows: Vec<(u32, String, T)>, most: usize) -> impl Iterator<Item = T> {
    rows.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
    rows.into_iter().map(|(_, _, row)| row).take(most)
}

impl Studio {
    pub(super) fn suggestions(&self, trigger: &Trigger) -> Vec<Item> {
        match trigger.kind {
            Kind::Path => self.path_rows(&trigger.query),
            Kind::Slash => self.slash_rows(trigger),
            Kind::Skill => {
                let mut rows = self.skill_rows(&trigger.query);
                if trigger.opens {
                    rows.retain(|r| r.label != ORGANIZE);
                    rows.splice(0..0, organize_row(&trigger.query));
                }
                rows
            }
            Kind::Pull => self.pull_rows(&trigger.query),
        }
    }

    fn path_rows(&self, query: &str) -> Vec<Item> {
        let mut rows = self.thread_rows_for(query);
        rows.extend(self.project_rows_for(query));
        if self.suggest.root.as_deref() != self.working_folder() {
            return rows;
        }
        let found = self
            .suggest
            .entries
            .iter()
            .filter_map(|entry| {
                let score = suggest::entry(&entry.path, query)?;
                Some((score, entry.path.clone(), entry))
            })
            .collect();
        rows.extend(ranked(found, PATHS).map(|entry| {
            let (folder, name) = entry.path.rsplit_once('/').unwrap_or(("", &entry.path));
            named(
                name,
                format!("path:{}", entry.path),
                folder.to_owned(),
                What::Path(entry.path.clone(), entry.folder),
            )
        }));
        rows
    }

    /// Threads only show once something is typed: a bare `@` picks files.
    fn thread_rows_for(&self, query: &str) -> Vec<Item> {
        let query = query.trim().to_lowercase();
        if query.is_empty() || self.data.workspace.is_none() {
            return Vec::new();
        }
        let found = self
            .data
            .overview
            .threads
            .iter()
            .filter(|t| Some(t.id) != self.active.target.thread && t.parent.is_none())
            .filter_map(|t| {
                let title = self.display_title(t);
                let score = suggest::skill(title, "", "", &query)?;
                Some((score, title.to_owned(), t.id))
            })
            .map(|(score, title, id)| (score, title.clone(), (title, id)))
            .collect();
        ranked(found, NAMED)
            .map(|(title, id)| {
                named(
                    &title,
                    format!("thread:{id}"),
                    "Thread".to_owned(),
                    What::Thread(id),
                )
            })
            .collect()
    }

    fn project_rows_for(&self, query: &str) -> Vec<Item> {
        let query = query.trim().to_lowercase();
        if query.is_empty() {
            return Vec::new();
        }
        let mut found = Vec::new();
        for project in self.data.overview.projects.iter().take(512) {
            let Some(root) = project.roots.first() else {
                continue;
            };
            let name = project.name.to_lowercase();
            let folder = root.rsplit('/').next().unwrap_or(root).to_lowercase();
            if name.contains(&query) || folder.contains(&query) {
                let score = u32::from(name != query && folder != query);
                let row = named(
                    &project.name,
                    format!("project:{}", project.id),
                    root.clone(),
                    What::Path(root.clone(), true),
                );
                found.push((score, name, row));
            }
        }
        ranked(found, NAMED).collect()
    }

    /// The commands that make sense here and now.
    fn own_commands(&self) -> impl Iterator<Item = Item> + '_ {
        let thread = self.active.target.thread.is_some();
        COMMANDS
            .into_iter()
            .filter(move |(_, _, what)| match what {
                What::Fork => thread && !self.busy(),
                What::Clear => thread,
                What::Side => self.others.len() < crate::layout::SLOTS.len().saturating_sub(1),
                What::Secret => self.keep.ready(),
                _ => true,
            })
            .map(|(name, detail, what)| {
                named(
                    &format!("/{name}"),
                    format!("slash:{name}"),
                    detail.to_owned(),
                    what,
                )
            })
    }

    fn slash_rows(&self, trigger: &Trigger) -> Vec<Item> {
        let query = trigger.query.to_lowercase();
        let none = omarchycode::abilities::Abilities::default();
        let known = self.known_abilities(&self.active.provider).unwrap_or(&none);
        let skills: BTreeSet<&str> = known.skills.iter().map(|s| s.name.as_str()).collect();
        let mut rows = Vec::new();
        for item in self.own_commands() {
            if !trigger.opens && !matches!(item.what, What::Model | What::Secret) {
                continue;
            }
            let name = item.label.trim_start_matches('/').to_owned();
            if let Some(score) = suggest::command(&name, &item.detail, &query) {
                rows.push((score, format!("0{name}"), item));
            }
        }
        // A skill is also a command of its own in Claude, and a fresh thread
        // or a fork is the app's to make.
        let offered = known.commands.iter().filter(|c| {
            trigger.opens
                && !skills.contains(c.name.as_str())
                && !matches!(c.name.as_str(), "clear" | "fork" | "goal" | "model")
        });
        for command in offered {
            if let Some(score) = suggest::command(&command.name, &command.detail, &query) {
                rows.push((score, format!("1{}", command.name), command_row(command)));
            }
        }
        let wanted = query.strip_prefix("skill:").unwrap_or(&query);
        let wanted = if wanted == "skill" { "" } else { wanted };
        let provider = &self.active.provider;
        let used = |s: &&Skill| !self.skill_off(provider, &s.name);
        for skill in known.skills.iter().filter(used) {
            let score = suggest::skill(&skill.name, &skill.detail, skill.origin.label(), wanted)
                .or_else(|| "skill".starts_with(&query).then_some(u32::MAX));
            if let Some(score) = score {
                rows.push((score, format!("2{}", skill.name), skill_row(skill)));
            }
        }
        ranked(rows, ROWS).collect()
    }

    fn skill_rows(&self, query: &str) -> Vec<Item> {
        let Some(known) = self.known_abilities(&self.active.provider) else {
            return Vec::new();
        };
        let mut seen = BTreeSet::new();
        let found = known
            .skills
            .iter()
            .filter(|s| seen.insert(s.name.as_str()))
            .filter(|s| !self.skill_off(&self.active.provider, &s.name))
            .filter_map(|s| {
                let score = suggest::skill(&s.name, &s.detail, s.origin.label(), query)?;
                Some((score, s.name.to_lowercase(), skill_row(s)))
            })
            .collect();
        ranked(found, ROWS).collect()
    }

    fn pull_rows(&self, query: &str) -> Vec<Item> {
        let Some(pulls) = &self.suggest.pulls else {
            return Vec::new();
        };
        let found = pulls
            .rows
            .iter()
            .filter(|_| pulls.project == self.active.target.project)
            .filter_map(|p| {
                let score = suggest::pull(p.number, &format!("{} {}", p.title, p.head), query)?;
                let newest = i64::MAX.saturating_sub(p.updated);
                let row = named(
                    &format!("#{}", p.number),
                    format!("pull:{}", p.url),
                    p.title.clone(),
                    What::Pull(p.url.clone(), p.phase),
                );
                Some((score, format!("{newest:020}"), row))
            })
            .collect();
        ranked(found, PULLS).collect()
    }
}
