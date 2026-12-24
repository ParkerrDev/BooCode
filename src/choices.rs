//! The models an account offers: what the provider lists, by name, with the
//! effort levels each one takes. The desktop's picker and the phone share it.
use crate::Profile;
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
    /// Superseded by a newer model: folded away unless it is a favorite.
    pub legacy: bool,
    /// The variant is part of the model's name, as in `gemini-helium-high`.
    pub joined: bool,
}

impl Choice {
    #[must_use]
    pub fn options(&self) -> &[String] {
        if self.variants.is_empty() {
            &self.levels
        } else {
            &self.variants
        }
    }

    #[must_use]
    pub fn covers(&self, id: &str) -> bool {
        let parts = if self.joined {
            crate::split_effort(id)
        } else {
            id.split_once('#')
        };
        self.id == id
            || parts.is_some_and(|(base, variant)| {
                base == self.id && self.variants.iter().any(|v| v == variant)
            })
    }

    /// The model ID that runs this variant.
    #[must_use]
    pub fn variant_id(&self, variant: &str) -> String {
        let mark = if self.joined { '-' } else { '#' };
        format!("{}{mark}{variant}", self.id)
    }

    pub fn selection(&self, option: Option<&str>) -> (Option<String>, Option<String>) {
        // A joined name is not a model without its effort.
        let option =
            option.or_else(|| Some(self.default.as_str()).filter(|d| self.joined && !d.is_empty()));
        if let Some(variant) = option.filter(|_| !self.variants.is_empty()) {
            return (Some(self.variant_id(variant)), None);
        }
        (
            (!self.id.is_empty()).then(|| self.id.clone()),
            option.map(str::to_owned),
        )
    }

    #[must_use]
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
    /// Whether every word of a lowercase search is in the model's name, ID or account.
    #[must_use]
    pub fn matches(&self, query: &str) -> bool {
        let value = format!("{} {} {}", self.name, self.id, self.provider).to_lowercase();
        query
            .split_whitespace()
            .take(16)
            .all(|word| value.contains(word))
    }
    #[must_use]
    pub fn key(&self) -> (String, String) {
        (self.provider.clone(), self.id.clone())
    }
    #[must_use]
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
                ..Choice::default()
            })
            .collect(),
    )
}

/// Claude Code's models as the published list has them, in its order.
fn claude_models(p: &Profile) -> Vec<Choice> {
    crate::manifest::current()
        .models("claude")
        .iter()
        .filter(|m| p.accepts_model(&m.id))
        .map(|m| Choice {
            provider: p.name.clone(),
            id: m.id.clone(),
            name: m.name.clone(),
            levels: m.levels.clone(),
            default: m.level.clone(),
            ..Choice::default()
        })
        .collect()
}

/// Marks what the published list calls superseded, whoever listed the model.
fn mark_legacy(command: &str, models: &mut [Choice]) {
    let list = crate::manifest::current();
    for m in models {
        let all_variants = m.joined
            && !m.variants.is_empty()
            && m.variants
                .iter()
                .all(|v| list.legacy(command, &m.variant_id(v)));
        m.legacy = all_variants || list.legacy(command, &m.id);
    }
}

pub type Catalog = BTreeMap<String, Vec<Choice>>;

/// The models that can be listed without running anything.
#[must_use]
pub fn read(profiles: &[Profile]) -> Catalog {
    let mut list = Catalog::new();
    for p in profiles.iter().take(32) {
        let mut models = match p.command.as_str() {
            "codex" => codex_models(p).unwrap_or_default(),
            "claude" => claude_models(p),
            _ => continue,
        };
        mark_legacy(&p.command, &mut models);
        list.insert(p.name.clone(), models);
    }
    list
}

fn listed(profile: &Profile) -> crate::Result<Vec<Choice>> {
    let mut models: Vec<Choice> = profile
        .listed_models()?
        .into_iter()
        .map(|m| Choice {
            provider: profile.name.clone(),
            id: m.id,
            name: m.label,
            levels: m.levels,
            joined: !m.joined.is_empty(),
            default: ["medium", "high"]
                .iter()
                .find(|l| m.joined.iter().any(|v| v == *l))
                .map(|l| (*l).to_owned())
                .or_else(|| m.joined.first().cloned())
                .unwrap_or_default(),
            variants: m.joined,
            ..Choice::default()
        })
        .collect();
    mark_legacy(&profile.command, &mut models);
    Ok(models)
}

/// Ask the provider's own tool what the account may use.
/// # Errors
/// Reports a tool that is missing, signed out or too slow.
pub fn discover(profile: &Profile) -> crate::Result<Vec<Choice>> {
    if matches!(profile.command.as_str(), "agy" | "grok") {
        return listed(profile);
    }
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
    let mut models: Vec<Choice> = live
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
                ..Choice::default()
            }
        })
        .collect();
    mark_legacy(&profile.command, &mut models);
    Ok(models)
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
