use crate::{Profile, Result, check, rpc};
use serde::Deserialize;
use std::{collections::BTreeSet, time::Duration};
use tokio::process::Command;

pub struct OpenCodeModel {
    pub id: String,
    pub label: String,
    pub context: Option<u64>,
    pub variants: Vec<String>,
}

#[derive(Deserialize)]
struct Listing {
    data: Vec<serde_json::Value>,
}

// Read only display fields. Settings and request bodies belong to OpenCode.
#[derive(Deserialize)]
struct Details {
    #[serde(rename = "providerID")]
    provider: String,
    id: String,
    name: Option<String>,
    limit: Option<Limit>,
    #[serde(default)]
    variants: Vec<serde_json::Value>,
}

#[derive(Deserialize)]
struct Limit {
    context: Option<u64>,
}

fn command(profile: &Profile, args: &[&str]) -> Result<Command> {
    let mut cmd = Command::new("opencode");
    crate::provider::configure_home(&mut cmd, profile)?;
    cmd.current_dir("/").args(args).env("NO_COLOR", "1");
    Ok(cmd)
}

impl Profile {
    /// List the models offered by this installation without running a turn.
    /// # Errors
    /// Rejects other commands, timeouts and output larger than one MiB.
    pub fn opencode_models(&self) -> Result<Vec<OpenCodeModel>> {
        check(
            self.command == "opencode",
            "Expected a local OpenCode profile",
        )?;
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let out = runtime.block_on(rpc::exchange(command(self, &["models"])?, None))?;
        let mut models = self.available_models(&out);
        if !models.is_empty() {
            runtime.block_on(details(self, &mut models));
        }
        Ok(models)
    }

    /// List model IDs and display names for clients without variant controls.
    /// # Errors
    /// Returns the same errors as `opencode_models`.
    pub fn opencode_catalog(&self) -> Result<Vec<(String, String)>> {
        Ok(self
            .opencode_models()?
            .into_iter()
            .map(|m| (m.id, m.label))
            .collect())
    }

    fn available_models(&self, out: &str) -> Vec<OpenCodeModel> {
        let mut seen = BTreeSet::new();
        out.lines()
            .take(8192)
            .map(str::trim)
            .filter(|id| !id.contains('#') && self.accepts_model(id) && seen.insert(*id))
            .take(256)
            .map(|id| OpenCodeModel {
                label: crate::names::model_name(id),
                id: id.to_owned(),
                context: None,
                variants: Vec::new(),
            })
            .collect()
    }
}

// A cold service may return an empty catalog before its first refresh.
// Older installations can still use the plain list.
async fn details(profile: &Profile, models: &mut [OpenCodeModel]) {
    for delay in [0, 300, 700] {
        if delay > 0 {
            tokio::time::sleep(Duration::from_millis(delay)).await;
        }
        let Ok(cmd) = command(profile, &["api", "model.list"]) else {
            return;
        };
        let Ok(out) = rpc::bounded(cmd, None, Duration::from_secs(4)).await else {
            return;
        };
        let Ok(listing) = serde_json::from_str::<Listing>(&out) else {
            return;
        };
        if !listing.data.is_empty() {
            enrich(models, listing);
            return;
        }
    }
}

fn enrich(models: &mut [OpenCodeModel], listing: Listing) {
    for row in listing.data.into_iter().take(2048) {
        let Ok(info) = serde_json::from_value::<Details>(row) else {
            continue;
        };
        let Some(model) = models
            .iter_mut()
            .find(|m| m.id.split_once('/') == Some((info.provider.as_str(), info.id.as_str())))
        else {
            continue;
        };
        if let Some(name) = info.name {
            let clean: String = name.chars().filter(|c| !c.is_control()).take(96).collect();
            if !clean.trim().is_empty() {
                clean.trim().clone_into(&mut model.label);
            }
        }
        model.context = info.limit.and_then(|v| v.context).filter(|n| *n > 0);
        model.variants = variants(&model.id, &info.variants);
    }
}

fn variants(id: &str, offered: &[serde_json::Value]) -> Vec<String> {
    let mut seen = BTreeSet::new();
    offered
        .iter()
        .take(256)
        .filter_map(|v| v.get("id")?.as_str())
        .filter(|name| {
            !name.contains(['#', '/'])
                && crate::model::valid_model_id(name)
                && crate::model::valid_model_id(&format!("{id}#{name}"))
                && seen.insert(*name)
        })
        .take(32)
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_visible_qualified_models_receive_metadata() -> anyhow::Result<()> {
        let profile = Profile {
            name: "Local".into(),
            command: "opencode".into(),
            args: Vec::new(),
            home: None,
            usage_file: None,
            usage_account: None,
        };
        let mut models = profile.available_models("a/neon\nb/neon\na/neon\n--bad\nc/neon#\n");
        let meta = json!({"data":[
            {"providerID":"a","id":"neon","name":"  Label\n", "limit":{"context":12345},
            "variants":[{"id":"Deep"}, {"id":"Deep"}, {"id":"fast-mode","body":{"field":"ignore"}},
                        {"id":"a#b"},{"id":"a/b"},{"id":""},{"id":"bad name"},null]},
            {"providerID":"b","id":"neon","limit":{"context":0},"variants":[{"id":"quick"}]},
            {"providerID":"c","id":"neon","variants":[{"id":"hidden"}]},
            {"id":"missing","variants":true}, null
        ]});
        enrich(&mut models, serde_json::from_value(meta)?);
        let [a, b] = models.as_slice() else {
            anyhow::bail!("Wrong visible models")
        };
        assert_eq!(
            (&*a.id, &*a.label, a.context),
            ("a/neon", "Label", Some(12345))
        );
        assert_eq!(a.variants, ["Deep", "fast-mode"]);
        assert_eq!(b.variants, ["quick"]);
        assert_eq!(b.context, None);
        Ok(())
    }

    #[test]
    fn native_options_fit_the_model_argument() {
        let list: Vec<_> = (0..80).map(|i| json!({"id":format!("v{i}")})).collect();
        assert_eq!(variants("p/m", &list).len(), 32);
        assert_eq!(
            variants(&format!("p/{}", "x".repeat(189)), &list),
            Vec::<String>::new()
        );
    }
}
