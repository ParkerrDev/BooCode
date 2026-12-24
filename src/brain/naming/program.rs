mod release;
mod ticket;

use super::{ActionMatch, Result, check, invalid};
use serde::{Deserialize, Serialize};

const STYLES: [Case; 4] = [Case::Lower, Case::Upper, Case::Title, Case::Camel];
const SEPARATORS: [&str; 4] = ["-", "_", ".", ""];
const MAX_PHRASE: usize = 192;
const MAX_RULES: usize = 96;

pub(in crate::brain) const NAMES: [&str; 4] = [
    "name-branch",
    "name-file",
    "name-identifier",
    "name-release",
];

fn kind(label: &str) -> Option<&'static str> {
    let normalized = label.trim().to_ascii_lowercase();
    let phrase = normalized.strip_prefix("please ").unwrap_or(&normalized);
    let mut words = phrase.split_whitespace().take(12).collect::<Vec<_>>();
    if words.last() == Some(&"for") {
        words.pop();
    }
    let base = match words.as_slice() {
        [
            "make" | "suggest" | "give" | "generate" | "write",
            "me",
            "a" | "an",
            rest @ ..,
        ]
        | [
            "make" | "suggest" | "generate" | "write",
            "a" | "an",
            rest @ ..,
        ] => rest,
        _ => words.as_slice(),
    };
    if words.first() == Some(&"write") && base != ["release", "title"] {
        return None;
    }
    match base {
        ["branch"] | ["branch", "name"] | ["git", "branch", "name"] => Some("name-branch"),
        ["filename"] | ["file", "name"] => Some("name-file"),
        ["identifier"] | ["variable", "name"] => Some("name-identifier"),
        ["release", "title"] => Some("name-release"),
        _ => None,
    }
}

fn valid_input(s: &str) -> bool {
    (1..=MAX_PHRASE).contains(&s.len())
        && s.trim() == s
        && s.chars().all(|c| c.is_alphanumeric() || " ._-".contains(c))
        && s.chars().any(char::is_alphabetic)
        && (1..=24).contains(&words(s).count())
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split([' ', '.', '_', '-']).filter(|w| !w.is_empty())
}

pub(in crate::brain) fn request(name: &str, phrase: &str) -> Result<String> {
    check(
        valid_input(phrase),
        "Use up to 24 words with letters, numbers, spaces, dots, underscores or hyphens",
    )?;
    let label = match name {
        "name-branch" => "branch name",
        "name-file" => "filename",
        "name-identifier" => "identifier",
        "name-release" => {
            check(
                release::parts(phrase).is_some(),
                "Use one issue key followed by the title",
            )?;
            "release title"
        }
        _ => return Err(invalid("Unknown name format")),
    };
    Ok(format!("{label} for `{phrase}`"))
}

pub(in crate::brain) fn parse(text: &str) -> Option<ActionMatch> {
    if text.len() > 320 || text.chars().any(char::is_control) {
        return None;
    }
    let text = text.trim();
    let quoted = text.contains('`');
    let (label, phrase) = if let Some((head, tail)) = text.split_once('`') {
        let tail = tail.strip_suffix(['?', '.', '!']).unwrap_or(tail);
        (head, tail.strip_suffix('`')?)
    } else if let Some((head, body)) = text.split_once(':') {
        (head, body.trim())
    } else {
        let (head, body) = text.split_at_checked(text.to_ascii_lowercase().find(" for ")?)?;
        if kind(head)? != "name-release" {
            return None;
        }
        (head, body.get(5..)?.trim())
    };
    let name = kind(label)?;
    if name == "name-release" && !quoted && release::chained(phrase) {
        return None;
    }
    let request = request(name, phrase).ok()?;
    Some(ActionMatch {
        action: name.into(),
        request,
        inputs: vec![phrase.into()],
    })
}

pub(super) struct Request<'a> {
    name: &'a str,
    input: &'a str,
}

impl<'a> Request<'a> {
    pub(super) fn candidate(name: &'a str, input: &'a str) -> Option<(Self, String)> {
        let canonical = request(name, input).ok()?;
        Some((Self { name, input }, canonical))
    }

