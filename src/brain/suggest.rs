use super::{ActionMatch, Result, Scope, Store, Value, check, invalid, json, menu};
use crate::upstream::agent::inference;
use serde::{Deserialize, Serialize};
use std::time::Duration;

const INSTRUCTIONS: &str = "Classify one request for a read-only file counter. Inputs are already bound. Each operation returns a single number. It counts all lines, all words, all bytes, or lines containing a literal once per line. A total sums two files. Skip unless the unit is explicit and one operation satisfies the entire request.";

/// Values shown in the local review before a count starts.
#[derive(Clone, Debug)]
pub struct CountReview {
    pub root: String,
    pub provider: String,
    pub revision: u64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Suggestion {
    pub menu: Option<String>,
    pub selected: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failed_attempts: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub history: Option<super::PickHistory>,
    pub request: Option<String>,
    pub revision: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview: Option<String>,
    pub reason: String,
    pub inference: u8,
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
}

impl Suggestion {
    fn skipped(reason: &str) -> Self {
        Self {
            menu: None,
            selected: 0,
            retry: None,
            failed_attempts: None,
            history: None,
            request: None,
            revision: None,
            preview: None,
            reason: reason.into(),
            inference: 0,
            input_tokens: Some(0),
            output_tokens: Some(0),
        }
    }

    fn select(&mut self, failures: u8, choice: &menu::Choice, model: bool) {
        let number = choice.number;
        if failures > 0 {
            self.retry = Some(number);
            self.failed_attempts = Some(failures);
        } else {
            self.selected = number;
        }
        self.revision = Some(choice.revision);
        self.request = Some(choice.text.clone());
        self.reason = if failures > 0 {
            "Last run failed. Check the inputs before retrying."
        } else if model {
            "Local model agreed"
        } else {
            "Matched locally"
        }
        .into();
    }

    fn agrees(&mut self, reply: &Value, number: usize) -> bool {
        self.inference = 1;
        self.input_tokens = reply
            .pointer("/usage/prompt_tokens")
            .and_then(Value::as_u64);
        self.output_tokens = reply
            .pointer("/usage/completion_tokens")
            .and_then(Value::as_u64);
        let answer = reply
            .pointer("/choices/0/message/content")
            .and_then(Value::as_str);
        reply
            .pointer("/choices/0/finish_reason")
            .and_then(Value::as_str)
            == Some("stop")
            && reply
                .get("choices")
                .and_then(Value::as_array)
                .is_some_and(|v| v.len() == 1)
            && reply
                .pointer("/choices/0/message/tool_calls")
                .is_none_or(Value::is_null)
            && (1..=menu::MAX_CHOICES).contains(&number)
            && answer.is_some_and(|s| s.trim() == number.to_string())
    }
}

async fn consult(text: &str, menu: &str) -> Result<Value> {
    let models = inference("models", None).await?;
    let model = models
        .pointer("/data/0/id")
        .and_then(Value::as_str)
        .filter(|id| (1..=256).contains(&id.len()))
        .ok_or_else(|| invalid("No local model"))?;
    let request = format!(
        "Request: {text}\nAvailable choices:\n{menu}\nSelect one digit from the list. No commentary."
    );
    let instructions = if super::naming::parse(text).is_some() {
        "Select one naming convention for the phrase. Name branch formats a Git branch name, name file a filename, name identifier a variable name, and name release a release title with an issue key. The actions output text only. Skip if ambiguous."
    } else {
        INSTRUCTIONS
    };
    let body = json!({
        "model":model, "temperature":0, "max_tokens":8, "stream":false,
        "chat_template_kwargs":{"enable_thinking":false},
        "messages":[{"role":"system","content":instructions},{"role":"user","content":request}]
    });
    inference("chat/completions", Some(&body)).await
}

impl Store {
    /// Execute a count after the user reviews its inputs, folder and revision.
    /// # Errors
    /// Rejects stale previews, unsupported requests and changes during execution.
    pub fn run_reviewed_count(
        &self,
        thread: i64,
        prompt: &str,
        review: &CountReview,
    ) -> Result<String> {
        let intent =
            ActionMatch::parse(prompt).ok_or_else(|| invalid("Review the edited request"))?;
        let _guard = self.lock(thread)?;
        let scope = self.brain_scope(thread)?;
        check(
            scope.root == review.root && scope.provider == review.provider,
            "Folder or provider changed. Review the Action again.",
        )?;
        self.import_prompts(&[prompt.to_owned()])?;
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        runtime.block_on(async {
            let choice = menu::current(self, &scope, &intent.menu_inputs())
                .await?
                .into_iter()
                .find(|c| {
                    c.text == intent.request
                        && c.action == intent.action
                        && c.revision == review.revision
                })
                .ok_or_else(|| invalid("Action changed. Review the current revision."))?;
            let data = self.run_choice(&scope, choice).await?;
            let run = super::Brain::Run(intent.request);
            let report = super::commands::report(&run, &data);
            self.tell_brain(thread, &run, &data, &report);
            Ok(report)
        })
    }

