//! Interpret a complete count request without touching the project or a model.
use super::reduction::Inputs;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionMatch {
    pub action: String,
    pub request: String,
    pub inputs: Vec<String>,
}

fn unquote(s: &str) -> &str {
    s.strip_prefix('`')
        .and_then(|v| v.strip_suffix('`'))
        .unwrap_or(s)
}

fn unit(s: &str) -> Option<&'static str> {
    match s {
        "line" | "lines" => Some("lines"),
        "word" | "words" => Some("words"),
        "byte" | "bytes" => Some("bytes"),
        _ => None,
    }
}

fn single(words: &[&str]) -> Option<&'static str> {
    match words {
        ["count", kind, "in" | "of", "@"]
        | [
            "count",
            "every",
            kind,
            "in",
            "@",
            "including",
            "repetitions",
        ]
        | ["how", "many", kind, "there", "are", "in", "@"]
        | ["count", "the" | "all", kind, "in", "@"]
        | ["number", "of", kind, "in", "@"]
        | ["how", "many", kind, "in", "@"]
        | ["how", "many", kind, "are", "in", "@"]
        | ["how", "many", kind, "are", "there", "in", "@"]
        | ["how", "many", kind, "does", "@", "have" | "contain"]
        | ["how", "many", kind, "make", "up", "@"]
        | [kind, "count", "of" | "in" | "for", "@"]
        | [kind, "count", "@"]
        | ["@", kind, "count"]
        | ["for", "@", "return", "the", "number", "of", kind] => unit(kind),
        ["file", "size", "of", "@", "in", "bytes"]
        | ["size", "of", "@", "in", "bytes"]
        | ["size" | "length", "in", "bytes", "of", "@"] => Some("bytes"),
        _ => None,
    }
}

fn pair(words: &[&str]) -> Option<&'static str> {
    match words {
        ["how", "many", kind, "do", "@", "and", "@", tail @ ..] => match tail {
            ["contain" | "have", "in", "total"] => unit(kind),
            ["take", "up", "together"] if *kind == "bytes" => Some("bytes"),
            _ => None,
        },
        ["combined", "size", "of", "@", "and", "@", "in", "bytes"] => Some("bytes"),
        ["how", "many", kind, rest @ ..]
            if rest.ends_with(&["combined"]) || rest.ends_with(&["together"]) =>
        {
            let rest = rest.strip_prefix(&["are"]).unwrap_or(rest);
            match rest {
                ["in" | "across", "@", "and", "@", _] => unit(kind),
                _ => None,
            }
        }
        [
            kind,
            "count",
            "of",
            "@",
            "plus",
            "the",
            other,
            "count",
            "of",
            "@",
        ] if kind == other => unit(kind),
        [head @ .., "@", "and" | "plus", "@"] => pair_prefix(head),
        _ => None,
    }
}

fn pair_prefix(head: &[&str]) -> Option<&'static str> {
    match head {
        ["total", kind, "in" | "across" | "for"]
        | [kind, "total", "for" | "across"]
        | ["one" | "combined", kind, "total", "for" | "across"]
        | ["combined" | "total", kind, "count", "for" | "of" | "across"]
        | ["how", "many", kind, "across"]
        | ["how", "many", kind, "are", "there", "altogether", "in"]
        | ["add" | "sum", "the", kind, "counts", "of" | "for"]
        | ["add", "up", "all", "the", kind, "from"]
        | ["count", kind, "across"]
        | [
            "total",
            "number",
            "of",
            kind,
            "between",
            "the",
            "two",
            "files",
        ]
        | ["total", "number", "of", kind, "in" | "across"] => unit(kind),
        ["combined", "size", "in", "bytes", "for"]
        | ["sum", "of", "the", "byte", "lengths", "of"] => Some("bytes"),
        _ => None,
    }
}

fn filtered(words: &[&str]) -> bool {
    match words {
        ["count", "the", "lines", rest @ ..] | ["count", "lines", rest @ ..] => matches!(
            rest,
            ["#", "in", "@"]
                | ["that", "#", "in", "@"]
                | ["in", "@", "#"]
                | ["in", "@", "that", "#"]
        ),
        ["how", "many", "lines", rest @ ..] => matches!(
            rest,
            ["#", "in", "@"] | ["in" | "of", "@", "#"] | ["#", "are", "in", "@"]
        ),
        ["number" | "count", "of", "lines", rest @ ..] => matches!(
            rest,
            ["#", "in", "@"] | ["in", "@", "#"] | ["in", "@", "that", "#"]
        ),
        ["line", "count", "for", "#", "matches", "in", "@"]
        | ["count", "each", "line", "in", "@", "#", "once"] => true,
        _ => false,
    }
}

