//! Providers and their accounts, models, presets, scores and fallback.
use super::Server;
use crate::{
    Error, MULTI_ACCOUNT, Profile, Result, check,
    fallback::{Mode, Settings},
    interface::{MAX_PRESETS, Preset},
    ladder::Strategy,
    pools::pool_name,
    rpc::invalid,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;

const MAX_MODELS: usize = 200;

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Task {
    /// Another sign-in for a provider BooCode knows.
    AddAccount,
    /// Any command that reads a prompt and prints an answer.
    AddCommand,
    SignIn,
    Enable,
    Disable,
    /// Use this account first in its pool.
    Prefer,
    /// Back to the account with the most usage left.
    PreferAny,
    /// New threads start with it.
    MakeDefault,
    Test,
    Remove,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Edit {
    change: Task,
    account: String,
    provider: Option<String>,
    #[serde(default)]
    command: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Models {
    account: String,
    #[serde(default)]
    query: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Scores {
    #[serde(default)]
    query: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Presets {
    /// Fastest first. Empty lets BooCode choose.
    presets: Vec<Preset>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Order {
    mode: Mode,
    accounts: Option<Vec<String>>,
    /// Accounts whose provider is never a fallback.
    skip: Option<Vec<String>>,
    favor: Option<Strategy>,
}

impl Server<'_> {
    fn configured(&self, name: &str) -> Result<Profile> {
        let all = self.store.configured()?;
        let known = all.iter().map(|p| p.name.clone()).collect::<Vec<_>>();
        all.into_iter().find(|p| p.name == name).ok_or_else(|| {
            Error::Invalid(format!(
                "No account called {name}. There are: {}",
                known.join(", ")
            ))
        })
    }

    pub(super) fn list_providers(&self) -> Result<Value> {
        let look = self.store.interface()?.value;
        let state = self.store.fallback_state()?;
        let usage: BTreeMap<String, crate::Provider> = self
            .store
            .providers()?
            .into_iter()
            .map(|p| (p.name.clone(), p))
            .collect();
        let default = self.store.settings()?.provider;
        let accounts: Vec<Value> = self
            .store
            .configured()?
            .iter()
            .map(|p| {
                let pool = p.pool();
                let read = usage.get(&p.name);
                let limits = read.map(|u| &u.limits);
                json!({
                    "account": p.name, "provider": pool_name(&pool), "enabled": read.is_some(),
                    "default": default.as_deref() == Some(&p.name),
                    "preferred": look.models.accounts.get(&pool) == Some(&p.name),
                    "limits": limits, "usage": read.map(|u| &u.usage_status),
                    "said_it_was_out": state.limits.contains_key(&p.name),
                    "added_here": p.home.is_some(),
                })
            })
            .collect();
        Ok(json!({
            "accounts": accounts,
            "can_add_accounts_for": MULTI_ACCOUNT,
            "fallback": state.settings,
            "presets": look.models.presets,
            "presets_are_automatic": look.models.presets.len() < 2,
        }))
    }

    pub(super) fn update_provider(&self, args: &Edit) -> Result<Value> {
        let name = args.account.trim();
        match args.change {
            Task::AddAccount => {
                self.free()?;
                let provider = args.provider.as_deref().unwrap_or_default();
                check(
                    MULTI_ACCOUNT.contains(&provider),
                    &format!("provider can be: {}", MULTI_ACCOUNT.join(", ")),
                )?;
                self.store.create_account(provider, name)?;
                return Ok(json!({"added": name,
                    "next": "Call sign_in for it. The person signs in in the window that opens."}));
            }
            Task::AddCommand => self.add_command(name, &args.command)?,
            Task::SignIn => {
                self.free()?;
                self.sign_in(name)?;
                return Ok(json!({"sign_in_opened": name,
                    "next": "Tell the person to finish signing in in that window."}));
            }
            Task::Enable | Task::Disable => {
                let on = matches!(args.change, Task::Enable);
                self.store.set_enabled(name, on)?;
            }
            Task::Prefer | Task::PreferAny => {
                let pool = self.configured(name)?.pool();
                let first = matches!(args.change, Task::Prefer);
                self.edit_interface(|look| {
                    if first {
                        look.models.accounts.insert(pool.clone(), name.to_owned());
                    } else {
                        look.models.accounts.remove(&pool);
                    }
                    Ok(())
                })?;
            }
            Task::MakeDefault => {
                let mut settings = self.store.settings()?;
                settings.provider = Some(name.to_owned());
                self.store.save_settings(&settings)?;
            }
            Task::Test => {
                self.free()?;
                self.configured(name)?.test()?;
            }
            Task::Remove => self.store.remove_account(name)?,
        }
        Ok(json!({"account": name, "done": true}))
    }

    fn add_command(&self, name: &str, command: &[String]) -> Result<()> {
        self.free()?;
        let (program, rest) = command
            .split_first()
            .ok_or_else(|| invalid("Give the command as a list of words"))?;
        self.store.add_profile(Profile {
            name: name.to_owned(),
            command: program.clone(),
            args: rest.to_vec(),
            home: None,
            usage_file: None,
            usage_account: None,
        })
    }

    /// Opens the provider's own sign-in where the person can see it.
    fn sign_in(&self, name: &str) -> Result<()> {
        let profile = self.configured(name)?;
        if profile.terminal_login().is_some() {
            // The terminal stays open for as long as the person needs.
            std::thread::spawn(move || profile.sign_in_terminal());
            return Ok(());
        }
        let page = Some("settings:providers".to_owned());
        self.show_in_window(super::projects::Show {
            page,
            ..Default::default()
        })
        .map(drop)
    }

    pub(super) fn list_models(&self, args: &Models) -> Result<Value> {
        let profile = self.configured(&args.account)?;
        let words = args.query.to_lowercase();
        let wanted = |id: &str, name: &str| {
            let all = format!("{} {}", id.to_lowercase(), name.to_lowercase());
            words.split_whitespace().all(|w| all.contains(w))
        };
        let mut rows = Vec::new();
        for m in crate::manifest::current().models(&profile.command) {
            if !m.legacy || !words.is_empty() {
                rows.push((m.id.clone(), m.name.clone(), m.levels.clone()));
            }
        }
        if rows.is_empty() {
            rows = match profile.command.as_str() {
                "codex" => profile
                    .codex_catalog()?
                    .into_iter()
                    .map(|m| (m.id, m.label, m.levels))
                    .collect(),
                "opencode" => profile
                    .opencode_models()?
                    .into_iter()
                    .map(|m| (m.id, m.label, m.variants))
                    .collect(),
                _ => profile
                    .listed_models()?
                    .into_iter()
                    .map(|m| (m.id, m.label, [m.joined, m.levels].concat()))
                    .collect(),
            };
        }
        rows.retain(|(id, name, _)| wanted(id, name));
        let left = rows.len().saturating_sub(MAX_MODELS);
        let rows: Vec<Value> = rows
            .into_iter()
            .take(MAX_MODELS)
            .map(|(id, name, efforts)| json!({"model": id, "name": name, "efforts": efforts}))
            .collect();
        Ok(json!({"models": rows, "not_shown": left}))
    }

    pub(super) fn model_scores(&self, args: &Scores) -> Result<Value> {
        let list = self.store.compare_models(args.query.trim())?;
        let rows: Vec<Value> = list
            .variants
            .iter()
            .take(40)
            .map(|v| {
                json!({"model": v.name, "intelligence": v.all.intelligence,
                    "coding": v.code.intelligence, "usd_per_task": v.all.cost,
                    "seconds_per_task": v.all.time, "tokens_per_task": v.all.tokens,
                    "tokens_per_second": v.speed, "usd_per_million_input": v.input,
                    "usd_per_million_output": v.output})
            })
            .collect();
        Ok(
            json!({"source": "Artificial Analysis via Slopalytics", "measured": list.date(), "note": list.warning, "models": rows}),
        )
    }

    pub(super) fn set_presets(&self, args: &Presets) -> Result<Value> {
        let few = args.presets.len() <= MAX_PRESETS;
        check(
            few,
            &format!("Up to {MAX_PRESETS} presets fit on the slider"),
        )?;
        check(
            args.presets.len() != 1,
            "The slider needs two presets or more. Send none for the automatic ones",
        )?;
        for preset in &args.presets {
            let accounts = self.store.configured()?;
            let known = accounts.iter().find(|p| p.name == preset.provider);
            let profile = known
                .ok_or_else(|| Error::Invalid(format!("No account called {}", preset.provider)))?;
            check(
                profile.accepts_model(&preset.model),
                &format!("{} cannot run {}", preset.provider, preset.model),
            )?;
        }
        self.edit_interface(|look| {
            look.models.presets.clone_from(&args.presets);
            Ok(())
        })?;
        Ok(json!({"presets": args.presets, "automatic": args.presets.is_empty()}))
    }

    pub(super) fn set_fallback(&self, args: Order) -> Result<Value> {
        let kept = self.store.fallback_state()?.settings;
        let accounts = args.accounts.unwrap_or(kept.accounts);
        for name in &accounts {
            self.configured(name)?;
        }
        let skipped = match args.skip {
            Some(names) => names
                .iter()
                .take(256)
                .map(|name| Ok(self.configured(name)?.pool()))
                .collect::<Result<_>>()?,
            None => kept.skipped,
        };
        let settings = Settings {
            mode: args.mode,
            accounts,
            skipped,
        };
        self.store.save_fallback(&settings)?;
        if let Some(strategy) = args.favor {
            self.edit_interface(|look| {
                look.models.strategy = strategy;
                Ok(())
            })?;
        }
        Ok(json!(settings))
    }
}