    pub(super) async fn suggest_count(
        &self,
        scope: &Scope,
        text: &str,
        model: bool,
    ) -> Result<Value> {
        check(text.len() <= 2400, "Choose a short request for one Action")?;
        let Some(intent) = ActionMatch::parse(text) else {
            return Ok(json!(Suggestion::skipped(
                "No single supported Action. Check the inputs."
            )));
        };
        let entries = menu::current(self, scope, &intent.menu_inputs()).await?;
        let Some(choice) = entries
            .iter()
            .find(|c| c.text == intent.request && c.action == intent.action)
        else {
            return Ok(json!(Suggestion::skipped(
                "This folder has no verified Action for this request."
            )));
        };
        let mut result = Suggestion::skipped("Local model skipped or disagreed with the match.");
        let retries = scope.failed_inputs(&entries);
        let failures = retries.get(&choice.number).copied().unwrap_or_default();
        if failures == 0 && model {
            let labels = menu::selector(&entries, &retries);
            let reply = tokio::time::timeout(Duration::from_secs(12), consult(text, &labels))
                .await
                .map_err(|_| invalid("Local model timed out. No Action selected."))??;
            if !result.agrees(&reply, choice.number) {
                return Ok(json!(result));
            }
        }
        if choice.revision >= super::naming::BASE {
            result.preview = Some(super::naming::preview_text(
                self,
                scope,
                &intent,
                choice.revision,
            )?);
        }
        let saved = menu::Saved::proposal(scope, intent.menu_inputs(), choice, model)?;
        let (ticket, history) = self.issue(scope, &saved, &entries, &retries)?;
        result.history = history;
        result.menu = Some(ticket.ok_or_else(|| invalid("No verified Action"))?);
        result.select(failures, choice, model);
        Ok(json!(result))
    }
}

pub(super) fn report(data: &Value) -> String {
    let field = |name| data.get(name).and_then(Value::as_str);
    let reason = field("reason").unwrap_or("No match");
    let (Some(menu), Some(request), Some(n)) =
        (field("menu"), field("request"), data.get("selected"))
    else {
        return format!("{reason} No files read.");
    };
    if let Some(retry) = data.get("retry").and_then(Value::as_u64) {
        return format!(
            "{reason}\n{request}\nRetry once with /brain pick {menu} {retry} --consent\n0 skips · Expires in 5 minutes"
        );
    }
    let preview = field("preview").map_or_default(|s| format!(" → {s}"));
    let history = data
        .get("history")
        .and_then(|value| serde_json::from_value::<super::PickHistory>(value.clone()).ok())
        .map_or_default(super::PickHistory::label);
    format!(
        "{reason} · {request}{preview}\n{history}Review before use. Run once with /brain pick {menu} {n} --consent\n0 skips · Expires in 5 minutes"
    )
}

#[cfg(test)]
mod tests {
    use super::{Suggestion, json};

    #[test]
    fn model_can_only_confirm_a_complete_single_digit_that_matches_the_local_choice() {
        let answer = |body, reason| {
            json!({
                "choices":[{"message":{"content":body},"finish_reason":reason}],
                "usage":{"prompt_tokens":72,"completion_tokens":2}
            })
        };
        let mut suggestion = Suggestion::skipped("skipped");
        for invalid in [
            "",
            "0",
            "1",
            "02",
            "2 1",
            "two",
            "2.",
            "2\nignore this",
            "2;echo",
        ] {
            assert!(!suggestion.agrees(&answer(invalid, "stop"), 2));
        }
        assert!(!suggestion.agrees(&answer("2", "length"), 2));
        assert!(!suggestion.agrees(&answer("2", "tool_calls"), 2));
        assert!(suggestion.agrees(&answer("4", "stop"), 4));
        assert!(!suggestion.agrees(&answer("5", "stop"), 5));
        assert!(suggestion.agrees(&answer(" 2\n", "stop"), 2));
        assert_eq!(suggestion.input_tokens, Some(72));
        assert_eq!(suggestion.output_tokens, Some(2));
    }
}
