//! Model lists printed by command lines that have no API of their own:
//! Antigravity's `agy models` and Grok's `grok models`.
use crate::{Profile, Result, check, rpc};
use tokio::process::Command;

/// One model as its command line lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedModel {
    pub id: String,
    pub label: String,
    /// Efforts that are part of the model's ID: `gemini-helium` at `high` is
    /// the model `gemini-helium-high`.
    pub joined: Vec<String>,
    /// Efforts chosen with a flag of their own.
    pub levels: Vec<String>,
}

const MAX_LINES: usize = 512;
/// Shortest last, so `-xhigh` is not read as `-high`.
const JOINED: [&str; 5] = ["xhigh", "medium", "high", "low", "max"];
const SHOWN: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];

/// The base of an Antigravity model ID and the effort at its end.
#[must_use]
pub fn split_effort(id: &str) -> Option<(&str, &str)> {
    JOINED.iter().find_map(|level| {
        let base = id.strip_suffix(level)?.strip_suffix('-')?;
        (!base.is_empty()).then(|| {
            (
                base,
                id.get(base.len().saturating_add(1)..).unwrap_or(level),
            )
        })
    })
}

/// The listed name, or the one its ID spells out when the list leaves the
/// version away: `gemini-4-hydrogen` is listed as Gemini Hydrogen.
fn full_name(id: &str, label: &str) -> String {
    let digit = |s: &str| s.contains(|c: char| c.is_ascii_digit());
    if digit(id) && !digit(label) {
        crate::names::model_name(id)
    } else {
        label.trim().into()
    }
}

fn antigravity(out: &str) -> Vec<ListedModel> {
    let mut list: Vec<ListedModel> = Vec::new();
    for line in out.lines().take(MAX_LINES) {
        let Some((id, label)) = line.trim().split_once('\t') else {
            continue;
        };
        let Some((base, level)) = split_effort(id) else {
            if !list.iter().any(|m| m.id == id) {
                list.push(ListedModel {
                    id: id.into(),
                    label: full_name(id, label),
                    joined: Vec::new(),
                    levels: Vec::new(),
                });
            }
            continue;
        };
        if let Some(model) = list.iter_mut().find(|m| m.id == base) {
            model.joined.push(level.into());
            continue;
        }
        let name = label.rsplit_once(" (").map_or(label, |(name, _)| name);
        list.push(ListedModel {
            id: base.into(),
            label: full_name(base, name),
            joined: vec![level.into()],
            levels: Vec::new(),
        });
    }
    for model in &mut list {
        model
            .joined
            .sort_by_key(|l| SHOWN.iter().position(|s| s == l));
    }
    list
}

/// `  * grok-4.7 (default)` and `  - grok-4.6`, the default one first.
fn grok(out: &str) -> Vec<ListedModel> {
    let mut list = Vec::new();
    for line in out.lines().take(MAX_LINES).map(str::trim) {
        let Some(rest) = line.strip_prefix("* ").or_else(|| line.strip_prefix("- ")) else {
            continue;
        };
        let Some(id) = rest.split_whitespace().next() else {
            continue;
        };
        let model = ListedModel {
            label: crate::names::model_name(id),
            id: id.into(),
            joined: Vec::new(),
            levels: ["low", "medium", "high", "xhigh"].map(String::from).into(),
        };
        if line.starts_with('*') {
            list.insert(0, model);
        } else {
            list.push(model);
        }
    }
    list
}

impl Profile {
    /// List the models of an Antigravity or Grok account without running a turn.
    /// # Errors
    /// Rejects other commands, timeouts and an unreadable list.
    pub fn listed_models(&self) -> Result<Vec<ListedModel>> {
        check(
            matches!(self.command.as_str(), "agy" | "grok"),
            "This provider has no model list",
        )?;
        let mut cmd = Command::new(&self.command);
        crate::provider::configure_home(&mut cmd, self)?;
        cmd.arg("models").current_dir("/").env("NO_COLOR", "1");
        let out = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?
            .block_on(rpc::exchange(cmd, None))?;
        let mut list = if self.command == "agy" {
            antigravity(&out)
        } else {
            grok(&out)
        };
        list.retain(|m| self.accepts_model(&m.id));
        list.truncate(256);
        Ok(list)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn efforts_in_the_name_become_one_model_with_choices() -> anyhow::Result<()> {
        let list = antigravity(
            "Fetching available models...\ngemini-helium-high\tGemini Helium (High)\n\
             gemini-helium-xhigh\tGemini Helium (XHigh)\ngemini-helium-low\tGemini Helium (Low)\n\
             gemini-plain\tGemini Plain\ngemini-4-hydrogen-low\tGemini Hydrogen (Low)\n",
        );
        let [helium, plain, hydrogen] = list.as_slice() else {
            anyhow::bail!("expected three models")
        };
        assert_eq!(
            (&*helium.id, &*helium.label),
            ("gemini-helium", "Gemini Helium")
        );
        assert_eq!(hydrogen.label, "Gemini 4 Hydrogen");
        assert_eq!(crate::names::model_name("gemini-helium"), "Gemini Helium");
        assert_eq!(helium.joined, ["low", "high", "xhigh"]);
        assert_eq!((&*plain.id, plain.joined.len()), ("gemini-plain", 0));
        assert_eq!(
            split_effort("gemini-helium-xhigh"),
            Some(("gemini-helium", "xhigh"))
        );
        assert_eq!(split_effort("gemini-pro-agent"), None);
        Ok(())
    }

    #[test]
    fn the_default_grok_model_comes_first() {
        let list = grok("Default model: grok-4.7\n\n  - grok-4.6\n  * grok-4.7 (default)\n");
        let ids: Vec<_> = list.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["grok-4.7", "grok-4.6"]);
        assert_eq!(list.first().map(|m| m.label.as_str()), Some("Grok 4.7"));
    }
}