    pub(super) fn from_intent(intent: &'a ActionMatch) -> Result<Self> {
        let [input] = intent.inputs.as_slice() else {
            return Err(invalid("Choose one phrase"));
        };
        check(
            request(&intent.action, input)? == intent.request,
            "Review the name again",
        )?;
        Ok(Self {
            name: &intent.action,
            input,
        })
    }

    fn valid_output(&self, text: &str) -> bool {
        if !(1..=256).contains(&text.len())
            || text.starts_with(['.', '-', '/'])
            || text.ends_with(['.', '/'])
            || text.contains("..")
        {
            return false;
        }
        match self.name {
            "name-release" => release::parts(self.input).is_some(),
            "name-identifier" => {
                text.chars()
                    .next()
                    .is_some_and(|c| c == '_' || c.is_alphabetic())
                    && text.chars().all(|c| c == '_' || c.is_alphanumeric())
            }
            "name-file" => text
                .chars()
                .all(|c| c.is_alphanumeric() || "-._".contains(c)),
            "name-branch" => text.split('/').all(|part| {
                !part.is_empty()
                    && !part.starts_with('.')
                    && !std::path::Path::new(part)
                        .extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("lock"))
                    && part
                        .chars()
                        .all(|c| c.is_alphanumeric() || "-._".contains(c))
            }),
            _ => false,
        }
    }
}

