//! How well a name answers a query. A lower score is a better match.

/// The score of each way to match, best first.
struct Bases {
    exact: u32,
    prefix: u32,
    boundary: u32,
    includes: u32,
    fuzzy: Option<u32>,
}

const NAME: Bases = Bases {
    exact: 0,
    prefix: 2,
    boundary: 4,
    includes: 6,
    fuzzy: Some(100),
};
const DETAIL: Bases = Bases {
    exact: 30,
    prefix: 32,
    boundary: 34,
    includes: 36,
    fuzzy: None,
};
const COMMAND_DETAIL: Bases = Bases {
    exact: 20,
    prefix: 22,
    boundary: 24,
    includes: 26,
    fuzzy: None,
};
const ORIGIN: Bases = Bases {
    exact: 40,
    prefix: 42,
    boundary: 44,
    includes: 44,
    fuzzy: None,
};
const FOLDER: Bases = Bases {
    exact: 70,
    prefix: 72,
    boundary: 74,
    includes: 76,
    fuzzy: Some(300),
};

fn small(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

fn gap(value: &str, query: &str) -> u32 {
    small(value.len().saturating_sub(query.len())).min(64)
}

/// The query's letters in order, with a cost for every letter between them.
fn scattered(value: &str, query: &str) -> Option<u32> {
    let mut letters = value.char_indices();
    let mut first = None;
    let mut last: Option<usize> = None;
    let mut skipped = 0_usize;
    for wanted in query.chars() {
        let (at, _) = letters.find(|(_, c)| *c == wanted)?;
        if let Some(before) = last {
            skipped = skipped.saturating_add(at.saturating_sub(before).saturating_sub(1));
        }
        first.get_or_insert(at);
        last = Some(at);
    }
    let start = small(first?).saturating_mul(2);
    Some(
        start
            .saturating_add(small(skipped).saturating_mul(4))
            .saturating_add(gap(value, query)),
    )
}

/// `value` and `query` are already lowercase.
fn score(value: &str, query: &str, bases: &Bases) -> Option<u32> {
    if value.is_empty() || query.is_empty() {
        return None;
    }
    if value == query {
        return Some(bases.exact);
    }
    let gap = gap(value, query);
    if value.starts_with(query) {
        return Some(bases.prefix.saturating_add(gap));
    }
    let mut inside = None;
    for (at, _) in value.match_indices(query).take(64) {
        let cost = small(at).saturating_mul(2).saturating_add(gap);
        let bounded = value
            .get(..at)
            .is_some_and(|before| before.ends_with([' ', '-', '_', '/', ':', '.']));
        if bounded {
            return Some(bases.boundary.saturating_add(cost));
        }
        inside.get_or_insert(bases.includes.saturating_add(cost));
    }
    inside.or_else(|| {
        let base = bases.fuzzy?;
        Some(base.saturating_add(scattered(value, query)?))
    })
}

fn best(scores: impl IntoIterator<Item = Option<u32>>) -> Option<u32> {
    scores.into_iter().flatten().min()
}

/// How well a skill answers what follows `$`. Everything answers nothing typed.
#[must_use]
pub fn skill(name: &str, detail: &str, origin: &str, query: &str) -> Option<u32> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return Some(0);
    }
    best([
        score(&name.to_lowercase(), &query, &NAME),
        score(&detail.to_lowercase(), &query, &DETAIL),
        score(&origin.to_lowercase(), &query, &ORIGIN),
    ])
}

/// How well a command answers what follows `/`.
#[must_use]
pub fn command(name: &str, detail: &str, query: &str) -> Option<u32> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return Some(0);
    }
    best([
        score(&name.to_lowercase(), &query, &NAME),
        score(&detail.to_lowercase(), &query, &COMMAND_DETAIL),
    ])
}

/// How well a file or folder answers what follows `@`: by its own name before
/// the folders it stands in.
#[must_use]
pub fn entry(path: &str, query: &str) -> Option<u32> {
    let query = query
        .trim_start_matches("./")
        .trim_start_matches('/')
        .to_lowercase();
    if query.is_empty() {
        // Nothing typed: what stands at the top comes first.
        return Some(small(path.matches('/').count()));
    }
    let path = path.to_lowercase();
    let name = path.rsplit('/').next().unwrap_or(&path);
    best([score(name, &query, &NAME), score(&path, &query, &FOLDER)])
}

/// How well a pull request answers what follows `#`: its number, or every
/// word of the query somewhere in its title or branch.
#[must_use]
pub fn pull(number: u64, title: &str, query: &str) -> Option<u32> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return Some(0);
    }
    if query.bytes().all(|b| b.is_ascii_digit()) {
        let wanted = query.trim_start_matches('0');
        let shown = number.to_string();
        return if shown == wanted {
            Some(0)
        } else {
            shown.contains(&query).then_some(1)
        };
    }
    let title = title.to_lowercase();
    query
        .split(['-', '_'])
        .all(|word| title.contains(word))
        .then_some(2)
}
