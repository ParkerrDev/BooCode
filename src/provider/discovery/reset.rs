use super::{Client, Duration, invalid, string, timeout};
use crate::{Profile, Result, Store, check};
use serde_json::{Value, json};
use std::time::{SystemTime, UNIX_EPOCH};

impl Store {
    /// Check a live Codex credit, or redeem the exact credit just reviewed.
    /// # Errors
    /// Rejects unbound accounts, expired confirmations and unavailable providers.
    pub fn reset_credit(&self, name: &str, confirmation: Option<&str>) -> Result<Value> {
        let profile = self.linked_codex(name)?;
        check(
            profile.can_reset(),
            "Use a direct Codex profile to reset usage",
        )?;
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        runtime.block_on(async {
            timeout(Duration::from_secs(25), async {
                let mut client = Client::start(&profile).await?;
                let result = client.reset(&profile, confirmation).await;
                client.close().await;
                result
            })
            .await
            .map_err(|_| invalid("Could not confirm reset status. Check usage before retrying."))?
        })
    }
}

fn eligible(item: &Value, now: u64) -> bool {
    matches!(
        item.get("status").and_then(Value::as_str),
        Some("available")
    ) && matches!(
        item.get("resetType").and_then(Value::as_str),
        Some("codexRateLimits")
    ) && item
        .get("id")
        .and_then(Value::as_str)
        .is_some_and(|s| !s.is_empty() && s.len() <= 512)
        && item
            .get("expiresAt")
            .is_none_or(|x| x.is_null() || x.as_u64().is_some_and(|v| v > now))
}

fn account_label(account: &Value) -> Result<String> {
    check(
        string(account, "type")? == "chatgpt",
        "Sign in with ChatGPT first",
    )?;
    let email = string(account, "email")?;
    check(
        email.contains('@') && email.len() <= 160 && !email.chars().any(char::is_control),
        "Invalid account",
    )?;
    let workspace = account
        .get("workspaceName")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty() && s.len() <= 96 && !s.chars().any(char::is_control));
    Ok(workspace.map_or_else(|| email.into(), |w| format!("{email} · {w}")))
}

impl Client {
    async fn reset(&mut self, p: &Profile, confirmation: Option<&str>) -> Result<Value> {
        let identity = self
            .request(2, "account/read", json!({"refreshToken":false}))
            .await?;
        let account = identity
            .get("account")
            .ok_or_else(|| invalid("Missing account"))?;
        let label = account_label(account)?;
        let limits = self
            .request(3, "account/rateLimits/read", json!({}))
            .await?;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| invalid("Check system time"))?
            .as_secs();
        let Some(summary) = limits
            .get("rateLimitResetCredits")
            .filter(|s| s.is_object())
        else {
            return Ok(json!({"outcome":"unavailable"}));
        };
        let count = summary
            .get("availableCount")
            .and_then(Value::as_u64)
            .ok_or_else(|| invalid("Missing reset count"))?;
        if count == 0 {
            return Ok(json!({"outcome":"noCredit"}));
        }
        let credit = next_credit(summary, now)?;
        let id = string(credit, "id")?;
        let key = blake3::hash(json!(["tasto-codex-reset", id]).to_string().as_bytes()).to_hex();
        let offer_data = json!([account, count, credit]);
        let (review, stamp) = offer(p, &offer_data, confirmation, now);
        let Some(proof) = confirmation else {
            return Ok(
                json!({"outcome":"review","review":review,"account":label,"available":count,"expires":credit.get("expiresAt")}),
            );
        };
        check(
            proof == review && now >= stamp && now.saturating_sub(stamp) <= 120,
            "Reset offer changed. Review again.",
        )?;
        self.consume(id, key.as_str()).await
    }

    async fn consume(&mut self, id: &str, key: &str) -> Result<Value> {
        let response = self
            .request(
                4,
                "account/rateLimitResetCredit/consume",
                json!({"creditId":id,"idempotencyKey":key}),
            )
            .await?;
        let outcome = string(&response, "outcome")?;
        check(
            matches!(
                outcome,
                "reset" | "alreadyRedeemed" | "noCredit" | "nothingToReset"
            ),
            "Check reset status in Codex",
        )?;
        Ok(json!({"outcome":outcome}))
    }
}

fn next_credit(summary: &Value, now: u64) -> Result<&Value> {
    summary
        .get("credits")
        .and_then(Value::as_array)
        .and_then(|rows| {
            rows.iter()
                .take(128)
                .filter(|c| eligible(c, now))
                .min_by_key(|c| {
                    c.get("expiresAt")
                        .and_then(Value::as_u64)
                        .unwrap_or(u64::MAX)
                })
        })
        .ok_or_else(|| invalid("No individually verifiable reset credit"))
}
fn offer(p: &Profile, offer_data: &Value, confirmation: Option<&str>, now: u64) -> (String, u64) {
    let stamp = confirmation
        .and_then(|s| s.split_once('.'))
        .and_then(|(v, _)| v.parse::<u64>().ok())
        .unwrap_or(now);
    let hash = blake3::hash(
        json!([stamp, p.name, p.home, offer_data])
            .to_string()
            .as_bytes(),
    );
    let review = format!("{stamp}.{}", hash.to_hex());

    (review, stamp)
}
