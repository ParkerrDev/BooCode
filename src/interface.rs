pub mod receipt;
use crate::{Error, Result, Settings, Store, T3Preferences, check};
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    time::Duration,
};

pub type ModelKey = (String, String);

/// One stop on the composer's model slider: a model and the effort it runs at.
#[derive(Debug, Default, Clone, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preset {
    pub provider: String,
    pub model: String,
    /// `None` leaves the effort to the provider.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
}

/// The slider holds this many stops at most.
pub const MAX_PRESETS: usize = 8;

#[derive(Debug, Default, Clone, Eq, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ModelPreferences {
    pub favorites: BTreeSet<ModelKey>,
    pub hidden: BTreeSet<ModelKey>,
    pub custom: BTreeSet<ModelKey>,
    pub order: Vec<ModelKey>,
    /// Empty means the stops are worked out from the accounts that are signed in.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub presets: Vec<Preset>,
    /// What the automatic stops and the automatic fallback favor.
    #[serde(skip_serializing_if = "crate::ladder::Strategy::is_default")]
    pub strategy: crate::ladder::Strategy,
    /// The stops in `presets` are kept but the automatic ones are used.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub automatic: bool,
    /// The model follows each prompt.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub auto: bool,
    /// The models a saved Intelligence Index chart shows.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub chart: Vec<String>,
    /// The account to use in each pool of accounts. A pool without one here
    /// takes whichever has the most usage left.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub accounts: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Copy, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Chat {
    pub large: bool,
    pub command_send: bool,
    pub plain: bool,
}

#[derive(Debug, Clone, Copy, Default, Eq, PartialEq, Serialize, Deserialize)]
pub enum Width {
    #[default]
    Reading,
    Full,
}

#[derive(Debug, Default, Clone, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Interface {
    pub models: ModelPreferences,
    pub chat: Chat,
    pub wide: Width,
    pub compact: bool,
    pub recent: bool,
}