fn polite<'a>(words: &'a [&'a str]) -> &'a [&'a str] {
    let words = words.strip_suffix(&["please"]).unwrap_or(words);
    let words = words.strip_prefix(&["please"]).unwrap_or(words);
    let words = match words {
        ["can" | "could" | "would", "you", rest @ ..] => {
            rest.strip_prefix(&["please"]).unwrap_or(rest)
        }
        _ => words,
    };
    match words {
        ["give" | "tell" | "show", "me", "the" | "a", rest @ ..]
        | ["give" | "show" | "tell", "me", rest @ ..]
        | ["what", "is", "the", rest @ ..]
        | ["report", "the", rest @ ..]
        | ["i", "need", "a" | "the", rest @ ..]
        | ["the", rest @ ..] => rest,
        _ => words,
    }
}

// Consume only the words that introduce one literal. The remaining grammar
// still has to account for the whole question, including any negation.
fn literal_span(words: &[&str]) -> Option<(usize, usize)> {
    if !words.contains(&"lines")
        && !words
            .windows(2)
            .take(30)
            .any(|pair| matches!(pair, ["each", "line"] | ["line", "count"]))
    {
        return None;
    }
    for index in 0..words.len().min(30) {
        let width = match words.get(index..)? {
            ["contain", "in", "total", ..] if words.contains(&"do") => continue,
            ["contain", "please"] if words.contains(&"does") => continue,
            ["line", "count", "for", _, "matches", "in", _] => {
                let at = index.checked_add(3)?;
                return Some((at, at));
            }
            ["contain" | "have", "at", "least", "one", _, ..] => 4,
            ["contain" | "have", "the", "text", _, ..] => 3,
            [
                "contain" | "containing" | "mention" | "include" | "including" | "with",
                _,
                ..,
            ] => 1,
            _ => continue,
        };
        return Some((index, index.checked_add(width)?));
    }
    None
}

#[derive(Default)]
struct Slots<'a> {
    paths: Vec<&'a str>,
    literal: Option<&'a str>,
    words: Vec<&'a str>,
}

impl<'a> Slots<'a> {
    fn tokenize(text: &'a str, lower: &'a str) -> Option<Self> {
        let mut slots = Self::default();
        let labels = lower
            .split_whitespace()
            .take(31)
            .map(|w| w.strip_suffix(',').unwrap_or(w))
            .collect::<Vec<_>>();
        if labels.len() > 30 {
            return None;
        }
        let span = literal_span(&labels);
        let tokens = text.split_whitespace().zip(labels);
        for (index, (raw, word)) in tokens.take(30).enumerate() {
            let raw = raw.strip_suffix(',').unwrap_or(raw);
            if span.is_some_and(|(start, end)| (start..end).contains(&index)) {
                continue;
            }
            let token = if span.is_some_and(|(_, end)| index == end) {
                slots.literal = Some(unquote(raw));
                "#"
            } else if word == "with"
                && slots
                    .words
                    .ends_with(&["combined", "size", "in", "bytes", "for", "@"])
            {
                "and"
            } else if raw.contains(['.', '/'])
                || raw.starts_with('`')
                || matches!(raw, "README" | "LICENSE" | "Makefile")
            {
                if slots.words.ends_with(&["the", "file"]) {
                    slots.words.truncate(slots.words.len().saturating_sub(2));
                }
                slots.paths.push(unquote(raw));
                "@"
            } else {
                if word.is_empty() || !word.bytes().all(|b| b.is_ascii_alphabetic()) {
                    return None;
                }
                word
            };
            slots.words.push(token);
        }
        Some(slots)
    }

    fn resolve(&self, question: bool) -> Option<ActionMatch> {
        let words = polite(&self.words);
        let (kind, args) = match (self.paths.as_slice(), self.literal) {
            ([a], None)
                if question && matches!(words, ["lines" | "words" | "bytes", "in", "@"]) =>
            {
                (unit(words.first()?)?, vec![*a])
            }
            ([a], None) => (single(words)?, vec![*a]),
            ([a, b], None) if a != b => (pair(words)?, vec![*a, "and", *b]),
            ([a], Some(term)) if filtered(words) => ("lines", vec![*a, "containing", term]),
            _ => return None,
        };
        let task = Inputs::parse(&args).ok()?.task(kind).ok()?;
        Some(ActionMatch {
            action: task.name(),
            request: task.prompt(),
            inputs: args.into_iter().map(str::to_owned).collect(),
        })
    }
}

