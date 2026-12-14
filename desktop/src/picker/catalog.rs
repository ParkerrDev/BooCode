use crate::Studio;
use omarchycode::Profile;
pub use omarchycode::interface::ModelPreferences as Preferences;
use serde::Deserialize;
use std::{collections::BTreeMap, io::Read, path::PathBuf};

#[derive(Default, Debug, Clone)]
pub struct Choice {
    pub provider: String,
    pub id: String,
    pub name: String,
    pub context: Option<u64>,
    pub levels: Vec<String>,
    pub variants: Vec<String>,
    pub default: String,
    pub recent: Option<i64>,
}

impl Choice {
    pub fn options(&self) -> &[String] {
        if self.variants.is_empty() {
            &self.levels
        } else {
            &self.variants
        }
    }

    pub fn covers(&self, id: &str) -> bool {
        self.id == id
            || id.split_once('#').is_some_and(|(base, variant)| {
                base == self.id && self.variants.iter().any(|v| v == variant)
            })
    }

    pub fn selection(&self, option: Option<&str>) -> (Option<String>, Option<String>) {
        if let Some(variant) = option.filter(|_| !self.variants.is_empty()) {
            return (Some(format!("{}#{variant}", self.id)), None);
        }
        (
            (!self.id.is_empty()).then(|| self.id.clone()),
            option.map(str::to_owned),
        )
    }

    pub fn display(&self) -> (&str, Option<&str>) {
        let full = if self.name.is_empty() {
            self.id.as_str()
        } else {
            &self.name
        };
        let Some((sub, _)) = self.id.split_once('/').filter(|(sub, _)| !sub.is_empty()) else {
            return (full, None);
        };
        let short = full
            .get(..sub.len())
            .filter(|p| p.eq_ignore_ascii_case(sub))
            .and_then(|_| full.get(sub.len()..))
            .filter(|s| s.starts_with(['.', ':', '/', '-']) || s.starts_with(char::is_whitespace))
            .map(|s| s.trim_start_matches(['.', ':', '/', '-', ' ']))
            .filter(|s| !s.is_empty())
            .unwrap_or(full);
        (short, Some(sub))
    }
    pub fn key(&self) -> (String, String) {
        (self.provider.clone(), self.id.clone())
    }
    pub fn row_key(&self) -> String {
        self.recent.map_or_else(
            || {
                if self.id.is_empty() {
                    format!("choose-{}", self.provider)
                } else {
                    format!("pick-{}-{}", self.provider, self.id)
                }
            },
            |id| format!("model-{id}"),
        )
    }
}

#[derive(Deserialize)]
struct Cache {
    models: Vec<Model>,
}
#[derive(Deserialize)]
struct Model {
    slug: String,
    display_name: String,
    visibility: String,
    context_window: Option<u64>,
    default_reasoning_level: Option<String>,
    #[serde(default)]
    supported_reasoning_levels: Vec<Level>,
}
#[derive(Deserialize)]
struct Level {
    effort: String,
}

fn codex_models(p: &Profile) -> Option<Vec<Choice>> {
    let home = p
        .home
        .clone()
        .or_else(|| std::env::var_os("CODEX_HOME").map(PathBuf::from))
        .or_else(|| std::env::var_os("HOME").map(|s| PathBuf::from(s).join(".codex")))?;
    let path = home.join("models_cache.json");
    let meta = path.symlink_metadata().ok()?;
    if !home.is_absolute() || !meta.is_file() || meta.len() > 4_194_304 {
        return None;
    }
    let data: Cache =
        serde_json::from_reader(std::fs::File::open(path).ok()?.take(4_194_304)).ok()?;
    Some(
        data.models
            .into_iter()
            .filter(|m| m.visibility == "list" && p.accepts_model(&m.slug))
            .take(256)
            .map(|m| Choice {
                provider: p.name.clone(),
                id: m.slug,
                name: m
                    .display_name
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(96)
                    .collect(),
                context: m.context_window,
                default: m.default_reasoning_level.unwrap_or_default(),
                levels: m
                    .supported_reasoning_levels
                    .into_iter()
                    .map(|v| v.effort)
                    .filter(|s| {
                        matches!(
                            s.as_str(),
                            "none"
                                | "minimal"
                                | "low"
                                | "medium"
                                | "high"
                                | "xhigh"
                                | "max"
                                | "ultra"
                                | "persistent"
                        )
                    })
                    .take(12)
                    .collect(),
                variants: Vec::new(),
                recent: None,
            })
            .collect(),
    )
}

/// Claude Code's models as T3 Code lists them, newest first, each with the
/// highest effort it accepts.
const CLAUDE: [(&str, &str); 14] = [
    ("claude-opus-5-5", "xhigh"),
    ("claude-sonnet-5-5", "xhigh"),
    ("claude-fable-5-2", "xhigh"),
    ("claude-fable-5-1", "xhigh"),
    ("claude-fable-5", "xhigh"),
    ("claude-opus-5", "xhigh"),
    ("claude-opus-4-8", "xhigh"),
    ("claude-opus-4-7", "xhigh"),
    ("claude-opus-4-6", "high"),
    ("claude-opus-4-5", "high"),
    ("claude-sonnet-5", "xhigh"),
    ("claude-sonnet-4-6", "high"),
    ("claude-haiku-5-5", "xhigh"),
    ("claude-haiku-4-5", ""),
];

