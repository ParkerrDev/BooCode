use crate::{Profile, Result, Store, check};
use rusqlite::{Connection, params};

impl Profile {
    pub(crate) fn apply_model(&mut self, model: &str) -> Result<()> {
        check(
            matches!(
                self.command.as_str(),
                "codex" | "claude" | "opencode" | "bs" | "grok" | "agy" | "hermes" | "pi"
            ),
            "Choose a profile that supports model selection",
        )?;
        check(valid_model_id(model), "Enter a single provider model ID")?;
        if matches!(self.command.as_str(), "opencode" | "bs") {
            check(
                model
                    .split_once('/')
                    .is_some_and(|(provider, name)| !provider.is_empty() && !name.is_empty()),
                "Use provider/model for OpenCode or Brainshell",
            )?;
        }
        check(
            !self.args.iter().any(|arg| {
                arg == "--model" || arg.starts_with("--model=") || arg.starts_with("-m")
            }),
            "This profile already sets the model",
        )?;
        let position = self
            .args
            .iter()
            .position(|arg| arg == "-" || arg == "--")
            .unwrap_or(self.args.len());
        self.args
            .splice(position..position, ["--model".into(), model.into()]);
        Ok(())
    }
}

impl Store {
    /// Set the next turn's model ID, or use the profile default.
    /// # Errors
    /// Rejects a busy thread, unsupported command or invalid provider model.
    pub fn set_model(&self, thread: i64, model: Option<&str>) -> Result<()> {
        self.write(|db| {
            let (name, status): (String, String) = db.query_row(
                "SELECT provider,status FROM threads WHERE id=?",
                [thread],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            check(status != "running", "Stop the agent before changing models")?;
            if let Some(value) = model {
                self.profile(&name)?.apply_model(value)?;
            }
            write_model(db, thread, model)
        })
    }
}

pub(crate) fn write_model(db: &Connection, thread: i64, model: Option<&str>) -> Result<()> {
    db.execute("DELETE FROM thread_effort WHERE thread=?", [thread])?;
    match model {
        Some(value) => {
            db.execute("INSERT INTO thread_models(thread,model) VALUES(?,?) ON CONFLICT(thread) DO UPDATE SET model=excluded.model",params![thread,value])?;
        }
        None => {
            db.execute("DELETE FROM thread_models WHERE thread=?", [thread])?;
        }
    }
    Ok(())
}

#[derive(Debug, Clone)]
pub struct ModelLink {
    provider: String,
    profile: String,
    variant: String,
    previous: Option<String>,
}

impl ModelLink {
    #[must_use]
    pub fn provider(&self) -> &str {
        &self.provider
    }

    #[must_use]
    pub fn saved(&self) -> Option<&str> {
        self.previous.as_deref()
    }

    fn read(&self, db: &Connection) -> Result<Option<String>> {
        use rusqlite::OptionalExtension;
        Ok(db
            .query_row(
                "SELECT model FROM model_links WHERE profile=? AND variant=?",
                params![self.profile, self.variant],
                |r| r.get(0),
            )
            .optional()?)
    }
}

fn profile_key(profile: &Profile) -> Result<String> {
    Ok(blake3::hash(&serde_json::to_vec(profile)?)
        .to_hex()
        .to_string())
}

impl Store {
    /// Resolve exact benchmark variants to the current account's saved IDs.
    /// # Errors
    /// Fails when the profile is unavailable or local mappings cannot be read.
    pub fn model_choices(
        &self,
        provider: &str,
        mut list: crate::Comparison,
    ) -> Result<crate::Comparison> {
        let profile = profile_key(&self.profile(provider)?)?;
        let db = self.db()?;
        for row in list.variants.iter_mut().take(50) {
            row.link = None;
            if let Some(variant) = &row.id {
                let mut link = ModelLink {
                    provider: provider.into(),
                    profile: profile.clone(),
                    variant: variant.clone(),
                    previous: None,
                };
                link.previous = link.read(&db)?;
                row.link = Some(link);
            }
        }
        Ok(list)
    }

    /// Commit a model choice and the account's variant mapping together.
    /// # Errors
    /// Rejects stale mappings, profile changes, busy panes and invalid model IDs.
    pub fn choose_model(
        &self,
        link: &ModelLink,
        target: crate::Target,
        model: &str,
    ) -> Result<i64> {
        self.write(|db| {
            let mut profile = self.profile(&link.provider)?;
            check(profile_key(&profile)? == link.profile, "Profile changed. Search again")?;
            check(link.previous == link.read(db)?, "Model mapping changed. Search again")?;
            profile.apply_model(model)?;
            let id = if let Some(id) = target.thread {
                let valid: bool = db.query_row(
                    "SELECT EXISTS(SELECT 1 FROM threads WHERE id=? AND project=? AND provider=? AND status!='running')",
                    params![id,target.project,link.provider], |r| r.get(0)
                )?;
                check(valid, "Check the pane and stop its agent before changing models")?;
                id
            } else {
                Self::create_thread(db,target.project,&link.provider,target.parent)?
            };
            db.execute(
                "INSERT INTO model_links VALUES(?,?,?) ON CONFLICT(profile,variant) DO UPDATE SET model=excluded.model",
                params![link.profile,link.variant,model]
            )?;
            write_model(db,id,Some(model))?;
            Ok(id)
        })
    }
}

impl Profile {
    /// Validate a provider model ID against this account's existing flags.
    #[must_use]
    pub fn accepts_model(&self, model: &str) -> bool {
        self.clone().apply_model(model).is_ok()
    }

