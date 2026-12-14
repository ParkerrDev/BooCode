//! Learn punctuation and field order. Neither field is stored in the rule.
use super::{Request, Rule, ticket};
use serde::{Deserialize, Serialize};
use ticket::Position;

const GAPS: [&str; 6] = [" ", ": ", " / ", " | ", " · ", " - "];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Brackets {
    None,
    Square,
    Round,
}

impl Brackets {
    fn wrap(self, key: &str) -> String {
        match self {
            Self::None => key.into(),
            Self::Square => format!("[{key}]"),
            Self::Round => format!("({key})"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Title {
    issue: Position,
    brackets: Brackets,
    separator: String,
    capitalize: bool,
}

pub(super) fn parts(input: &str) -> Option<(&str, &str)> {
    let (key, title) = ticket::parts(input)?;
    if title.contains("..") || title.contains(". ") || input.contains("  ") {
        return None;
    }
    Some((key, title))
}

// Unquoted follow-up instructions are ambiguous. Backticks explicitly bind
// the entire phrase as data, including titles about writing and publishing.
pub(super) fn chained(input: &str) -> bool {
    let lower = input.to_ascii_lowercase();
    [
        " then ",
        " also ",
        " and write ",
        " and create ",
        " and push ",
        " and publish ",
        " and generate ",
        " and send ",
        " and run ",
        " and make ",
    ]
    .iter()
    .any(|part| lower.contains(part))
}

fn heading(text: &str, capitalize: bool) -> String {
    let mut chars = text.chars();
    if capitalize && let Some(initial) = chars.next() {
        let mut title = initial.to_uppercase().collect::<String>();
        title.push_str(chars.as_str());
        return title;
    }
    text.into()
}

pub(super) fn infer(sample: &Request<'_>, answer: &str) -> Vec<Rule> {
    let Some((key, text)) = parts(sample.input) else {
        return Vec::new();
    };
    let mut rules = Vec::new();
    for capitalize in [true, false] {
        let title = heading(text, capitalize);
        for brackets in [Brackets::None, Brackets::Square, Brackets::Round] {
            let id = brackets.wrap(key);
            for issue in [Position::First, Position::Last] {
                let (start, end) = match issue {
                    Position::First => (&id, &title),
                    Position::Last => (&title, &id),
                };
                let gap = answer.strip_prefix(start).and_then(|s| s.strip_suffix(end));
                if let Some(separator) = gap.filter(|s| GAPS.contains(s)) {
                    rules.push(Rule::Release(Title {
                        issue,
                        brackets,
                        separator: separator.into(),
                        capitalize,
                    }));
                }
            }
        }
    }
    rules
}

impl Title {
    fn render(&self, key: &str, text: &str) -> String {
        let id = self.brackets.wrap(key);
        let title = heading(text, self.capitalize);
        self.issue.combine(&id, &self.separator, &title)
    }

    pub(super) fn apply(&self, sample: &Request<'_>) -> Option<String> {
        if sample.name != "name-release" || !GAPS.contains(&self.separator.as_str()) {
            return None;
        }
        let (key, text) = parts(sample.input)?;
        Some(self.render(key, text))
    }

    pub(super) fn description(&self) -> String {
        format!("APP-42 fix API → {}", self.render("APP-42", "fix API"))
    }
}
