//! What each agent can do in the open folder, read beside the window and kept
//! for a minute, and the Settings page that lists it.
use crate::{
    Action, Event, Panel, Studio,
    controls::{CAPTION, Icon, LABEL, TITLE, button},
    settings::rows::{Line, card, heading, jump, outline, section, toggle},
    suggest,
};
use omarchycode::{
    Profile, Reach,
    abilities::{Abilities, Origin, Server, Skill},
    helpers::HELPERS,
    tools::{self, Kind, Tool},
};
use rune::{El, TextEdit, col, row, text, text_input};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    time::{Duration, Instant},
};

const FRESH: Duration = Duration::from_secs(60);
/// Lists kept at once. One is a provider in a folder.
const KEPT: usize = 32;
const SHOWN: usize = 300;

/// A provider's name and a folder.
pub type Key = (String, String);

struct Known {
    found: Abilities,
    at: Instant,
}

#[derive(Default)]
pub struct State {
    known: BTreeMap<Key, Known>,
    asking: BTreeSet<Key>,
    /// Counts the lists that arrived.
    pub revision: u64,
    /// The provider whose list Settings shows.
    shown: Option<String>,
    filter: TextEdit,
}

#[derive(Clone)]
pub enum Input {
    Show(String),
    /// Start the agent with this one, or without.
    Use(Tool, bool),
}

fn tag(word: &'static str, tone: rune::Color, c: crate::theme::Colors) -> El {
    row()
        .h(20.)
        .px(7.)
        .center()
        .radius(c.soft(5.))
        .fill(c.text.alpha(0.06))
        .child(text(word).font(CAPTION).color(tone))
}

impl Studio {
    /// The open folder, or home while no project is open.
    fn abilities_folder(&self) -> String {
        self.working_folder()
            .map(str::to_owned)
            .or_else(|| self.project()?.roots.first().cloned())
            .or_else(|| std::env::var("HOME").ok())
            .unwrap_or_else(|| "/".into())
    }

    pub fn known_abilities(&self, provider: &str) -> Option<&Abilities> {
        let key = (provider.to_owned(), self.abilities_folder());
        self.abilities.known.get(&key).map(|k| &k.found)
    }

    /// Reads a provider's list again when it is a minute old. What was known
    /// shows until the answer comes.
    pub fn ask_abilities(&mut self, provider: &str) {
        let key = (provider.to_owned(), self.abilities_folder());
        let fresh = |k: &Known| k.at.elapsed() < FRESH;
        if self.abilities.known.get(&key).is_some_and(fresh)
            || self.abilities.asking.contains(&key)
            || !self.library_ui.interactive
        {
            return;
        }
        let Some(profile) = self.data.profiles.iter().find(|p| p.name == provider) else {
            return;
        };
        let Some(worker) = &self.worker else { return };
        let (profile, asked) = (profile.clone(), key.clone());
        let sent = worker.task(move |_| {
            let found = profile.abilities(Path::new(&asked.1));
            Event::Abilities(asked, Box::new(found))
        });
        if sent.is_ok() {
            self.abilities.asking.insert(key);
        }
    }

    pub fn accept_abilities(&mut self, key: Key, found: Abilities) {
        self.abilities.asking.remove(&key);
        if self.abilities.known.len() >= KEPT {
            let oldest = self
                .abilities
                .known
                .iter()
                .min_by_key(|(_, k)| k.at)
                .map(|(key, _)| key.clone());
            if let Some(old) = oldest {
                self.abilities.known.remove(&old);
            }
        }
        let at = Instant::now();
        self.abilities.known.insert(key, Known { found, at });
        self.abilities.revision = self.abilities.revision.saturating_add(1);
        self.sync_suggest();
    }

    pub fn abilities_input(&mut self, input: Input) {
        match input {
            Input::Show(name) => self.abilities.shown = Some(name),
            Input::Use(tool, on) => {
                self.use_tool(tool, on);
                return;
            }
        }
        self.read_abilities_page();
    }

