use crate::{Profile, Result, Store, check};
use rusqlite::{Connection, params};

impl Profile {
    pub(crate) fn apply_model(&mut self, model: &str) -> Result<()> {
        check(
            matches!(
                self.command.as_str(),
                "codex" | "claude" | "opencode" | "bs"
            ),
            "Model overrides require a Codex, Claude, Brainshell or OpenCode profile",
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