fn claude_models(p: &Profile) -> Vec<Choice> {
    CLAUDE
        .into_iter()
        .filter(|(id, _)| p.accepts_model(id))
        .map(|(id, top)| Choice {
            provider: p.name.clone(),
            id: id.into(),
            name: omarchycode::names::model_name(id),
            levels: match top {
                "xhigh" => vec!["low", "medium", "high", "xhigh", "max"],
                "high" => vec!["low", "medium", "high", "max"],
                _ => vec![],
            }
            .into_iter()
            .map(String::from)
            .collect(),
            ..Choice::default()
        })
        .collect()
}

pub type Catalog = BTreeMap<String, Vec<Choice>>;

pub fn read(profiles: &[Profile]) -> Catalog {
    let mut list = Catalog::new();
    for p in profiles.iter().take(32) {
        let models = match p.command.as_str() {
            "codex" => codex_models(p).unwrap_or_default(),
            "claude" => claude_models(p),
            _ => continue,
        };
        list.insert(p.name.clone(), models);
    }
    list
}

impl Studio {
    fn include_saved_model(&self, p: &Profile, entries: &mut Vec<Choice>) {
        let Some(t) = self
            .active
            .target
            .thread
            .and_then(|id| self.thread(id))
            .filter(|t| t.provider == p.name)
        else {
            return;
        };
        let Some(id) = t.model.as_ref().filter(|id| p.accepts_model(id)) else {
            return;
        };
        if let Some(choice) = entries.iter_mut().find(|m| m.covers(id)) {
            if let Some(level) = &t.effort
                && !choice.levels.contains(level)
            {
                choice.levels.push(level.clone());
            }
        } else {
            entries.insert(
                0,
                Choice {
                    provider: p.name.clone(),
                    name: omarchycode::names::model_name(id),
                    id: id.clone(),
                    levels: t.effort.iter().cloned().collect(),
                    recent: Some(t.id),
                    ..Choice::default()
                },
            );
        }
    }

    pub fn catalog_for(&self, p: &Profile) -> Vec<Choice> {
        let mut entries = self
            .selector
            .available
            .get(&p.name)
            .cloned()
            .unwrap_or_default();
        for (_, id) in self
            .prefs
            .custom
            .iter()
            .chain(self.prefs.favorites.iter())
            .filter(|(name, _)| name == &p.name)
            .take(256)
        {
            if p.accepts_model(id) && !entries.iter().any(|m| m.id == *id) {
                entries.push(Choice {
                    provider: p.name.clone(),
                    name: omarchycode::names::model_name(id),
                    id: id.clone(),
                    ..Choice::default()
                });
            }
        }
        for t in self
            .data
            .overview
            .threads
            .iter()
            .take(512)
            .filter(|t| t.provider == p.name)
        {
            let Some(id) = t.model.as_ref() else { continue };
            if entries.iter().any(|m| m.covers(id)) || !p.accepts_model(id) {
                continue;
            }
            entries.push(Choice {
                provider: p.name.clone(),
                name: omarchycode::names::model_name(id),
                id: id.clone(),
                recent: Some(t.id),
                ..Choice::default()
            });
            if entries.len() >= 256 {
                break;
            }
        }
        self.include_saved_model(p, &mut entries);
        if !self.prefs.order.is_empty() {
            let order: std::collections::BTreeMap<_, _> = self
                .prefs
                .order
                .iter()
                .take(256)
                .enumerate()
                .filter(|(_, entry)| entry.0 == p.name)
                .map(|(n, entry)| (entry.1.as_str(), n))
                .collect();
            entries.sort_by_key(|item| order.get(item.id.as_str()).copied().unwrap_or(usize::MAX));
        }
        entries
    }
}

pub fn discover(profile: &Profile) -> omarchycode::Result<Vec<Choice>> {
    if profile.command == "opencode" {
        return profile.opencode_models().map(|models| {
            models
                .into_iter()
                .map(|model| Choice {
                    name: model.label,
                    id: model.id,
                    variants: model.variants,
                    context: model.context,
                    provider: profile.name.clone(),
                    ..Choice::default()
                })
                .collect()
        });
    }
    let cached = codex_models(profile).unwrap_or_default();
    let mut live = profile.codex_catalog()?;
    live.sort_by_key(|m| !m.preferred);
    Ok(live
        .into_iter()
        .map(|m| {
            let context = cached.iter().find(|v| v.id == m.id).and_then(|v| v.context);
            Choice {
                provider: profile.name.clone(),
                id: m.id,
                name: m.label,
                context,
                levels: m.levels,
                default: m.default,
                variants: Vec::new(),
                recent: None,
            }
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_public_models_from_the_selected_account_are_offered() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let p = Profile {
            name: "Work".into(),
            command: "codex".into(),
            args: vec![],
            home: Some(dir.path().into()),
            usage_file: None,
            usage_account: None,
        };
        let file = dir.path().join("models_cache.json");
        std::fs::write(
            &file,
            r#"{"models":[{"visibility":"list","slug":"gpt-test","display_name":"One","supported_reasoning_levels":[{"effort":"high"}]},{"visibility":"hide","slug":"secret","display_name":"Two"},{"visibility":"list","slug":"--flag","display_name":"Three"}]}"#,
        )?;
        let choices = codex_models(&p).unwrap_or_default();
        assert_eq!(choices.len(), 1);
        assert!(
            choices
                .first()
                .is_some_and(|c| c.levels == ["high"] && c.id == "gpt-test")
        );
        std::fs::write(file, b"{}")?;
        assert!(codex_models(&p).is_none());
        Ok(())
    }
}
