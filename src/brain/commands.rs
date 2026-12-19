use super::{Brain, Result, Store, Value, check, invalid, json, string};

fn revision(input: &str) -> Result<u64> {
    input
        .parse()
        .ok()
        .filter(|r| *r > 0)
        .ok_or_else(|| invalid("Choose a positive revision"))
}

fn channel(value: &str) -> Result<()> {
    check(
        (1..=96).contains(&value.len())
            && value
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)),
        "Choose a 1 to 96 character channel using letters, digits, dots, underscores and hyphens",
    )
}

pub(super) fn bundle(data: &Value, scope: &str) -> Result<()> {
    channel(scope)?;
    check(
        data.as_object().is_some_and(|obj| obj.len() == 6)
            && data.get("version").and_then(Value::as_u64) == Some(1)
            && string(data, "channel")? == scope,
        "Wrong channel or unsupported bundle",
    )?;
    let digest = string(data, "digest")?;
    check(
        !digest.is_empty() && digest.len() <= 128 && digest.bytes().all(|b| b.is_ascii_hexdigit()),
        "Invalid record digest",
    )?;
    let kind = string(data, "kind")?;
    let content = string(data, "content")?;
    let name = string(data, "name")?;
    crate::validate_body(content)?;
    check(
        !name.is_empty() && name.len() <= 192 && !name.chars().any(char::is_control),
        "Invalid record name",
    )?;
    match kind {
        "action" => check(
            matches!(content, "lines" | "words" | "bytes") && name == format!("count-{content}"),
            "Unsupported shared action",
        ),
        "skill" | "fact" | "preference" => Ok(()),
        _ => Err(invalid("Unsupported shared record")),
    }
}

impl Brain {
    /// Parse local commands. Import takes its bundle separately from stdin.
    /// # Errors
    /// Rejects unknown steps, missing fields and invalid revision numbers.
    pub fn parse(op: &str, args: &[&str]) -> Result<Self> {
        let action = match (op, args) {
            ("observe", [kind, file]) => Self::Observe((*kind).into(), (*file).into()),
            ("run", [_, ..]) => Self::Run(args.join(" ")),
            ("explain", [_, ..]) => Self::Explain(args.join(" ")),
            ("actions", []) => Self::Actions,
            ("history", []) => Self::History,
            ("stats", []) => Self::Stats,
            ("undo", [n]) => Self::Undo(revision(n)?),
            ("verify", [n]) => Self::Verify(revision(n)?),
            ("optimize", [n]) => Self::Optimize(revision(n)?),
            ("feedback", [outcome]) => Self::Feedback((*outcome).into()),
            ("inspect", [n]) => Self::Inspect(revision(n)?),
            ("correct", [n]) => Self::Correct(revision(n)?),
            ("forget", [n]) => Self::Forget(revision(n)?),
            ("memory", query) => Self::Memory(query.join(" ")),
            ("skills", query) => Self::Skills(query.join(" ")),
            ("learn", [kind, name, content, previous @ ..]) if previous.len() <= 1 => Self::Learn(
                (*kind).into(),
                (*name).into(),
                (*content).into(),
                previous.first().map(|r| revision(r)).transpose()?,
            ),
            ("export", [name, n, scope]) => {
                Self::Export((*name).into(), revision(n)?, (*scope).into())
            }
            _ => {
                return Err(invalid(
                    "Invalid actionshellengine command. Run boocode help",
                ));
            }
        };
        Ok(action)
    }

    pub(super) fn fields(&self) -> Result<Value> {
        Ok(match self {
            Self::Memory(text) | Self::Skills(text) if !text.is_empty() => {
                crate::validate_body(text)?;
                json!({"text":text})
            }
            Self::Learn(kind, name, content, previous) => {
                check(
                    matches!(kind.as_str(), "skill" | "fact" | "preference"),
                    "Choose skill, fact or preference",
                )?;
                crate::validate_body(content)?;
                let mut body = json!({"kind":kind,"name":name,"content":content});
                if let Some(n) = previous {
                    body.as_object_mut()
                        .ok_or_else(|| invalid("Invalid record"))?
                        .insert("revision".into(), json!(n));
                }
                body
            }
            Self::Undo(n)
            | Self::Optimize(n)
            | Self::Verify(n)
            | Self::Inspect(n)
            | Self::Correct(n)
            | Self::Forget(n) => json!({"revision":n}),
            Self::Feedback(outcome) => {
                check(
                    matches!(outcome.as_str(), "cancelled" | "failure" | "unknown"),
                    "Choose cancelled, failure or unknown",
                )?;
                json!({"outcome":outcome})
            }
            Self::Export(name, n, scope) => {
                channel(scope)?;
                json!({"name":name,"revision":n,"channel":scope})
            }
            Self::Import(scope, record) => {
                bundle(record, scope)?;
                json!({"channel":scope,"bundle":record})
            }
            _ => json!({}),
        })
    }
}

const HELP: &str = "actionshellengine · Local project only\nUse /brain actions, history, stats, skills or memory.\n/brain observe lines a.txt shares the latest verified count.\n/brain run count lines in a.txt reads a project file without a model.\n/brain explain count lines in a.txt reviews the choice.\n/brain undo N reverts the learned record only.\nEnd each request with --consent. No automatic fallback.";