    fn use_tool(&mut self, tool: Tool, on: bool) {
        if on {
            self.data.tools_off.remove(&tool);
        } else {
            self.data.tools_off.insert(tool.clone());
        }
        let Some(worker) = &self.worker else { return };
        let sent = worker.task(move |store| {
            let result = store.set_tools(&[(tool, on)]);
            let error = result.err().map(|e| e.to_string());
            Event::Then(
                true,
                Box::new(move |s: &mut Studio, _| {
                    if error.is_some() {
                        s.note = error;
                    }
                    s.refresh();
                }),
            )
        });
        if let Err(error) = sent {
            self.note = Some(error.to_string());
        }
    }

    /// The tool of the agent behind a provider, when it can go without it.
    fn tool(&self, provider: &str, kind: Kind, name: &str) -> Option<Tool> {
        let profile = self.data.profiles.iter().find(|p| p.name == provider)?;
        tools::optional(&profile.command).then(|| Tool {
            agent: profile.command.clone(),
            kind,
            name: name.to_owned(),
        })
    }

    /// Whether a skill is left out when this provider's agent starts.
    pub fn skill_off(&self, provider: &str, name: &str) -> bool {
        !self.data.tools_off.is_empty()
            && self
                .tool(provider, Kind::Skill, name)
                .is_some_and(|tool| self.data.tools_off.contains(&tool))
    }

    fn tool_switch(&self, kind: Kind, name: &str) -> Option<El> {
        let tool = self.tool(&self.abilities_provider(), kind, name)?;
        let on = !self.data.tools_off.contains(&tool);
        let key = format!("use-{kind:?}-{name}").to_ascii_lowercase();
        let act = Action::Abilities(Input::Use(tool, !on));
        Some(toggle(&key, name, on, self.data.colors, act))
    }

    pub fn read_abilities_page(&mut self) {
        let provider = self.abilities_provider();
        self.ask_abilities(&provider);
    }

    /// One account per provider: every account of a provider has the same
    /// skills. `ChatGPT` on the web has none, so Codex speaks for that one.
    fn agents(&self) -> Vec<&Profile> {
        let shown = |p: &&Profile| {
            let all = &self.data.overview.providers;
            all.iter().any(|v| v.name == p.name)
        };
        let mut agents: Vec<&Profile> = Vec::new();
        for profile in self.data.profiles.iter().filter(shown).take(64) {
            let pool = profile.pool();
            match agents.iter_mut().find(|p| p.pool() == pool) {
                Some(kept) if kept.command != "codex" && profile.command == "codex" => {
                    *kept = profile;
                }
                Some(_) => (),
                None => agents.push(profile),
            }
        }
        agents
    }

    fn abilities_provider(&self) -> String {
        let agents = self.agents();
        let named = |name: &str| agents.iter().find(|p| p.name == name);
        let pool = self.pool_of(&self.active.provider);
        self.abilities
            .shown
            .as_deref()
            .and_then(named)
            .or_else(|| agents.iter().find(|p| Some(p.pool()) == pool))
            .or_else(|| agents.first())
            .map_or_default(|p| p.name.clone())
    }

