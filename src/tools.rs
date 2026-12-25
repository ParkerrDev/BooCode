//! The MCP servers and skills an agent has of its own, and which of them stay
//! off while it runs in `BooCode`. The agent's own settings are never changed:
//! each run is told what to leave out.
use crate::{Error, Profile, Result, Store, check};
use rusqlite::{Connection, params};
use serde_json::{Map, Value, json};
use std::{collections::BTreeSet, path::Path};

/// The most names one agent can have left out of each kind.
const MOST: u32 = 512;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    Server,
    Skill,
}

impl Kind {
    fn stored(self) -> &'static str {
        match self {
            Self::Server => "server",
            Self::Skill => "skill",
        }
    }
}

/// One tool of an agent, by the agent's command.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Tool {
    pub agent: String,
    pub kind: Kind,
    pub name: String,
}

/// Whether an agent can be started without some of its own tools. Grok and
/// Antigravity have no way to leave one out of a single run.
#[must_use]
pub fn optional(command: &str) -> bool {
    matches!(command, "claude" | "codex" | "opencode")
}

/// What one run leaves out.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Withheld {
    servers: Vec<String>,
    skills: Vec<String>,
}

impl Withheld {
    pub(crate) fn of(db: &Connection, command: &str) -> Result<Self> {
        let read = |kind: Kind| -> Result<Vec<String>> {
            Ok(db
                .prepare_cached(
                    "SELECT name FROM tools_off WHERE agent=? AND kind=? ORDER BY name LIMIT ?",
                )?
                .query_map(params![command, kind.stored(), MOST], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?)
        };
        Ok(Self {
            servers: read(Kind::Server)?,
            skills: read(Kind::Skill)?,
        })
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.servers.is_empty() && self.skills.is_empty()
    }

    /// Adds to the settings Claude Code gets for one run. A server of ours
    /// with the same name stays.
    pub(crate) fn claude(&self, settings: Option<String>, ours: &[&str]) -> Option<String> {
        if self.is_empty() {
            return settings;
        }
        let mut all: Map<String, Value> = settings
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        let denied: Vec<Value> = self
            .servers
            .iter()
            .filter(|name| !ours.contains(&name.as_str()))
            .map(|name| json!({"serverName": name}))
            .collect();
        if !denied.is_empty() {
            all.insert("deniedMcpServers".into(), Value::Array(denied));
        }
        if !self.skills.is_empty() {
            let off = self.skills.iter().map(|name| (name.clone(), json!("off")));
            all.insert("skillOverrides".into(), Value::Object(off.collect()));
        }
        Some(Value::Object(all).to_string())
    }

    /// Codex's flags for the same. It refuses a server it does not know, so
    /// only those in its own file are named.
    pub(crate) fn codex(&self, profile: &Profile, folder: &Path, ours: &[&str]) -> Vec<String> {
        let mut values = Vec::new();
        if !self.servers.is_empty() {
            let known: BTreeSet<String> = profile.own_servers(folder).into_iter().collect();
            values.extend(
                self.servers
                    .iter()
                    .filter(|name| known.contains(*name) && !ours.contains(&name.as_str()))
                    .filter(|name| name.bytes().all(plain))
                    .map(|name| format!("mcp_servers.{name}.enabled=false")),
            );
        }
        if !self.skills.is_empty() {
            // A JSON string is a TOML string.
            let off: Vec<String> = self
                .skills
                .iter()
                .map(|name| format!("{{name={},enabled=false}}", json!(name)))
                .collect();
            values.push(format!("skills.config=[{}]", off.join(",")));
        }
        values
            .into_iter()
            .flat_map(|value| ["-c".to_owned(), value])
            .collect()
    }

    /// Adds to the settings `OpenCode` gets for one run. It takes a server
    /// only whole, so one that is off names a program that does nothing.
    pub(crate) fn opencode(&self, settings: &mut Value) {
        let Some(all) = settings.as_object_mut() else {
            return;
        };
        if !self.servers.is_empty()
            && let Some(servers) = all
                .entry("mcp")
                .or_insert_with(|| json!({}))
                .as_object_mut()
                .and_then(|mcp| {
                    mcp.entry("servers")
                        .or_insert_with(|| json!({}))
                        .as_object_mut()
                })
        {
            for name in &self.servers {
                servers.entry(name).or_insert_with(
                    || json!({"type": "local", "command": ["true"], "disabled": true}),
                );
            }
        }
        if !self.skills.is_empty() {
            let deny =
                |name: &String| json!({"action": "skill", "resource": name, "effect": "deny"});
            let rules = self.skills.iter().map(deny).collect();
            all.insert("permissions".into(), Value::Array(rules));
        }
    }
}

fn plain(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')
}

impl Store {
    /// Every tool that is off.
    /// # Errors
    /// Returns storage errors.
    pub fn tools_off(&self) -> Result<BTreeSet<Tool>> {
        let db = self.db()?;
        let mut read = db.prepare("SELECT agent,kind,name FROM tools_off LIMIT 16384")?;
        let rows = read.query_map([], |r| {
            let kind: String = r.get(1)?;
            Ok(Tool {
                agent: r.get(0)?,
                kind: if kind == "skill" {
                    Kind::Skill
                } else {
                    Kind::Server
                },
                name: r.get(2)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Turn tools on or off, all of them or none.
    /// # Errors
    /// Refuses an agent that always starts with everything it has.
    pub fn set_tools(&self, tools: &[(Tool, bool)]) -> Result<()> {
        check(tools.len() <= 16_384, "Too many tools")?;
        self.write(|db| {
            for (tool, on) in tools {
                if *on {
                    db.prepare_cached("DELETE FROM tools_off WHERE agent=? AND kind=? AND name=?")?
                        .execute(params![tool.agent, tool.kind.stored(), tool.name])?;
                    continue;
                }
                check(
                    optional(&tool.agent),
                    "This agent always starts with all of its tools",
                )?;
                check(
                    !tool.name.is_empty() && tool.name.len() <= 256,
                    "Unknown tool",
                )?;
                db.prepare_cached("INSERT OR IGNORE INTO tools_off VALUES(?,?,?)")?
                    .execute(params![tool.agent, tool.kind.stored(), tool.name])?;
            }
            let many: Option<i64> = db.query_row(
                "SELECT max(n) FROM (SELECT count(*) n FROM tools_off GROUP BY agent,kind)",
                [],
                |r| r.get(0),
            )?;
            let fits = many.is_none_or(|n| n <= i64::from(MOST));
            fits.then_some(())
                .ok_or_else(|| Error::Invalid("Too many tools are off".into()))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool(agent: &str, kind: Kind, name: &str) -> Tool {
        Tool {
            agent: agent.into(),
            kind,
            name: name.into(),
        }
    }

    #[test]
    fn a_tool_goes_off_for_one_agent_and_comes_back() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path())?;
        let (server, skill) = (
            tool("claude", Kind::Server, "maps"),
            tool("claude", Kind::Skill, "cook"),
        );
        store.set_tools(&[(server.clone(), false), (skill.clone(), false)])?;
        store.set_tools(&[(server.clone(), false)])?;
        assert_eq!(store.tools_off()?.len(), 2);
        assert!(Withheld::of(&store.db()?, "codex")?.is_empty());
        let off = Withheld::of(&store.db()?, "claude")?;
        assert_eq!((off.servers.len(), off.skills.len()), (1, 1));
        store.set_tools(&[(server, true), (skill, true)])?;
        assert!(store.tools_off()?.is_empty());
        let never = tool("grok", Kind::Server, "maps");
        assert!(store.set_tools(&[(never, false)]).is_err());
        Ok(())
    }

    #[test]
    fn each_agent_is_told_in_its_own_words() -> anyhow::Result<()> {
        let off = Withheld {
            servers: vec!["maps".into(), "ours".into()],
            skills: vec!["cook".into()],
        };
        let hooks = Some(r#"{"hooks":{}}"#.to_owned());
        let claude: Value =
            serde_json::from_str(&off.claude(hooks, &["ours"]).unwrap_or_default())?;
        assert_eq!(
            claude,
            json!({"hooks": {}, "deniedMcpServers": [{"serverName": "maps"}],
                "skillOverrides": {"cook": "off"}})
        );
        let mut settings = json!({"mcp": {"servers": {"ours": {"type": "local"}}}});
        off.opencode(&mut settings);
        let at = |path: &str| settings.pointer(path).cloned();
        assert_eq!(at("/mcp/servers/maps/disabled"), Some(json!(true)));
        assert_eq!(at("/mcp/servers/ours/disabled"), None);
        assert_eq!(at("/permissions/0/resource"), Some(json!("cook")));

        let dir = tempfile::tempdir()?;
        std::fs::write(
            dir.path().join("config.toml"),
            "[mcp_servers.maps]\ncommand=\"maps\"\n",
        )?;
        let profile = Profile {
            name: "Codex".into(),
            command: "codex".into(),
            args: Vec::new(),
            home: Some(dir.path().to_owned()),
            usage_file: None,
            usage_account: None,
        };
        assert_eq!(
            off.codex(&profile, dir.path(), &[]),
            [
                "-c",
                "mcp_servers.maps.enabled=false",
                "-c",
                r#"skills.config=[{name="cook",enabled=false}]"#
            ]
        );
        let none = Withheld::default();
        assert_eq!(none.claude(None, &[]), None);
        assert_eq!(none.codex(&profile, dir.path(), &[]), Vec::<String>::new());
        Ok(())
    }
}
