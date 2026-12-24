//! Every setting an agent can read and change by name, wherever it is kept:
//! the window's preferences, the synced interface or the workspace.
use super::Server;
use crate::{Error, Reach, Result, check, rpc::invalid};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::io::Write;

/// What a setting can be.
#[derive(Clone, Copy, Debug)]
pub enum Kind {
    Switch,
    /// From, to and the steps between.
    Range(u16, u16, u16),
    Choice(&'static [&'static str]),
    /// Words, or nothing for the default.
    Text,
}

/// One of the window's own preferences in `preferences.json`.
#[derive(Clone, Copy, Debug)]
pub struct Pref {
    pub name: &'static str,
    pub about: &'static str,
    pub kind: Kind,
    /// The default as JSON.
    pub default: &'static str,
}

const fn pref(name: &'static str, kind: Kind, default: &'static str, about: &'static str) -> Pref {
    Pref {
        name,
        about,
        kind,
        default,
    }
}

const FILE: &str = "preferences.json";
const COUNTING: [&str; 3] = ["system", "twelve", "twenty-four"];

/// The window reads these from its file. Its tests hold this list to its own.
pub const PREFS: [Pref; 31] = [
    pref(
        "notify",
        Kind::Switch,
        "false",
        "Notify when an agent finishes",
    ),
    pref(
        "notify_needed",
        Kind::Switch,
        "false",
        "Notify when an agent waits for an answer",
    ),
    pref(
        "notify_models",
        Kind::Switch,
        "true",
        "Notify when a new frontier model is out",
    ),
    pref(
        "notify_resets",
        Kind::Switch,
        "true",
        "Notify when a usage reset is ready",
    ),
    pref(
        "projects",
        Kind::Choice(&["oldest", "newest", "recent"]),
        "\"oldest\"",
        "Order of projects in the sidebar",
    ),
    pref(
        "leave",
        Kind::Choice(&["direct", "twice"]),
        "\"direct\"",
        "Close the window at once, or only when asked twice",
    ),
    pref(
        "hours",
        Kind::Choice(&COUNTING),
        "\"system\"",
        "12 or 24 hour clock",
    ),
    pref(
        "contrast",
        Kind::Range(50, 200, 5),
        "100",
        "Contrast of lines and quiet text, in percent",
    ),
    pref(
        "glass",
        Kind::Range(40, 100, 5),
        "80",
        "How solid translucent panels are, in percent",
    ),
    pref(
        "corners",
        Kind::Range(0, 200, 10),
        "100",
        "Roundness of corners, in percent of the theme's",
    ),
    pref(
        "row_corner",
        Kind::Range(0, 16, 1),
        "6",
        "Corner of a thread's row in the sidebar, in points",
    ),
    pref("wide", Kind::Switch, "false", "Panels take the whole width"),
    pref(
        "effort_bars",
        Kind::Switch,
        "false",
        "Show effort as bars in the model button",
    ),
    pref(
        "panel_ms",
        Kind::Range(0, 400, 25),
        "200",
        "How long panels take to open, in milliseconds. 0 turns motion off",
    ),
    pref(
        "zoom",
        Kind::Range(50, 200, 5),
        "95",
        "Size of the whole window, in percent",
    ),
    pref(
        "interface_size",
        Kind::Range(12, 20, 1),
        "16",
        "Size of the interface's text, in points",
    ),
    pref(
        "interface_font",
        Kind::Text,
        "null",
        "Font of the interface",
    ),
    pref(
        "prompt_size",
        Kind::Range(12, 20, 1),
        "14",
        "Size of text in the message box, in points",
    ),
    pref("prompt_font", Kind::Text, "null", "Font of the message box"),
    pref(
        "code_size",
        Kind::Range(10, 18, 1),
        "13",
        "Size of code, in points",
    ),
    pref("code_font", Kind::Text, "null", "Font of code"),
    pref("wrap", Kind::Switch, "true", "Wrap long lines of code"),
    pref(
        "send_multiline",
        Kind::Switch,
        "false",
        "Enter also sends a message of several lines",
    ),
    pref(
        "open_at_last",
        Kind::Switch,
        "false",
        "Open a thread at the last message sent",
    ),
    pref(
        "calls",
        Kind::Choice(&["all", "failed", "none", "zen"]),
        "\"all\"",
        "Which tool calls the conversation shows",
    ),
    pref(
        "hide_whitespace",
        Kind::Switch,
        "true",
        "Leave changes in spacing out of diffs",
    ),
    pref(
        "check_updates",
        Kind::Switch,
        "true",
        "Look for new versions of BooCode",
    ),
    pref(
        "keep_awake",
        Kind::Switch,
        "false",
        "Keep the computer awake while agents work",
    ),
    pref(
        "address",
        Kind::Text,
        "null",
        "Address that pairing codes point to",
    ),
    pref(
        "fallback",
        Kind::Text,
        "null",
        "Second address for pairing codes",
    ),
    pref(
        "theme",
        Kind::Choice(&["system", "vetro", "black", "dark", "light"]),
        "\"black\"",
        "Colors. system follows the desktop, vetro is glass",
    ),
];

