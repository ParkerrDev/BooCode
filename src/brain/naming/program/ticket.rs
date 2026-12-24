//! Treat the leading issue key as data. Never save a sample key in a branch rule.
use super::{Case, Evidence, Request, Rule, SEPARATORS, STYLES};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(super) enum Position {
    First,
    Last,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(super) struct TicketRule {
    prefix: String,
    ticket: Position,
    separator: String,
    case: Case,
    join: String,
}

fn key_parts(key: &str, number: &str) -> bool {
    (2..=12).contains(&key.len())
        && key.starts_with(|c: char| c.is_ascii_alphabetic())
        && key.bytes().all(|c| c.is_ascii_alphanumeric())
        && (1..=9).contains(&number.len())
        && number.bytes().all(|c| c.is_ascii_digit())
}

// Bound by the caller's 256 byte output limit or 192 byte phrase limit.
pub(super) fn contains_key(text: &str) -> bool {
    text.match_indices('-').take(256).any(|(index, _)| {
        let Some((left, right)) = text.split_at_checked(index) else {
            return true;
        };
        let boundary = |c: char| !c.is_ascii_alphanumeric();
        let key = left.rsplit(boundary).next().unwrap_or_default();
        let number = right
            .trim_start_matches('-')
            .split(boundary)
            .next()
            .unwrap_or_default();
        key_parts(key, number)
    })
}

pub(super) fn parts(input: &str) -> Option<(&str, &str)> {
    let (id, title) = input.split_once(' ')?;
    let (key, number) = id.split_once('-')?;
    let title = title.trim_start();
    (key_parts(key, number)
        && !key.bytes().any(|b| b.is_ascii_lowercase())
        && title.starts_with(char::is_alphanumeric)
        && title.ends_with(char::is_alphanumeric)
        && title.chars().any(char::is_alphabetic)
        && !contains_key(title))
    .then_some((id, title))
}

pub(super) fn fingerprint(sample: &Request<'_>) -> Option<Evidence> {
    let (id, title) = parts(sample.input)?;
    let key = blake3::hash(id.as_bytes()).to_hex();
    Some(Evidence::Issue {
        id: key.to_string(),
        title: super::fingerprint(title),
    })
}

// An issue can appear on either side of the formatted title. Only a constant
// directory prefix may precede the pair. Reject duplicate and invented keys.
pub(super) fn infer(sample: &Request<'_>, answer: &str) -> Vec<Rule> {
    if sample.name != "name-branch" {
        return Vec::new();
    }
    let Some((id, title)) = parts(sample.input) else {
        return Vec::new();
    };
    // At most 13 styles times four boundaries times two positions.
    let mut rules = Vec::new();
    for case in STYLES {
        for join in SEPARATORS {
            if case == Case::Camel && !join.is_empty() {
                continue;
            }
            let stem = case.stem(title, join);
            for separator in ["/", "-", "_", "."] {
                for ticket in [Position::First, Position::Last] {
                    let pair = ticket.combine(id, separator, &stem);
                    let Some(prefix) = answer.strip_suffix(&pair) else {
                        continue;
                    };
                    if prefix.len() <= 32
                        && (prefix.is_empty() || prefix.ends_with('/'))
                        && !contains_key(prefix)
                    {
                        rules.push(Rule::Issue(TicketRule {
                            prefix: prefix.into(),
                            case,
                            join: join.into(),
                            ticket,
                            separator: separator.into(),
                        }));
                    }
                }
            }
        }
    }
    rules
}

impl Position {
    pub(super) fn combine(&self, id: &str, sep: &str, stem: &str) -> String {
        match self {
            Self::First => format!("{id}{sep}{stem}"),
            Self::Last => format!("{stem}{sep}{id}"),
        }
    }
}

impl TicketRule {
    fn render(&self, id: &str, title: &str) -> String {
        let stem = self.case.stem(title, &self.join);
        let body = self.ticket.combine(id, &self.separator, &stem);
        format!("{}{body}", self.prefix)
    }

    pub(super) fn apply(&self, sample: &Request<'_>) -> Option<String> {
        if sample.name != "name-branch" {
            return None;
        }
        let (id, title) = parts(sample.input)?;
        Some(self.render(id, title))
    }

    pub(super) fn description(&self) -> String {
        format!(
            "APP-42 New project → {}",
            self.render("APP-42", "New project")
        )
    }
}