#[derive(Debug, Clone, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Snapshot {
    pub revision: i64,
    pub value: Interface,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowModels {
    pub imported_t3: bool,
    #[serde(flatten)]
    pub values: ModelPreferences,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct LegacyDisplay {
    chat: Chat,
    wide: Width,
    compact: bool,
    recent: bool,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Legacy {
    models: WindowModels,
    display: LegacyDisplay,
}

fn valid_effort(level: &str) -> bool {
    (1..=16).contains(&level.len()) && level.bytes().all(|b| b.is_ascii_lowercase())
}

fn valid_key((provider, id): &ModelKey) -> bool {
    crate::accounts::valid_name(provider) && crate::model::valid_model_id(id) && !id.contains(":/")
}

impl Interface {
    /// Check sizes and identifiers before accepting a peer's preferences.
    /// # Errors
    /// Rejects oversized collections, paths and invalid profile or model IDs.
    pub fn validate(&self) -> Result<()> {
        let m = &self.models;
        check(
            m.favorites.len() <= 1024
                && m.hidden.len() <= 1024
                && m.custom.len() <= 256
                && m.order.len() <= 256,
            "Too many model preferences",
        )?;
        check(
            m.favorites
                .iter()
                .chain(&m.hidden)
                .chain(&m.custom)
                .chain(&m.order)
                .all(valid_key),
            "Invalid provider name or model ID in preferences",
        )?;
        check(m.presets.len() <= MAX_PRESETS, "Too many model presets")?;
        check(
            m.chart.len() <= 2000 && m.chart.iter().all(|id| (1..=128).contains(&id.len())),
            "Invalid saved chart",
        )?;
        check(
            m.presets.iter().all(|p| {
                valid_key(&(p.provider.clone(), p.model.clone()))
                    && p.effort.as_deref().is_none_or(valid_effort)
            }),
            "Invalid model preset",
        )?;
        check(
            m.accounts.len() <= 64
                && m.accounts
                    .iter()
                    .flat_map(|(pool, account)| [pool, account])
                    .all(|name| crate::accounts::valid_name(name)),
            "Invalid account choice in preferences",
        )
    }

    fn import(&mut self, t3: T3Preferences) {
        let m = &mut self.models;
        m.order = t3.order.into_iter().filter(valid_key).take(256).collect();
        for key in t3.hidden.into_iter().take(256).filter(valid_key) {
            if !m.favorites.contains(&key) {
                m.hidden.insert(key);
            }
        }
        for key in t3.favorites.into_iter().take(256).filter(valid_key) {
            if !m.hidden.contains(&key) {
                m.favorites.insert(key);
            }
        }
        m.custom
            .extend(t3.custom.into_iter().take(256).filter(valid_key));
        if let Some(value) = t3.command_send {
            self.chat.command_send = value;
        }
        if let Some(value) = t3.large {
            self.chat.large = value;
        }
        if let Some(value) = t3.wide {
            self.wide = if value { Width::Full } else { Width::Reading };
        }
    }
}

fn read(db: &Connection) -> Result<Option<Snapshot>> {
    let raw: Option<(i64, String)> = db
        .query_row("SELECT revision,body FROM interface WHERE id=1", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .optional()?;
    let Some((revision, json)) = raw else {
        return Ok(None);
    };
    let value: Interface = serde_json::from_str(&json)?;
    value.validate()?;
    Ok(Some(Snapshot { revision, value }))
}

fn write(db: &Connection, revision: i64, value: &Interface) -> Result<i64> {
    value.validate()?;
    let next = revision
        .checked_add(1)
        .ok_or_else(|| Error::Invalid("Preference revision limit".into()))?;
    db.execute(
        "INSERT INTO interface(id,revision,body) VALUES(1,?,?)
         ON CONFLICT(id) DO UPDATE SET revision=excluded.revision,body=excluded.body",
        (next, serde_json::to_string(value)?),
    )?;
    Ok(next)
}

pub(crate) fn on_import(db: &Connection, prefs: T3Preferences) -> Result<()> {
    if let Some(mut current) = read(db)? {
        current.value.import(prefs);
        write(db, current.revision, &current.value)?;
    }
    Ok(())
}

impl Store {
    /// Read the workspace's presentation settings. Only the original primary window seeds them.
    /// # Errors
    /// Fails on a corrupt legacy session, invalid preferences or inaccessible storage.
    pub fn interface(&self) -> Result<Snapshot> {
        if let Some(saved) = read(&self.db()?)? {
            return Ok(saved);
        }
        let legacy: Legacy =
            crate::session::read(&self.directory().join("desktop-1.json"))?.unwrap_or_default();
        self.write(|db| {
            if let Some(saved) = read(db)? {
                return Ok(saved);
            }
            let mut value = Interface {
                models: legacy.models.values,
                chat: legacy.display.chat,
                wide: legacy.display.wide,
                compact: legacy.display.compact,
                recent: legacy.display.recent,
            };
            if !legacy.models.imported_t3
                && let Some(prefs) = Self::read_t3_preferences(db)?
            {
                value.import(prefs);
            }
            let revision = write(db, 0, &value)?;
            Ok(Snapshot { revision, value })
        })
    }

    /// Save a desktop edit only if it still matches the visible revision.
    /// # Errors
    /// Reports concurrent edits, contention and invalid input without replacing newer values.
    pub fn save_interface(&self, revision: i64, next: &Interface) -> Result<i64> {
        let mut db = self.writer()?;
        db.busy_timeout(Duration::from_millis(12))?;
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        crate::store::check_writable_schema(&tx)?;
        let current = read(&tx)?.ok_or_else(|| Error::Invalid("Open preferences first".into()))?;
        check(
            current.revision == revision,
            "Preferences changed on another device or window. Review and retry.",
        )?;
        let saved = if current.value == *next {
            revision
        } else {
            write(&tx, revision, next)?
        };
        tx.commit()?;
        Ok(saved)
    }

    /// Commit a negotiated sync proposal, including theme and provider, in one transaction.
    /// # Errors
    /// Invalid data and storage errors roll back the complete update.
    pub fn apply_preferences(
        &self,
        expected: &Settings,
        next: &Settings,
        ui: Option<&Snapshot>,
    ) -> Result<bool> {
        self.write(|db| self.apply_preferences_in(db, expected, next, ui))
    }

    fn apply_preferences_in(
        &self,
        db: &Connection,
        expected: &Settings,
        next: &Settings,
        ui: Option<&Snapshot>,
    ) -> Result<bool> {
        if Self::read_settings(db)? != *expected {
            return Ok(false);
        }
        if let Some(ui) = ui {
            let Some(current) = read(db)? else {
                return Ok(false);
            };
            if current.revision != ui.revision {
                return Ok(false);
            }
            if current.value != ui.value {
                write(db, current.revision, &ui.value)?;
            }
        }
        if expected != next {
            self.write_settings(db, next, Some(expected))?;
        }
        Ok(true)
    }
}