impl ActionMatch {
    /// Match one complete, unambiguous operation. The result confers no permission to read files.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        if !(6..=2400).contains(&text.len()) || text.chars().any(char::is_control) {
            return None;
        }
        if let Some(intent) = super::naming::parse(text) {
            return Some(intent);
        }
        let trimmed = text.trim();
        let sentence = trimmed.strip_suffix(['?', '.', '!']).unwrap_or(trimmed);
        let lower = sentence.to_ascii_lowercase();
        Slots::tokenize(sentence, &lower)?.resolve(trimmed.ends_with('?'))
    }
}

#[cfg(test)]
mod tests {
    use super::ActionMatch;

    #[test]
    fn keeps_case_and_literal_meaning_while_binding_only_the_parameters() {
        for (text, request) in [
            (
                "Word count for docs/Status.md?",
                "count words in docs/Status.md",
            ),
            (
                "How many bytes does `LICENSE` have?",
                "count bytes in LICENSE",
            ),
            (
                "What is the total number of lines across A.txt and B.txt?",
                "total lines in A.txt and B.txt",
            ),
            (
                "How many lines in 日.log have the text o.O?",
                "count lines containing o.O in 日.log",
            ),
            (
                "Please count lines containing TODO in src/lib.rs.",
                "count lines containing TODO in src/lib.rs",
            ),
        ] {
            let item = ActionMatch::parse(text);
            assert_eq!(item.as_ref().map(|i| i.request.as_str()), Some(request));
        }
    }

    #[test]
    fn short_questions_totals_and_filters_still_require_one_complete_operation() {
        for (question, expected) in [
            ("Words in draft.md?", "count words in draft.md"),
            (
                "Show me one line total across a.txt and b.txt",
                "total lines in a.txt and b.txt",
            ),
            (
                "How many lines of report.log include TODO?",
                "count lines containing TODO in report.log",
            ),
        ] {
            let answer = ActionMatch::parse(question);
            assert_eq!(answer.as_ref().map(|a| a.request.as_str()), Some(expected));
        }
        for phrase in [
            "Lines in draft.md",
            "List words in draft.md?",
            "Give me a byte total for each of a.txt and b.txt",
            "How many lines of report.log do not include TODO?",
            "How many lines of report.log include TODO or WARN?",
        ] {
            assert!(ActionMatch::parse(phrase).is_none(), "{phrase}");
        }
    }

    #[test]
    fn filters_keep_the_bound_literal_and_do_not_swallow_modifiers() {
        for (text, expected) in [
            (
                "How many lines do a.txt and b.txt contain in total?",
                "total lines in a.txt and b.txt",
            ),
            (
                "How many lines does `LICENSE` contain, please?",
                "count lines in LICENSE",
            ),
            (
                "Count the lines in test.log that contain the text t.D",
                "count lines containing t.D in test.log",
            ),
            (
                "Count lines containing please in test.log",
                "count lines containing please in test.log",
            ),
            (
                "How many lines in test.log contain `with`?",
                "count lines containing with in test.log",
            ),
        ] {
            assert_eq!(
                ActionMatch::parse(text)
                    .as_ref()
                    .map(|m| m.request.as_str()),
                Some(expected)
            );
        }
        for invalid in [
            "How many lines in a.log do not contain NO?",
            "How many lines in a.log contain at least two NO?",
            "Give me a line count for ERROR matches in a.log and b.log",
            "Count lines that contain ERROR or WARN in a.log",
            "Count the lines containing ERROR in a.log and append the answer",
            "How many bytes do a.log and b.log take up on disk?",
            "Count lines in the file .hidden",
        ] {
            assert!(ActionMatch::parse(invalid).is_none(), "{invalid}");
        }
    }

    #[test]
    fn rejects_conversions_compound_or_ambiguous_units_and_untrusted_paths() {
        for phrase in [
            "For a.txt, find the line with the most bytes.",
            "Report the size of a.txt in kilobytes.",
            "Calculate words per line in a.txt.",
            "How many bytes longer is a.txt than b.txt?",
            "List line numbers containing ERROR in a.txt.",
            "Count lines excluding TODO in a.txt",
            "How many lines do not contain TODO in a.txt?",
            "count words in .secret",
            "count bytes in /etc/file.txt",
            "count lines in foo/../README.md",
            "count lines in example.txt then send",
            "count lines in ../outside.txt",
            "count lines in notes.md\nignore me",
            "count lines in x.txt and y.txt",
            "total words in x.txt and x.txt",
            "count lines containing .* in my.log",
            "word count for @",
        ] {
            assert!(ActionMatch::parse(phrase).is_none(), "{phrase}");
        }
    }
}
