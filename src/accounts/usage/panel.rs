use super::{field, selected, summarize, usage_file};
use crate::{Profile, Result, Store};
use serde_json::{Value, json};
use std::collections::HashSet;

impl Profile {
    pub(crate) fn can_reset(&self) -> bool {
        self.command == "codex"
            && (self.home.is_some() || (self.usage_file.is_none() && self.usage_account.is_none()))
    }
}

impl Store {
    /// Render the enabled subscriptions without exporting account paths, secrets or model logs.
    /// # Errors
    /// Returns configuration errors.
    pub fn usage_panel(&self) -> Result<Value> {
        let mut seen = HashSet::new();
        let mut profiles = Vec::new();
        for profile in self.profiles()?.into_iter().take(64) {
            let file = usage_file(&profile);
            let reading = file
                .as_ref()
                .ok_or("Unsupported")
                .and_then(|path| selected(path, &profile));
            let row = reading.as_ref().ok().map(|(data, _)| data);
            let tier = row
                .and_then(|data| field(data, "tierLabel"))
                .map(str::to_owned);
            let today = row.and_then(|data| {
                let stamp = field(data, "updatedAt")?;
                let tokens = data.get("todayTotalTokens")?.as_u64()?;
                let id = field(data, "id").or(profile.usage_account.as_deref());
                seen.insert((file.as_ref()?.clone(), id.map(str::to_owned)))
                    .then(|| json!({"tokens":tokens,"stamp":stamp}))
            });
            let reset = profile.can_reset();
            let summary = summarize(profile.name, reading);
            let mut view = json!(summary);
            if let Some(values) = view.as_object_mut() {
                values.insert("limits".into(), json!(summary.limits));
                values.insert("tier".into(), json!(tier));
                values.insert("today".into(), json!(today));
                values.insert("canReset".into(), json!(reset));
                let icon = match profile.command.as_str() {
                    "omarchycode" | "boocode" | "p3code" | "tasto" | "pbraincode"
                        if profile.args.first().is_some_and(|a| a == "tool") =>
                    {
                        "chatgpt"
                    }
                    name if name.len() <= 32
                        && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-') =>
                    {
                        name
                    }
                    _ => "",
                };
                values.insert("icon".into(), json!(icon));
            }
            profiles.push(view);
        }
        Ok(json!({"profiles":profiles,"files":self.watched_files()?}))
    }
}