fn fingerprint(phrase: &str) -> String {
    let value = words(phrase)
        .map(str::to_lowercase)
        .collect::<Vec<_>>()
        .join(" ");
    blake3::hash(value.as_bytes()).to_hex().to_string()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Case {
    Lower,
    Upper,
    Title,
    Camel,
}

impl Case {
    fn format(self, index: usize, word: &str) -> String {
        match self {
            Self::Upper => word.to_uppercase(),
            Self::Lower => word.to_lowercase(),
            Self::Camel if index == 0 => word.to_lowercase(),
            Self::Title | Self::Camel => {
                let mut chars = word.chars();
                let first = chars
                    .next()
                    .map(char::to_uppercase)
                    .into_iter()
                    .flatten()
                    .collect::<String>();
                first + &chars.as_str().to_lowercase()
            }
        }
    }

    fn stem(self, phrase: &str, join: &str) -> String {
        words(phrase)
            .enumerate()
            .map(|(i, w)| self.format(i, w))
            .collect::<Vec<_>>()
            .join(join)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(untagged)]
enum Rule {
    Release(release::Title),
    Issue(ticket::TicketRule),
    Plain(Template),
}

impl Rule {
    fn apply(&self, sample: &Request<'_>) -> Option<String> {
        match self {
            Self::Release(rule) => rule.apply(sample),
            Self::Issue(rule) => rule.apply(sample),
            Self::Plain(rule) => Some(rule.apply(sample)),
        }
    }

    fn description(&self) -> String {
        match self {
            Self::Release(rule) => rule.description(),
            Self::Issue(rule) => rule.description(),
            Self::Plain(rule) => rule.description(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
struct Template {
    prefix: String,
    case: Case,
    join: String,
    suffix: String,
}

impl Template {
    fn apply(&self, sample: &Request<'_>) -> String {
        format!(
            "{}{}{}",
            self.prefix,
            self.case.stem(sample.input, &self.join),
            self.suffix
        )
    }

    fn description(&self) -> String {
        let stem = self.case.stem("new project", &self.join);
        format!("New project → {}{stem}{}", self.prefix, self.suffix)
    }
}

// Infer both affixes from each possible placement of the transformed input.
// Keep all matching programs until later examples eliminate the alternatives.
fn infer(sample: &Request<'_>, answer: &str) -> Result<Vec<Rule>> {
    if sample.name == "name-release" {
        return Ok(release::infer(sample, answer));
    }
    let mut rules = ticket::infer(sample, answer);
    if !rules.is_empty() {
        check(rules.len() <= MAX_RULES, "Use a more distinctive example")?;
        return Ok(rules);
    }
    for case in STYLES {
        for join in SEPARATORS {
            if (!join.is_empty() && case == Case::Camel)
                || (sample.name == "name-identifier" && matches!(join, "." | "-"))
            {
                continue;
            }
            let stem = case.stem(sample.input, join);
            for (idx, _) in answer.char_indices().take(256) {
                if !answer.get(idx..).is_some_and(|s| s.starts_with(&stem)) {
                    continue;
                }
                let prefix = answer
                    .get(..idx)
                    .ok_or_else(|| invalid("Invalid name boundary"))?;
                let suffix = answer
                    .get(idx.saturating_add(stem.len())..)
                    .ok_or_else(|| invalid("Invalid name boundary"))?;
                if sample.name == "name-branch"
                    && (ticket::contains_key(prefix) || ticket::contains_key(suffix))
                {
                    continue;
                }
                if prefix.len() <= 32 && suffix.len() <= 32 {
                    check(rules.len() < MAX_RULES, "Use a more distinctive example")?;
                    rules.push(Rule::Plain(Template {
                        prefix: prefix.into(),
                        case,
                        join: join.into(),
                        suffix: suffix.into(),
                    }));
                }
            }
        }
    }
    Ok(rules)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
enum Evidence {
    Plain(String),
    Issue { id: String, title: String },
}

impl Evidence {
    // Each new example must vary both the issue key and the normalized title.
    fn overlaps(&self, other: &Self) -> bool {
        match (self, other) {
            (
                Self::Issue { id, title },
                Self::Issue {
                    id: prior,
                    title: text,
                },
            ) => id == prior || title == text,
            (Self::Plain(a), Self::Plain(b)) => a == b,
            _ => true,
        }
    }
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub(super) struct Model {
    rules: Vec<Rule>,
    inputs: Vec<Evidence>,
}

impl Model {
    pub(super) fn with(&self, sample: &Request<'_>, answer: &str) -> Result<Self> {
        check(
            sample.valid_output(answer),
            "Reply must contain only the name",
        )?;
        let mut next = self.clone();
        if self.inputs.is_empty() {
            next.rules = infer(sample, answer)?;
        } else {
            next.rules
                .retain(|r| r.apply(sample).as_deref() == Some(answer));
        }
        check(
            !next.rules.is_empty(),
            "Example conflicts with this name format. Review the rule before replacing it.",
        )?;
        let key = next.evidence(sample)?;
        if next.inputs.iter().any(|old| old.overlaps(&key)) || self.status() == "active" {
            return Ok(self.clone());
        }
        check(
            next.inputs.len() < 16,
            "Try a fresh rule with more distinctive inputs.",
        )?;
        next.inputs.push(key);
        Ok(next)
    }

    fn evidence(&self, sample: &Request<'_>) -> Result<Evidence> {
        if matches!(self.rules.first(), Some(Rule::Issue(_) | Rule::Release(_))) {
            ticket::fingerprint(sample).ok_or_else(|| invalid("Use one issue key and a title"))
        } else {
            Ok(Evidence::Plain(fingerprint(sample.input)))
        }
    }

    pub(super) fn description(&self) -> String {
        match self.rules.as_slice() {
            [rule] => rule.description(),
            [] => "No saved name format".into(),
            [Rule::Release(_), ..] => "Try another issue with a lowercase title.".into(),
            many => format!(
                "{} possible formats. Try a phrase with two words.",
                many.len()
            ),
        }
    }

    pub(super) fn status(&self) -> &'static str {
        if self.rules.is_empty() {
            "retired"
        } else if self.inputs.len() >= 2 && self.rules.len() == 1 {
            "active"
        } else {
            "candidate"
        }
    }

    pub(super) fn examples(&self) -> usize {
        self.inputs.len()
    }

    pub(super) fn render(&self, sample: &Request<'_>) -> Result<String> {
        check(
            self.status() == "active",
            "Teach distinct examples until just one name format fits.",
        )?;
        let [rule] = self.rules.as_slice() else {
            return Err(invalid("Ambiguous name format"));
        };
        let text = rule.apply(sample).ok_or_else(|| {
            invalid("Start with one issue key and a title, like APP-42 New project")
        })?;
        check(
            sample.valid_output(&text),
            "The generated name is invalid. Choose another phrase.",
        )?;
        Ok(text)
    }

    pub(super) fn program(&self) -> Option<serde_json::Value> {
        match self.rules.as_slice() {
            [rule] => Some(serde_json::json!(rule)),
            _ => None,
        }
    }
}