    pub fn abilities_page(&self, list: El) -> El {
        let c = self.data.colors;
        let provider = self.abilities_provider();
        let mut tabs = row().flex_wrap().gap(6.).px(16.);
        for agent in self.agents() {
            let on = agent.name == provider;
            let show = Action::Abilities(Input::Show(agent.name.clone()));
            tabs = tabs.child(
                button(
                    format!("abilities-{}", agent.name),
                    self.pool_title(&agent.pool()),
                    c,
                    show,
                )
                .h(30.)
                .fill(c.text.alpha(if on { 0.1 } else { 0. }))
                .child(self.provider_mark(&agent.name, 15.))
                .child(
                    text(self.pool_title(&agent.pool()))
                        .font(LABEL)
                        .color(if on { c.text } else { c.muted }),
                ),
            );
        }
        let title = self
            .pool_of(&provider)
            .map_or_default(|p| self.pool_title(&p));
        let folder = format!("As {title} finds them in {}.", self.abilities_folder());
        let found = self.known_abilities(&provider);
        let servers = found.map(|f| f.servers.as_slice());
        let list = list
            .child(self.helper_section(servers, &title))
            .children(self.sync_section());
        let mut list = list.child(tabs).child(
            row()
                .px(16.)
                .child(text(folder).font(CAPTION).color(c.muted).wrap()),
        );
        let Some(found) = found else {
            return list
                .child(
                    text("Reading skills and MCP servers…")
                        .font(LABEL)
                        .color(c.muted)
                        .px(16.),
                )
                .child(self.learned_line());
        };
        if let Some(note) = &found.note {
            let note = format!("{title} did not list its skills, so its folders were read. {note}");
            list = list.child(text(note).font(CAPTION).color(c.muted).wrap().px(16.));
        }
        list.child(self.server_section(&found.servers))
            .child(self.skill_section(&found.skills))
            .child(self.learned_line())
    }

    /// What agents can do for the person beyond code, and what is missing.
    fn helper_section(&self, servers: Option<&[Server]>, agent: &str) -> El {
        let c = self.data.colors;
        let rows = HELPERS.iter().map(|helper| {
            let has = helper.server.is_empty()
                || servers.is_some_and(|all| all.iter().any(|s| s.on && s.name == helper.server));
            let page = match helper.program {
                "omarchycode" => Some(crate::settings::Page::Providers),
                "keep" => Some(crate::settings::Page::Passwords),
                "twofa" => Some(crate::settings::Page::TwoFactor),
                _ => None,
            };
            let mut marks = row().center_y().gap(8.).shrink_by(0.);
            if let Some(page) = page {
                let key = format!("helper-open-{}", helper.program);
                marks = marks.child(outline(key, "Open", c, Action::Section(page)));
            }
            let (word, tone, detail) = if !helper.installed() {
                ("Not installed", c.muted, helper.about.to_owned())
            } else if has {
                ("Ready", c.signal, helper.about.to_owned())
            } else if servers.is_none() {
                ("Checking", c.muted, helper.about.to_owned())
            } else {
                let name = helper.server;
                let why = format!(
                    "{} {agent} has no MCP server named {name} yet.",
                    helper.about
                );
                ("Not connected", c.muted, why)
            };
            let key = format!("helper-{}", helper.title);
            Line::new(&key, helper.title, &detail).show(c, marks.child(tag(word, tone, c)))
        });
        section(c, "What agents can do for you", rows)
    }

    fn server_section(&self, servers: &[Server]) -> El {
        let c = self.data.colors;
        let mut rows = Vec::new();
        for server in servers.iter().take(SHOWN) {
            let mut marks = row().center_y().gap(6.).shrink_by(0.);
            if server.project {
                marks = marks.child(tag("Project", c.muted, c));
            }
            let choice = self.tool_switch(Kind::Server, &server.name);
            marks = marks.child(match choice.filter(|_| server.on) {
                Some(choice) => choice,
                None if server.on => tag("On", c.signal, c),
                None => tag("Off", c.muted, c),
            });
            let key = format!("server-{}", server.name);
            rows.push(Line::new(&key, &server.name, &server.runs).show(c, marks));
        }
        if rows.is_empty() {
            rows.push(Line::new("no-servers", "No MCP servers", "Add one with this agent's own command, such as claude mcp add or codex mcp add.").show(c, row()));
        }
        let confined = self.data.reach == Reach::Project;
        if confined {
            rows.insert(0, Line::new("servers-refused", "Calls that need a question are refused", "Agents are kept to the project. Give them full access to let them use MCP servers.").show(c, outline("servers-access", "Change", c, Action::Section(crate::settings::Page::Providers))));
        }
        // Each agent looks tools up by itself: Claude and Codex search them,
        // OpenCode runs them from code, Grok and Antigravity call them by name.
        let note = "Tools are looked up when they are needed, so a long list hardly takes room in the conversation.";
        col().child(section(c, "MCP servers", rows).pb(8.)).child(
            text(note)
                .font(CAPTION)
                .color(c.muted)
                .wrap()
                .px(16.)
                .pb(20.),
        )
    }