/// Settings kept in the workspace, with what they can be and what they do.
const KEPT: [(&str, Kind, &str); 11] = [
    (
        "default_provider",
        Kind::Text,
        "Account that new threads start with",
    ),
    (
        "agent_access",
        Kind::Choice(&["full", "project", "sudo"]),
        "How far agents may go in new threads. full is everything the person can do, with a \
         question before each root command. sudo is without the question, and only the person \
         can choose it",
    ),
    (
        "lean_claude",
        Kind::Switch,
        "Start Claude without its MCP servers and skills, for a small first request",
    ),
    (
        "lean_codex",
        Kind::Switch,
        "Start Codex without its MCP servers, plugins and apps",
    ),
    ("large_text", Kind::Switch, "Larger text in conversations"),
    (
        "command_send",
        Kind::Switch,
        "Send with Ctrl+Enter, so Enter makes a new line",
    ),
    (
        "plain_messages",
        Kind::Switch,
        "Show messages as plain text",
    ),
    (
        "full_width",
        Kind::Switch,
        "Conversations take the whole width",
    ),
    ("compact", Kind::Switch, "Tighter rows in the sidebar"),
    (
        "recent_first",
        Kind::Switch,
        "Sort threads by their latest activity",
    ),
    (
        "password_check",
        Kind::Switch,
        "Check messages for saved passwords. Only the person can change it",
    ),
];

/// Not in [`PREFS`]' file, although a person thinks of it as one of them.
fn in_file(pref: &Pref) -> bool {
    pref.name != "theme"
}

impl Kind {
    fn describe(self) -> Value {
        match self {
            Self::Switch => json!("true or false"),
            Self::Range(low, high, step) => json!(format!("{low} to {high} in steps of {step}")),
            Self::Choice(all) => json!(all),
            Self::Text => json!("text, or null for the default"),
        }
    }

