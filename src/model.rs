use crate::{Profile, Result, Store, check};
use rusqlite::{Connection, params};

impl Profile {
    pub(crate) fn apply_model(&mut self, model: &str) -> Result<()> {
        check(
            matches!(
                self.command.as_str(),
                "codex" | "claude" | "opencode" | "bs"
            ),
            "Model overrides require a Codex, Claude, ActionShell or OpenCode profile",
        )?;
        check(
            model.len() <= 192
                && model.starts_with(|c: char| c.is_ascii_alphanumeric())
                && model
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "._-:/#@+".contains(c))
                && !model.contains(".."),
            "Enter a single provider model ID",
        )?;
        if matches!(self.command.as_str(), "opencode" | "bs") {
            check(
                model
                    .split_once('/')
                    .is_some_and(|(provider, name)| !provider.is_empty() && !name.is_empty()),
                "Use provider/model for OpenCode or ActionShell",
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
        for row in list.variants.iter_mut().take(12) {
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