impl Store {
    /// Intercept local composer commands only. Never interpret messages received from a provider.
    #[must_use]
    pub fn brain_command(&self, thread: i64, prompt: &str) -> Option<String> {
        let mut words = prompt.split_whitespace();
        if words.next() != Some("/brain") {
            return None;
        }
        let args: Vec<_> = words.take(1025).collect();
        Some(match args.as_slice() {
            [] | ["help"] => HELP.to_owned(),
            [op, parts @ .., "--consent"]
                if parts.len() <= 1022
                    && matches!(
                        *op,
                        "observe"
                            | "run"
                            | "explain"
                            | "actions"
                            | "skills"
                            | "memory"
                            | "undo"
                            | "inspect"
                            | "stats"
                            | "history"
                    ) =>
            {
                let result = Brain::parse(op, parts).and_then(|action| {
                    let data = self.brain(thread, &action, true)?;
                    Ok(report(&action, &data))
                });
                result.unwrap_or_else(|e| {
                    format!("actionshellengine · {e}\nReview /brain history --consent. No provider fallback.")
                })
            }
            _ => {
                "actionshellengine · Check /brain help and add --consent. Nothing was sent.".into()
            }
        })
    }
}

fn report(action: &Brain, data: &Value) -> String {
    let field = |key| data.get(key).and_then(Value::as_str).unwrap_or_default();
    let name = field("action");
    let rev = data
        .get("revision")
        .and_then(Value::as_u64)
        .unwrap_or_default();
    let status = field("status");
    let result = match action {
        Brain::Run(prompt) => format!(
            "{prompt}\n{}\nReused {name} · revision {rev} · 0 model tokens",
            field("text")
        ),
        Brain::Observe(..) => format!(
            "Verified {name} · {status} · revision {rev}\nRevert the record with /brain undo {rev} --consent"
        ),
        Brain::Explain(_) => format!(
            "{name} · {status} · revision {rev}\n{}\nPermission needed to {}. No automatic fallback.",
            field("reason"),
            field("effect")
        ),
        Brain::History | Brain::Actions | Brain::Memory(_) | Brain::Skills(_) => {
            entries(action, data)
        }
        Brain::Stats => format!(
            "{} successful out of {} runs · {} µs",
            metric(data, "successful"),
            metric(data, "runs"),
            metric(data, "micros")
        ),
        Brain::Inspect(n) => format!(
            "{} · {status} · revision {n}\n{}",
            field("name"),
            evidence(data)
        ),
        Brain::Undo(n) => format!("Reverted record {n}. External effects are unchanged."),
        _ => data.to_string(),
    };
    let summary: String = result
        .chars()
        .filter(|c| !c.is_control() || *c == '\n')
        .take(4096)
        .collect();
    format!(
        "actionshellengine · {}\n{summary}\nReview with /brain history --consent",
        action.op()
    )
}

fn metric(data: &Value, key: &str) -> String {
    data.get(key)
        .and_then(Value::as_u64)
        .map_or_else(|| "unknown".into(), |v| v.to_string())
}

fn entries(action: &Brain, data: &Value) -> String {
    let Some(rows) = data.get(action.op()).and_then(Value::as_array) else {
        return "Record list unavailable".into();
    };
    if rows.is_empty() {
        return "No matching records in this project".into();
    }
    rows.iter()
        .take(32)
        .map(|row| {
            let field = |key| row.get(key).and_then(Value::as_str);
            let title = field("name")
                .or_else(|| field("action"))
                .unwrap_or("Record");
            let detail = field("content")
                .or_else(|| field("status"))
                .unwrap_or_default();
            format!("{} · {title} · {detail}", metric(row, "revision"))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn evidence(data: &Value) -> String {
    let body = data.get("body");
    if let Some(samples) = body
        .and_then(|b| b.get("samples"))
        .and_then(Value::as_array)
    {
        return format!(
            "{} verified file examples. Reuse requires consent to read one project file.",
            samples.len()
        );
    }
    body.and_then(|b| b.get("content"))
        .and_then(Value::as_str)
        .or_else(|| data.get("content").and_then(Value::as_str))
        .unwrap_or("Use the CLI to inspect the complete record.")
        .to_owned()
}

pub(super) fn measurement(previous: u64, data: &Value) -> Result<()> {
    let promoted = data
        .get("promoted")
        .and_then(Value::as_bool)
        .ok_or_else(|| invalid("Missing optimization decision"))?;
    let rev = data
        .get("revision")
        .and_then(Value::as_u64)
        .ok_or_else(|| invalid("Missing measured revision"))?;
    let metrics = data
        .get("measurement")
        .ok_or_else(|| invalid("Missing measurement"))?;
    check(
        !string(data, "name")?.is_empty()
            && if promoted {
                rev > previous
            } else {
                rev == previous
            },
        "Unexpected optimized revision",
    )?;
    check(
        [
            "paired_trials",
            "edge_cases",
            "reference_ns",
            "candidate_ns",
        ]
        .iter()
        .all(|key| {
            metrics
                .get(key)
                .and_then(Value::as_u64)
                .is_some_and(|n| n > 0)
        }),
        "Missing performance evidence",
    )
}
