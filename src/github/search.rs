use super::{Page, Query, Result, SUMMARY, Section, State, check, invalid, page, read};
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Default, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Sort {
    #[default]
    Default,
    Updated,
    Newest,
    Oldest,
    Comments,
    Quietest,
}

impl Sort {
    fn parameter(self) -> &'static str {
        match self {
            Self::Default => "",
            Self::Updated => "&sort=updated&order=desc",
            Self::Newest => "&sort=created&order=desc",
            Self::Oldest => "&sort=created&order=asc",
            Self::Comments => "&sort=comments&order=desc",
            Self::Quietest => "&sort=comments&order=asc",
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Filter {
    pub text: String,
    pub sort: Sort,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Listing {
    pub query: Query,
    pub filter: Filter,
}

fn allowed(key: &str, value: &str, pulls: bool) -> bool {
    let user = || {
        value == "@me"
            || (value.len() <= 39
                && value
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'-'))
    };
    match key {
        "label" => value.len() <= 128,
        "author" | "assignee" | "mentions" | "involves" => user(),
        "no" => matches!(value, "label" | "assignee" | "milestone"),
        "review-requested" | "reviewed-by" if pulls => user(),
        "review" if pulls => matches!(
            value,
            "none" | "required" | "approved" | "changes_requested"
        ),
        "status" if pulls => matches!(value, "success" | "pending" | "failure"),
        "draft" if pulls => matches!(value, "true" | "false"),
        "is" if pulls => matches!(value, "merged" | "unmerged"),
        "head" | "base" if pulls => {
            value.len() <= 100
                && value
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"._/-".contains(&c))
        }
        _ => false,
    }
}

fn term(raw: &str, pulls: bool) -> Result<String> {
    let unquote = |s: &str| s.starts_with('"') && s.ends_with('"') && s.len() > 1;
    if !unquote(raw)
        && let Some((key, argument)) = raw.split_once(':')
    {
        let value = if unquote(argument) {
            argument.trim_matches('"')
        } else {
            argument
        };
        check(
            !value.trim().is_empty() && !value.contains('"') && allowed(key, value, pulls),
            "Unsupported GitHub filter. Use a name, label, author or review filter.",
        )?;
        if key == "label" {
            return Ok(format!("{key}:\"{value}\""));
        }
        return Ok(format!("{key}:{value}"));
    }
    let value = raw.trim_matches('"');
    check(
        !value.trim().is_empty() && !value.contains('"'),
        "Check the quotation marks in your search",
    )?;
    Ok(format!("\"{value}\""))
}

fn split(text: &str) -> Result<Vec<String>> {
    check(
        text.len() <= 1024
            && text.chars().count() <= 200
            && !text.chars().any(|c| {
                c.is_control() || matches!(c,'\\'|'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
            }),
        "Use a single line of up to 200 characters without backslashes",
    )?;
    let mut parts = Vec::new();
    let mut word = String::new();
    let mut quoted = false;
    for c in text.chars().chain(std::iter::once(' ')) {
        if c == '"' {
            quoted = !quoted;
        }
        if c.is_whitespace() && !quoted {
            if !word.is_empty() {
                parts.push(std::mem::take(&mut word));
            }
        } else {
            word.push(c);
        }
    }
    check(!quoted, "Close the quotation mark in your search")?;
    Ok(parts)
}

pub(super) fn terms(text: &str, pulls: bool) -> Result<String> {
    let parts = split(text)?;
    let mut query = Vec::new();
    for word in parts {
        query.push(term(&word, pulls)?);
    }
    Ok(query.join(" "))
}

fn group(term: &str) -> &str {
    match term {
        "no:assignee" => "assignee",
        _ => term.split_once(':').map_or(term, |(key, _)| key),
    }
}

impl Filter {
    #[must_use]
    pub fn selected(text: &str, token: &str) -> bool {
        split(text).is_ok_and(|words| words.iter().any(|word| word == token))
    }

    /// Toggle a shortcut. A new value replaces the previous choice in that group.
    /// # Errors
    /// Incomplete quotes or oversized searches leave the draft unchanged.
    pub fn toggle(text: &str, token: &str) -> Result<String> {
        let mut words = split(text)?;
        let active = words.iter().any(|word| word == token);
        words.retain(|word| group(word) != group(token));
        if !active {
            words.insert(0, token.to_owned());
        }
        let result = words.join(" ");
        split(&result)?;
        Ok(result)
    }
}

impl Listing {
    /// Parse a list, optional sort and final search text, or a detail command.
    /// # Errors
    /// Rejects unknown sections, conflicting options and invalid filters.
    pub fn parse(args: &[&str]) -> Result<Self> {
        let (before, text) = args
            .iter()
            .position(|s| *s == "--search")
            .map_or((args, None), |i| {
                let (head, tail) = args.split_at(i);
                (head, tail.get(1..))
            });
        let (before, sort) = match before {
            [start @ .., "--sort", which] => (
                start,
                serde_json::from_value(serde_json::Value::String((*which).to_owned())).map_err(
                    |_| invalid("Choose default, updated, newest, oldest, comments or quietest"),
                )?,
            ),
            _ => (before, Sort::Default),
        };
        let query = Query::parse(before)?;
        check(
            text.is_none_or(|args| {
                !args.is_empty() && args.len() <= 200 && args.iter().all(|s| s.len() <= 1024)
            }),
            "Enter a GitHub search",
        )?;
        let filter = Filter {
            text: text.unwrap_or_default().join(" ").trim().to_owned(),
            sort,
        };
        check(
            text.is_none() || !filter.text.is_empty(),
            "Enter a GitHub search",
        )?;
        let listing = Self { query, filter };
        listing.validate()?;
        Ok(listing)
    }

    /// # Errors
    /// Filters apply only to lists. GitHub Search serves up to 1,000 results.
    pub fn validate(&self) -> Result<()> {
        self.query.validate()?;
        if self.filter != Filter::default() {
            check(
                self.query.list(),
                "Search and sort apply only to pull request and issue lists",
            )?;
            check(
                self.query.page <= 50,
                "Refine this search to see more than 1,000 matches",
            )?;
            terms(&self.filter.text, self.query.section == Section::Pulls)?;
        }
        Ok(())
    }

    pub(super) async fn search(&self, repo: String) -> Result<Page> {
        let pulls = self.query.section == Section::Pulls;
        let kind = if pulls { "pr" } else { "issue" };
        let state = match self.query.state {
            State::Open => " is:open",
            State::Closed => " is:closed",
            State::All => "",
        };
        let query = format!(
            "repo:{repo} is:{kind}{state} {}",
            terms(&self.filter.text, pulls)?
        );
        let q = utf8_percent_encode(query.trim(), NON_ALPHANUMERIC);
        let url = format!(
            "search/issues?q={q}{}&per_page=20&page={}",
            self.filter.sort.parameter(),
            self.query.page
        );
        let filter = format!(
            "{{total_count,incomplete_results,items:[.items[] | {{repo:.repository_url,pr:(.pull_request!=null),entry:{SUMMARY}}}]}}"
        );
        let result: Matches = serde_json::from_value(read(&url, &filter).await?)?;
        check(result.items.len() <= 20, "Oversized GitHub search page")?;
        let origin = format!("https://api.github.com/repos/{repo}");
        let mut rows = Vec::new();
        for item in result.items {
            check(
                item.repo.eq_ignore_ascii_case(&origin) && item.pr == pulls,
                "Unexpected repository or item type in GitHub search",
            )?;
            rows.push(Some(item.entry));
        }
        page(
            repo,
            self.query,
            rows,
            Some(result.total_count),
            result.incomplete_results,
        )
    }
}

#[derive(Deserialize)]
struct Matches {
    total_count: u64,
    incomplete_results: bool,
    items: Vec<Match>,
}

#[derive(Deserialize)]
struct Match {
    repo: String,
    pr: bool,
    entry: super::Entry,
}
