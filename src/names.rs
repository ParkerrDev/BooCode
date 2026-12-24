//! Model names written the way T3 Code writes them, so a model reads the same
//! in both apps. Ported from T3 Code's `formatModelSlugName` and
//! `modelShortName`.

/// The most dash separated parts of a slug that are read.
const PARTS: usize = 32;

const FAMILIES: [&str; 6] = ["Claude ", "GPT-", "GPT ", "Gemini ", "Muse ", "Grok "];

/// Words that describe a variant inside a family and never name a model alone.
const VARIANTS: [&str; 29] = [
    "pro",
    "flash",
    "mini",
    "max",
    "lite",
    "nano",
    "ultra",
    "plus",
    "fast",
    "turbo",
    "preview",
    "latest",
    "thinking",
    "reasoning",
    "build",
    "code",
    "image",
    "vision",
    "audio",
    "live",
    "custom",
    "tools",
    "exp",
    "experimental",
    "chat",
    "tts",
    "stt",
    "non",
    "transcribe",
];

/// A readable name for a model slug: `claude-opus-5-5` reads Claude Opus 5.5
/// and `gpt-6.3-astra` reads GPT-6.3-Astra. A slug of no known family is
/// returned as it is.
#[must_use]
pub fn model_name(slug: &str) -> String {
    if let Some(name) = alias_name(slug) {
        return name;
    }
    let (prefix, name) = match slug.rsplit_once('/') {
        Some((p, n)) => (format!("{p}/"), n),
        None => (String::new(), slug),
    };
    let lower = name.to_ascii_lowercase();
    if starts_with_digit(lower.strip_prefix("gpt-")) {
        return prefix + &gpt_name(name);
    }
    let known = [
        "claude-opus-",
        "claude-sonnet-",
        "claude-haiku-",
        "claude-fable-",
        "gemini-",
        "grok-",
        "composer-",
    ]
    .iter()
    .any(|family| starts_with_digit(lower.strip_prefix(family)))
        || lower.starts_with("gemini-");
    if !known {
        return slug.to_owned();
    }
    prefix + &worded_name(name)
}

/// The full name of the model a short name such as `opus` or `opus[1m]` stands
/// for today, with its version, so a short name never hides which model runs.
fn alias_name(slug: &str) -> Option<String> {
    let (short, note) = slug.split_at(slug.find('[').unwrap_or(slug.len()));
    let list = crate::manifest::current();
    let model = list.lookup(short).filter(|m| m.id != short)?;
    Some(format!("{}{note}", model.name))
}

fn starts_with_digit(rest: Option<&str>) -> bool {
    rest.is_some_and(|s| s.starts_with(|c: char| c.is_ascii_digit()))
}

/// `gpt-6.3-astra` as GPT-6.3-Astra: the dashes stay, the words are capitalized.
fn gpt_name(name: &str) -> String {
    let mut out = String::from("GPT");
    let mut after_dash = false;
    for c in name.chars().skip(3).take(96) {
        out.push(if after_dash && c.is_ascii_lowercase() {
            c.to_ascii_uppercase()
        } else {
            c
        });
        after_dash = c == '-';
    }
    out
}

/// `claude-opus-5-5` as Claude Opus 5.5: a Claude minor version joins its
/// major with a dot, then every part is a capitalized word.
fn worded_name(name: &str) -> String {
    let parts: Vec<&str> = name.split('-').take(PARTS).collect();
    let mut words: Vec<String> = Vec::new();
    let mut rest = parts.as_slice();
    if let [first, family, major, minor, tail @ ..] = rest
        && first.eq_ignore_ascii_case("claude")
        && !family.is_empty()
        && family.chars().all(|c| c.is_ascii_alphabetic())
        && !major.is_empty()
        && major.chars().all(|c| c.is_ascii_digit())
        && is_minor(minor)
    {
        words.extend([capitalized(first), capitalized(family)]);
        words.push(format!("{major}.{minor}"));
        rest = tail;
    }
    words.extend(rest.iter().map(|part| capitalized(part)));
    words.join(" ")
}

/// One or two digits, alone or followed by a bracketed suffix such as `[1m]`.
fn is_minor(part: &str) -> bool {
    let digits = part.chars().take_while(char::is_ascii_digit).count();
    (1..=2).contains(&digits)
        && part
            .get(digits..)
            .is_some_and(|s| s.is_empty() || s.starts_with('['))
}

fn capitalized(part: &str) -> String {
    let mut chars = part.chars();
    chars.next().map_or_else(String::new, |c| {
        format!("{}{}", c.to_uppercase(), chars.as_str())
    })
}

/// The name without the family its provider's mark already shows: Claude Opus
/// 5.5 reads Opus 5.5 beside a Claude mark. `native` holds the family prefixes
/// of the provider the name is shown under. `None` means the name stays whole.
#[must_use]
pub fn short_name(name: &str, native: &[&str]) -> Option<String> {
    let unprefixed = without_vendor(name);
    let short = match without_family(unprefixed, native) {
        Some(short) => short,
        None if names_model(unprefixed) => unprefixed.to_owned(),
        None => name.to_owned(),
    };
    (short != name).then_some(short)
}

/// Drops a leading vendor such as `Anthropic: ` from an aggregator's name.
fn without_vendor(name: &str) -> &str {
    let Some((vendor, rest)) = name.split_once(": ") else {
        return name;
    };
    let mut chars = vendor.chars();
    let led = chars.next().is_some_and(|c| c.is_ascii_uppercase());
    let plain = vendor.chars().count() <= 25
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '&' | '-' | ' '));
    let follows = rest.starts_with(|c: char| !c.is_whitespace());
    if led && plain && follows { rest } else { name }
}

fn without_family(name: &str, native: &[&str]) -> Option<String> {
    let prefix = FAMILIES.iter().find(|family| name.starts_with(**family))?;
    let rest = name.strip_prefix(prefix)?.trim();
    let keep = if native.contains(prefix) {
        other_words(rest).next().is_some()
    } else {
        names_model(rest)
    };
    if !keep {
        return None;
    }
    Some(if rest.contains(char::is_whitespace) {
        rest.to_owned()
    } else {
        rest.replace('-', " ")
    })
}

/// The words of a name that are not version numbers, with bracketed notes left out.
fn other_words(text: &str) -> impl Iterator<Item = &str> {
    let mut depth = 0_u32;
    text.split(move |c: char| {
        if c == '(' {
            depth = depth.saturating_add(1);
        }
        let inside = depth > 0;
        if c == ')' {
            depth = depth.saturating_sub(1);
        }
        inside || c.is_whitespace() || c == '-'
    })
    .take(PARTS)
    .filter(|word| !word.is_empty() && !is_version(word))
}

/// `v4`, `5.5`, `4o`: an optional v, dotted numbers, at most one trailing letter.
fn is_version(word: &str) -> bool {
    let lower = word.to_ascii_lowercase();
    let body = lower.strip_prefix('v').unwrap_or(&lower);
    let numbers = body
        .strip_suffix(|c: char| c.is_ascii_lowercase())
        .unwrap_or(body);
    !numbers.is_empty()
        && numbers
            .split('.')
            .take(PARTS)
            .all(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
}

fn names_model(text: &str) -> bool {
    other_words(text).any(|word| !VARIANTS.contains(&word.to_ascii_lowercase().as_str()))
}
