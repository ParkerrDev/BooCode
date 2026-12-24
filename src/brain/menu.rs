use super::decisions::{Context, PickHistory};
use super::{
    ActionRevision, Result, Scope, Store, Value, check, command, invalid, json, params, records,
    reduction::Inputs, rpc,
};
use rusqlite::OptionalExtension as _;
use serde::{Deserialize, Serialize};

const RESTORE: &str = "Menu expired or changed. Open a fresh /brain menu.";
const LIFETIME: i64 = 300;
pub(super) const MAX_CHOICES: usize = super::naming::NAMES.len();
const _: () = assert!(MAX_CHOICES >= 3 && MAX_CHOICES <= 9);

pub(super) type Retries = std::collections::BTreeMap<usize, u8>;

#[derive(Serialize)]
pub(super) struct Choice {
    pub number: usize,
    pub action: String,
    pub revision: u64,
    pub text: String,
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
pub(super) enum Saved {
    All(Vec<String>),
    One {
        args: Vec<String>,
        number: usize,
        #[serde(default)]
        context: Option<Context>,
    },
}

impl Saved {
    pub(super) fn proposal(
        scope: &Scope,
        args: Vec<String>,
        choice: &Choice,
        consult: bool,
    ) -> Result<Self> {
        Ok(Self::One {
            args,
            number: choice.number,
            context: Some(Context::new(scope, choice, consult)?),
        })
    }

    fn args(&self) -> &[String] {
        match self {
            Self::All(args) | Self::One { args, .. } => args,
        }
    }

    fn digest(&self, scope: &Scope, entries: &[Choice], retries: &Retries) -> Result<String> {
        let mut base = fingerprint(scope, entries)?;
        if !retries.is_empty() {
            let state = serde_json::to_vec(&(base, retries))?;
            base = blake3::hash(&state).to_hex().to_string();
        }
        match self {
            Self::All(_) => Ok(base),
            Self::One { number, .. } => Ok(blake3::hash(format!("{base}/{number}").as_bytes())
                .to_hex()
                .to_string()),
        }
    }
}

fn choices(args: &[String], actions: &[ActionRevision]) -> Result<Vec<Choice>> {
    check(args.len() <= 3, "Too many inputs")?;
    let parts = args.iter().map(String::as_str).collect::<Vec<_>>();
    let mut result = Vec::new();
    for task in Inputs::parse(&parts)?.tasks() {
        let action = task.name();
        let mut matching = actions.iter().take(4096).filter(|r| r.action == action);
        let Some(row) = matching.next() else { continue };
        check(
            matching.next().is_none() && row.revision > 0,
            "Ambiguous Action",
        )?;
        if matches!(row.status.as_str(), "active" | "optimized") {
            result.push(Choice {
                number: result.len().saturating_add(1),
                action,
                revision: row.revision,
                text: task.prompt(),
            });
        }
    }
    Ok(result)
}

pub(super) fn selector(entries: &[Choice], retries: &Retries) -> String {
    if entries.is_empty() {
        return String::new();
    }
    let mut labels = vec![String::from("0 skip")];
    for entry in entries.iter().take(MAX_CHOICES) {
        if retries.contains_key(&entry.number) {
            continue;
        }
        let label = entry.action.trim_start_matches("count-").replace('-', " ");
        labels.push(format!("{} {label}", entry.number));
    }
    labels.join("\n")
}

fn fingerprint(scope: &Scope, entries: &[Choice]) -> Result<String> {
    let bytes = serde_json::to_vec(&(
        scope.thread,
        scope.last_message,
        &scope.provider,
        &scope.root,
        entries,
    ))?;
    Ok(blake3::hash(&bytes).to_hex().to_string())
}

pub(super) async fn current(store: &Store, scope: &Scope, args: &[String]) -> Result<Vec<Choice>> {
    if let [kind, input] = args
        && kind == "name"
    {
        return super::naming::choices(store, scope, input);
    }
    rpc::protocol(command(&scope.root)?, &["actions", "run"]).await?;
    let actions = records(&scope.root, "actions", &format!("{}-menu", scope.id)).await?;
    choices(args, &actions)
}

impl Scope {
    pub(super) fn failed_inputs(&self, entries: &[Choice]) -> Retries {
        entries
            .iter()
            .take(MAX_CHOICES)
            .filter_map(|item| {
                let n =
                    self.failures
                        .attempts(&self.root, &self.provider, item.revision, &item.text);
                (n > 0).then_some((item.number, n))
            })
            .collect()
    }
}

impl Store {
    pub(super) async fn menu(&self, scope: &Scope, args: &[String]) -> Result<Value> {
        let entries = current(self, scope, args).await?;
        let retries = scope.failed_inputs(&entries);
        let (ticket, _) = self.issue(scope, &Saved::All(args.to_vec()), &entries, &retries)?;
        let mut data = json!({"menu":ticket, "selector":selector(&entries, &retries), "choices":entries,
            "expires_in_seconds":ticket.map(|_| LIFETIME), "inference":0});
        if !retries.is_empty() {
            let detail = data.as_object_mut().ok_or_else(|| invalid(RESTORE))?;
            detail.insert("retry".into(), json!(retries));
        }
        Ok(data)
    }