    /// The value as it will be kept.
    pub(super) fn accept(self, name: &str, value: &Value) -> Result<Value> {
        let wrong = || {
            let text = |v: Value| v.as_str().map_or_else(|| v.to_string(), str::to_owned);
            Error::Invalid(format!("{name} can be: {}", text(self.describe())))
        };
        Ok(match self {
            Self::Switch => json!(value.as_bool().ok_or_else(wrong)?),
            Self::Range(low, high, step) => {
                let number = value.as_u64().and_then(|v| u16::try_from(v).ok());
                let number = number
                    .filter(|v| (low..=high).contains(v))
                    .ok_or_else(wrong)?;
                let over = number.saturating_sub(low).checked_rem(step).unwrap_or(0);
                check(over == 0, "").map_err(|_| wrong())?;
                json!(number)
            }
            Self::Choice(all) => {
                let word = value.as_str().filter(|v| all.contains(v));
                json!(word.ok_or_else(wrong)?)
            }
            Self::Text if value.is_null() => Value::Null,
            Self::Text => {
                let text = value.as_str().map(str::trim).filter(|t| {
                    !t.is_empty() && t.len() <= 128 && !t.chars().any(char::is_control)
                });
                let text = text.ok_or_else(wrong)?;
                let font = name.ends_with("_font");
                check(
                    !font || !text.contains([',', '"', '\'', '\\']),
                    "Name one font family",
                )?;
                json!(text)
            }
        })
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Search {
    #[serde(default)]
    query: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Choice {
    name: String,
    value: Value,
}

impl Server<'_> {
    fn preferences(&self) -> Result<Map<String, Value>> {
        let path = self.store.directory().join(FILE);
        if !path.try_exists()? {
            return Ok(Map::new());
        }
        let size = path.metadata()?.len();
        check(size <= 65_536, "preferences.json is too large to read")?;
        serde_json::from_slice(&std::fs::read(path)?)
            .map_err(|_| invalid("preferences.json is damaged. The person has to repair it."))
    }

    fn save_preference(&self, name: &str, value: &Value) -> Result<()> {
        let mut all = self.preferences()?;
        all.insert(name.to_owned(), value.clone());
        let mut temp = tempfile::NamedTempFile::new_in(self.store.directory())?;
        temp.write_all(&serde_json::to_vec_pretty(&all)?)?;
        temp.as_file().sync_all()?;
        temp.persist(self.store.directory().join(FILE))
            .map_err(|e| e.error)?;
        // The window watches the workspace for changes, not each file in it.
        Ok(())
    }

    fn kept(&self, name: &str) -> Result<Value> {
        let look = self.store.interface()?.value;
        let lean = self.store.harness_modes()?;
        let on = |command: &str| json!(lean.get(command).copied().unwrap_or(false));
        Ok(match name {
            "theme" => json!(self.store.settings()?.theme),
            "default_provider" => json!(self.store.settings()?.provider),
            "agent_access" => json!(match self.store.reach()? {
                Reach::Computer => "full",
                Reach::Project => "project",
                Reach::Sudo => "sudo",
            }),
            "lean_claude" => on("claude"),
            "lean_codex" => on("codex"),
            "large_text" => json!(look.chat.large),
            "command_send" => json!(look.chat.command_send),
            "plain_messages" => json!(look.chat.plain),
            "full_width" => json!(look.wide == crate::interface::Width::Full),
            "compact" => json!(look.compact),
            "recent_first" => json!(look.recent),
            "password_check" => json!(self.store.password_check()?),
            _ => return Err(unknown(name)),
        })
    }

    pub(super) fn get_settings(&self, search: &Search) -> Result<Value> {
        let file = self.preferences()?;
        let words = search.query.to_lowercase();
        let wanted = |name: &str, about: &str| {
            let all = format!("{} {}", name.replace('_', " "), about.to_lowercase());
            words.split_whitespace().all(|w| all.contains(w))
        };
        let mut out = Vec::new();
        for pref in PREFS.iter().filter(|p| wanted(p.name, p.about)) {
            let value = if in_file(pref) {
                let default = || serde_json::from_str(pref.default).unwrap_or(Value::Null);
                file.get(pref.name).cloned().unwrap_or_else(default)
            } else {
                self.kept(pref.name)?
            };
            out.push(entry(pref.name, pref.kind, pref.about, &value));
        }
        for (name, kind, about) in KEPT.into_iter().filter(|(n, _, a)| wanted(n, a)) {
            out.push(entry(name, kind, about, &self.kept(name)?));
        }
        check(
            !out.is_empty(),
            "No setting matches. Leave the query out to see all of them.",
        )?;
        Ok(json!(out))
    }

    fn change_look(&self, change: impl Fn(&mut crate::interface::Interface)) -> Result<()> {
        self.edit_interface(|look| {
            change(look);
            Ok(())
        })
    }

    pub(super) fn change_setting(&self, choice: &Choice) -> Result<Value> {
        let name = choice.name.as_str();
        let pref = PREFS.iter().find(|p| p.name == name);
        let kind = pref.map(|p| p.kind).or_else(|| {
            KEPT.iter()
                .find(|(n, _, _)| *n == name)
                .map(|(_, kind, _)| *kind)
        });
        let kind = kind.ok_or_else(|| unknown(name))?;
        let before = self.setting(name, pref)?;
        let value = match (&choice.value, pref) {
            (Value::Null, Some(pref)) => serde_json::from_str(pref.default)?,
            (value, _) => kind.accept(name, value)?,
        };
        if pref.is_some_and(in_file) {
            self.save_preference(name, &value)?;
        } else {
            self.keep(name, &value)?;
        }
        Ok(json!({"name": name, "before": before, "now": value}))
    }

    fn setting(&self, name: &str, pref: Option<&Pref>) -> Result<Value> {
        match pref.filter(|p| in_file(p)) {
            Some(pref) => {
                let default = || serde_json::from_str(pref.default).unwrap_or(Value::Null);
                Ok(self
                    .preferences()?
                    .get(name)
                    .cloned()
                    .unwrap_or_else(default))
            }
            None => self.kept(name),
        }
    }

    fn keep(&self, name: &str, value: &Value) -> Result<()> {
        let on = value.as_bool().unwrap_or(false);
        match name {
            "password_check" => Err(invalid(
                "Only the person can turn the password check on or off, in Settings, Passwords",
            )),
            "agent_access" => {
                self.free()?;
                self.store.set_reach(match value.as_str() {
                    Some("full") => Reach::Computer,
                    Some("project") => Reach::Project,
                    _ => {
                        return Err(invalid(
                            "Only the person can turn sudo access on: the shield under the \
                             message, or Settings, Agent access",
                        ));
                    }
                })
            }
            "theme" | "default_provider" => {
                let mut settings = self.store.settings()?;
                let text = value.as_str().map(str::to_owned);
                if name == "theme" {
                    settings.theme = text.unwrap_or(settings.theme);
                } else {
                    settings.provider = text;
                }
                self.store.save_settings(&settings)
            }
            "lean_claude" => self.store.set_harness_lean("claude", on),
            "lean_codex" => self.store.set_harness_lean("codex", on),
            "large_text" => self.change_look(|l| l.chat.large = on),
            "command_send" => self.change_look(|l| l.chat.command_send = on),
            "plain_messages" => self.change_look(|l| l.chat.plain = on),
            "full_width" => self.change_look(|l| {
                l.wide = if on {
                    crate::interface::Width::Full
                } else {
                    crate::interface::Width::Reading
                };
            }),
            "compact" => self.change_look(|l| l.compact = on),
            "recent_first" => self.change_look(|l| l.recent = on),
            _ => Err(unknown(name)),
        }
    }
}

fn unknown(name: &str) -> Error {
    Error::Invalid(format!(
        "There is no setting called {name}. get_settings lists them."
    ))
}

fn entry(name: &str, kind: Kind, about: &str, value: &Value) -> Value {
    json!({"name": name, "value": value, "can_be": kind.describe(), "about": about})
}
