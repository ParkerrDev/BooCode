use anyhow::{Result, bail, ensure};
use serde::Serialize;
use serde_json::Value;

#[derive(Debug, Clone, Copy)]
pub struct Review {
    digest: [u8; 32],
    local: u8,
    remote: u8,
}

#[derive(Debug, Clone, thiserror::Error)]
#[error(
    "Both devices changed {0}. Review settings, then rerun sync with --prefer-local or --prefer-remote."
)]
pub struct Conflict(pub &'static str, Review, u8, String, String);

impl Conflict {
    #[must_use]
    pub fn values(&self) -> (&str, &str) {
        (&self.3, &self.4)
    }

    #[must_use]
    pub fn choose(&self, local: bool) -> Resolve {
        let mut next = self.1;
        if local {
            next.local |= self.2;
        } else {
            next.remote |= self.2;
        }
        Resolve::Reviewed(next)
    }
}

#[derive(Clone, Copy)]
pub enum Resolve {
    Stop,
    Local,
    Remote,
    Reviewed(Review),
}

impl Resolve {
    pub(super) fn for_pair(self, values: impl Serialize) -> Result<Self> {
        if matches!(self, Self::Local | Self::Remote) {
            return Ok(self);
        }
        let digest = *blake3::hash(&serde_json::to_vec(&values)?).as_bytes();
        if let Self::Reviewed(review) = self {
            ensure!(
                review.digest == digest,
                "Settings changed during review. Sync again to see both computers’ latest choices."
            );
            return Ok(self);
        }
        Ok(Self::Reviewed(Review {
            digest,
            local: 0,
            remote: 0,
        }))
    }

    pub(in crate::sync) fn field<T: Clone + Eq + Serialize>(
        self,
        name: &'static str,
        base: &T,
        local: &T,
        remote: &T,
    ) -> Result<T> {
        if local == remote || remote == base {
            return Ok(local.clone());
        }
        if local == base {
            return Ok(remote.clone());
        }
        match self {
            Self::Local => Ok(local.clone()),
            Self::Remote => Ok(remote.clone()),
            Self::Stop => bail!("Review both sets of preferences first."),
            Self::Reviewed(review) => {
                // Binary options cannot have two distinct changes from one baseline.
                let bit = match name {
                    "theme" => 1,
                    "provider" => 2,
                    "model order" => 4,
                    "model presets" => 8,
                    _ => bail!("Unknown settings conflict"),
                };
                if review.local & bit != 0 {
                    return Ok(local.clone());
                }
                if review.remote & bit != 0 {
                    return Ok(remote.clone());
                }
                bail!(Conflict(
                    name,
                    review,
                    bit,
                    describe(local)?,
                    describe(remote)?
                ))
            }
        }
    }
}

fn item(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Array(parts) => parts
            .iter()
            .take(2)
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(" / "),
        Value::Object(fields) => ["provider", "model", "effort"]
            .into_iter()
            .filter_map(|key| fields.get(key)?.as_str())
            .collect::<Vec<_>>()
            .join(" / "),
        _ => "Default".into(),
    }
}

fn describe(value: &impl Serialize) -> Result<String> {
    let data = serde_json::to_value(value)?;
    match data {
        Value::Array(rows) if !rows.is_empty() => Ok(rows
            .iter()
            .take(256)
            .enumerate()
            .map(|(i, v)| format!("{}. {}", i.saturating_add(1), item(v)))
            .collect::<Vec<_>>()
            .join("\n")),
        value => Ok(item(&value)),
    }
}