    fn skill_section(&self, skills: &[Skill]) -> El {
        let c = self.data.colors;
        let query = self.abilities.filter.text.trim();
        let mut found: Vec<(u32, &Skill)> = skills
            .iter()
            .filter_map(|s| {
                let origin = s.origin.label();
                Some((
                    omarchycode::suggest::skill(&s.name, &s.detail, origin, query)?,
                    s,
                ))
            })
            .collect();
        found.sort_by(|a, b| (a.0, &a.1.name).cmp(&(b.0, &b.1.name)));
        let rows: Vec<El> = found
            .into_iter()
            .take(SHOWN)
            .map(|(_, s)| self.skill_line(s))
            .collect();
        let empty = rows.is_empty();
        let mut block = col()
            .w_full()
            .gap(10.)
            .pb(20.)
            .child(self.skill_bar(skills.len()));
        if empty {
            block = block.child(
                text(if skills.is_empty() {
                    "This agent has no skills here."
                } else {
                    "No matching skills."
                })
                .font(LABEL)
                .color(c.muted)
                .px(16.),
            );
        } else {
            block = block.child(card(c, rows));
        }
        block
    }

    fn skill_bar(&self, count: usize) -> El {
        let c = self.data.colors;
        let edit = &self.abilities.filter;
        row()
            .px(16.)
            .gap(12.)
            .center_y()
            .child(heading(c, &format!("Skills  {count}")))
            .child(rune::el().grow(1.))
            .child(
                row()
                    .w(220.)
                    .h(30.)
                    .px(10.)
                    .center_y()
                    .gap(7.)
                    .radius(c.round(8.))
                    .border(1., if edit.focused { c.signal } else { c.line })
                    .child(Icon::Search.draw(13., c.muted))
                    .child(
                        text_input(edit, LABEL)
                            .key("skill-filter")
                            .label("Search skills")
                            .placeholder("Search skills", c.muted)
                            .single_line()
                            .color(c.text)
                            .grow(1.)
                            .shrink()
                            .min_w(0.)
                            .on_edit(|s: &mut Self| &mut s.abilities.filter),
                    ),
            )
    }

    fn skill_line(&self, skill: &Skill) -> El {
        let c = self.data.colors;
        row()
            .key(format!("skill-line-{}", skill.name))
            .w_full()
            .center_y()
            .gap(12.)
            .px(16.)
            .py(9.)
            .child(
                col()
                    .grow(1.)
                    .shrink()
                    .min_w(0.)
                    .gap(3.)
                    .child(
                        row()
                            .center_y()
                            .gap(8.)
                            .child(
                                text(skill.name.clone())
                                    .font(TITLE)
                                    .color(c.text)
                                    .min_w(0.)
                                    .shrink()
                                    .truncate(),
                            )
                            .child(suggest::origin_badge(skill.origin, c)),
                    )
                    .child(
                        text(skill.detail.lines().next().unwrap_or_default().to_owned())
                            .font(CAPTION)
                            .color(c.muted)
                            .truncate(),
                    ),
            )
            .child(outline(
                format!("use-skill-{}", skill.name),
                "Use",
                c,
                Action::Suggest(suggest::Input::Skill(skill.name.clone())),
            ))
            .children(
                self.tool_switch(Kind::Skill, &skill.name)
                    .filter(|_| skill.origin == Origin::Personal),
            )
    }

    fn learned_line(&self) -> El {
        let c = self.data.colors;
        section(
            c,
            "BooCode's own",
            [jump(
                "learned-skills",
                "Learned in this project",
                "Short instructions the local model wrote from your conversations here. You review each one.",
                c,
                Action::Show(Panel::Skills),
            )],
        )
    }
}