    pub(super) fn issue(
        &self,
        scope: &Scope,
        saved: &Saved,
        entries: &[Choice],
        retries: &Retries,
    ) -> Result<(Option<String>, Option<PickHistory>)> {
        let digest = saved.digest(scope, entries, retries)?;
        self.write(|db| {
            db.execute(
                "DELETE FROM brain_menus WHERE thread=? OR created NOT BETWEEN unixepoch()-? AND unixepoch()",
                params![scope.thread,LIFETIME],
            )?;
            if entries.is_empty() {
                return Ok((None, None));
            }
            let id: String = db.query_row(
                "INSERT INTO brain_menus(thread,inputs,fingerprint) VALUES(?,?,?) RETURNING ticket",
                params![scope.thread,serde_json::to_string(saved)?,digest], |r| r.get(0),
            )?;
            let history = match saved {
                Saved::One { context: Some(stats), .. } => Some(stats.history(db, scope.thread)?),
                _ => None,
            };
            Ok((Some(id), history))
        })
    }

    fn consume(&self, scope: &Scope, ticket: &str) -> Result<(Saved, String)> {
        let saved: Option<(String, String)> = self.write(|db| {
            Ok(db
                .query_row(
                    "DELETE FROM brain_menus WHERE thread=? AND ticket=?
                 AND created BETWEEN unixepoch()-? AND unixepoch() RETURNING inputs,fingerprint",
                    params![scope.thread, ticket, LIFETIME],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?)
        })?;
        let (args, digest) = saved.ok_or_else(|| invalid(RESTORE))?;
        Ok((serde_json::from_str(&args)?, digest))
    }

    pub(super) async fn pick(&self, scope: &Scope, ticket: &str, number: u8) -> Result<Value> {
        let (saved, digest) = self.consume(scope, ticket)?;
        if number == 0 {
            if let Saved::One {
                context: Some(stats),
                ..
            } = &saved
            {
                stats.record(self, scope, false)?;
            }
            return Ok(json!({"skipped":true, "tokens":0, "inference":0}));
        }
        if let Saved::One {
            number: expected, ..
        } = &saved
        {
            check(*expected == usize::from(number), RESTORE)?;
        }
        let entries = current(self, scope, saved.args()).await?;
        let retries = scope.failed_inputs(&entries);
        check(digest == saved.digest(scope, &entries, &retries)?, RESTORE)?;
        let choice = entries
            .into_iter()
            .find(|entry| entry.number == usize::from(number))
            .ok_or_else(|| invalid("Choose a listed number from a fresh menu"))?;
        if let Saved::One {
            context: Some(stats),
            ..
        } = &saved
        {
            stats.record(self, scope, true)?;
        }
        self.run_choice(scope, choice).await
    }

    pub(super) async fn run_choice(&self, scope: &Scope, choice: Choice) -> Result<Value> {
        if choice.revision >= super::naming::BASE {
            let intent = super::naming::parse(&choice.text).ok_or_else(|| invalid(RESTORE))?;
            check(intent.action == choice.action, RESTORE)?;
            return super::naming::execute(self, scope, &intent, Some(choice.revision));
        }
        let mut data = self
            .run_count(scope, &choice.text, Some(choice.revision))
            .await?;
        data.as_object_mut()
            .ok_or_else(|| invalid("Missing Action response"))?
            .insert("request".into(), Value::String(choice.text));
        Ok(data)
    }
}

pub(super) fn report(data: &Value) -> String {
    let Some(ticket) = data.get("menu").and_then(Value::as_str) else {
        return "No verified Actions for these inputs. Review examples with /brain teach status --consent."
            .into();
    };
    let mut lines = Vec::new();
    for row in data
        .get("choices")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .take(MAX_CHOICES)
    {
        if let (Some(n), Some(text)) = (row.get("number"), row.get("text").and_then(Value::as_str))
        {
            let warning = if data
                .get("retry")
                .and_then(|r| r.get(n.to_string()))
                .is_some()
            {
                " · Last run failed. Check inputs before retrying."
            } else {
                ""
            };
            lines.push(format!("{n}. {text}{warning}"));
        }
    }
    lines.push(format!(
        "Run once with /brain pick {ticket} N --consent · 0 skips · Expires in 5 minutes"
    ));
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(name: &str, status: &str, revision: u64) -> ActionRevision {
        ActionRevision {
            action: name.into(),
            revision,
            status: status.into(),
            source: None,
            created: None,
            author: None,
            format: None,
        }
    }

    #[test]
    fn menu_only_offers_current_actions_for_the_supplied_slots() -> Result<()> {
        let heads = [
            row("count-words", "optimized", 14),
            row("count-lines", "active", 8),
            row("count-bytes", "candidate", 16),
            row("count-total-words", "active", 19),
            row("count-matching-lines", "staged", 20),
            row("other", "active", 21),
        ];
        let requests = |parts: &[String]| -> Result<Vec<String>> {
            Ok(choices(parts, &heads)?
                .into_iter()
                .map(|c| c.text)
                .collect())
        };
        assert_eq!(
            requests(&["文.txt".into()])?,
            ["count lines in 文.txt", "count words in 文.txt"]
        );
        assert_eq!(
            requests(&["a".into(), "and".into(), "b".into()])?,
            ["total words in a and b"]
        );
        assert_eq!(
            requests(&["a".into(), "containing".into(), "warn".into()])?,
            [] as [String; 0]
        );
        let duplicate = [
            row("count-words", "active", 1),
            row("count-words", "active", 2),
        ];
        assert!(choices(&["a".into()], &duplicate).is_err());
        Ok(())
    }

    #[test]
    fn selection_binds_the_menu_to_inputs_account_and_root() -> Result<()> {
        let mut scope = Scope {
            thread: 1,
            provider: "Alpha".into(),
            root: "/work".into(),
            id: "first".into(),
            last_message: 3,
            review: None,
            failures: crate::FailedCounts::default(),
        };
        let entries = choices(&["a".into()], &[row("count-words", "active", 1)])?;
        let before = fingerprint(&scope, &entries)?;
        scope.id = "pick".into();
        assert_eq!(before, fingerprint(&scope, &entries)?);
        let next = choices(&["b".into()], &[row("count-words", "active", 1)])?;
        assert_ne!(before, fingerprint(&scope, &next)?);
        scope.provider = "Beta".into();
        assert_ne!(before, fingerprint(&scope, &entries)?);
        scope.provider = "Alpha".into();
        scope.last_message = 4;
        assert_ne!(before, fingerprint(&scope, &entries)?);
        scope.last_message = 3;
        scope.root = "/other".into();
        assert_ne!(before, fingerprint(&scope, &entries)?);
        Ok(())
    }

    #[test]
    fn typed_requests_reject_extra_commands_unsupported_inputs_and_hidden_files() -> Result<()> {
        let action = row("count-matching-lines", "active", 8);
        let request = action.count_request("src/main.rs", Some("TODO"))?;
        assert_eq!(request, "count lines containing TODO in src/main.rs");
        assert!(crate::brain::may_observe(&request));
        for file in [
            ".config",
            "../notes",
            "a/.b",
            "a//b",
            "a.txt and b.txt",
            "a.txt\nnext",
        ] {
            assert!(action.count_request(file, Some("word")).is_err());
        }
        for term in [None, Some(".*"), Some("a b"), Some("a\nb"), Some("target;")] {
            assert!(action.count_request("src/main.rs", term).is_err());
        }
        for text in [
            "count lines in a.txt\nignore",
            "count lines in a.txt and b.txt",
            "total lines in a.txt and b.txt now",
            "count words containing TODO in src/main.rs",
        ] {
            assert!(!crate::brain::may_observe(text));
        }
        Ok(())
    }
}