    pub(crate) fn apply_effort(&mut self, level: &str) -> Result<()> {
        let common = matches!(level, "low" | "medium" | "high" | "max" | "xhigh");
        let flags = match self.command.as_str() {
            "codex" if common || matches!(level, "none" | "minimal" | "ultra" | "persistent") => {
                ["-c".into(), format!("model_reasoning_effort=\"{level}\"")]
            }
            "claude" | "agy" if common => ["--effort".into(), level.into()],
            "pi" if common || matches!(level, "off" | "minimal") => {
                ["--thinking".into(), level.into()]
            }
            "grok" if common => ["--reasoning-effort".into(), level.into()],
            _ => return Err(crate::rpc::invalid("Unsupported reasoning effort")),
        };
        check(
            !self.args.iter().any(|a| {
                a.contains("model_reasoning_effort")
                    || a.starts_with("--effort")
                    || a.starts_with("--reasoning-effort")
                    || a.starts_with("--thinking")
            }),
            "This profile already sets reasoning effort",
        )?;
        let pos = self
            .args
            .iter()
            .position(|a| a == "-" || a == "--")
            .unwrap_or(self.args.len());
        self.args.splice(pos..pos, flags);
        Ok(())
    }
}

/// The service tier Codex lists as "Fast" for its models.
pub(crate) const FAST_TIER: &str = "priority";

impl Profile {
    /// Whether this account's provider has a faster service tier to switch on.
    #[must_use]
    pub fn accepts_speed(&self) -> bool {
        self.clone().apply_speed().is_ok()
    }

    pub(crate) fn apply_speed(&mut self) -> Result<()> {
        check(
            self.command == "codex",
            "This provider has no faster service tier",
        )?;
        check(
            !self.args.iter().any(|a| a.contains("service_tier")),
            "This profile already sets the service tier",
        )?;
        let pos = self
            .args
            .iter()
            .position(|a| a == "-" || a == "--")
            .unwrap_or(self.args.len());
        self.args.splice(
            pos..pos,
            ["-c".into(), format!("service_tier=\"{FAST_TIER}\"")],
        );
        Ok(())
    }
}

impl Store {
    /// Switch the faster service tier on or off for a thread, even on a blank pane.
    /// # Errors
    /// Rejects stale targets, providers without the tier and active turns.
    pub fn set_speed(&self, target: crate::Target, provider: &str, fast: bool) -> Result<i64> {
        if fast {
            self.profile(provider)?.apply_speed()?;
        }
        self.write(|db| {
            let id = if let Some(id) = target.thread {
                select_account(db, id, target.project, provider)?;
                id
            } else {
                Self::create_thread(db, target.project, provider, target.parent)?
            };
            db.execute("DELETE FROM thread_speed WHERE thread=?", [id])?;
            if fast {
                db.execute(
                    "INSERT INTO thread_speed(thread,tier) VALUES(?,?)",
                    params![id, FAST_TIER],
                )?;
            }
            Ok(id)
        })
    }

    /// Save model and reasoning preferences as one change, even on a blank pane.
    /// # Errors
    /// Rejects stale targets, incompatible arguments and active turns.
    pub fn configure_model(
        &self,
        target: crate::Target,
        provider: &str,
        model: Option<&str>,
        effort: Option<&str>,
    ) -> Result<i64> {
        let mut profile = self.profile(provider)?;
        if let Some(value) = model {
            profile.apply_model(value)?;
        }
        if let Some(level) = effort {
            check(
                model.is_some(),
                "Choose a model before choosing reasoning effort",
            )?;
            profile.apply_effort(level)?;
        }
        self.write(|db| {
            let id = if let Some(id) = target.thread {
                select_account(db, id, target.project, provider)?;
                id
            } else {
                Self::create_thread(db, target.project, provider, target.parent)?
            };
            write_model(db, id, model)?;
            if let Some(value) = effort {
                db.execute(
                    "INSERT INTO thread_effort(thread,level) VALUES(?,?)",
                    params![id, value],
                )?;
            }
            Ok(id)
        })
    }
}

fn select_account(db: &Connection, id: i64, project: i64, provider: &str) -> Result<()> {
    let changed = db.execute(
        "UPDATE threads SET provider=?3 WHERE id=?1 AND project=?2 AND status!='running'
         AND (provider=?3 OR (status='idle' AND parent IS NULL AND source IS NULL
         AND NOT EXISTS(SELECT 1 FROM messages WHERE thread=?1)
         AND NOT EXISTS(SELECT 1 FROM ci_owners WHERE thread=?1)
         AND NOT EXISTS(SELECT 1 FROM conversation_branches WHERE thread=?1)
         AND NOT EXISTS(SELECT 1 FROM threads WHERE parent=?1)))",
        params![id, project, provider],
    )?;
    check(
        changed == 1,
        "This thread has started. Use a new thread for another provider.",
    )
}

pub(crate) fn valid_model_id(model: &str) -> bool {
    model.len() <= 192
        && model.starts_with(|c: char| c.is_ascii_alphanumeric())
        && model
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-:/#@+".contains(c))
        && !model.contains("..")
}
