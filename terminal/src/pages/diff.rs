//! Reads the diff of one file into lines, and finds the few things in a line
//! of code that get a color.

/// Lines of one file that are shown.
const MOST: usize = 40_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Same,
    Added,
    Removed,
    /// Lines were left out before this one.
    Jump,
    /// Something about the file.
    Note,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line<'a> {
    pub kind: Kind,
    /// Where it is in the file now, or where it was when it is gone.
    pub number: Option<u32>,
    pub text: &'a str,
}

/// The path a `diff --git` line is about.
fn path(rest: &str) -> &str {
    let path = rest.rsplit_once(" b/").map_or(rest, |(_, path)| path);
    path.trim_end_matches('"')
}

/// `-8,9` or `+8` as where it starts and how many lines it has.
fn range(words: &str) -> Option<(u32, u32)> {
    let (start, count) = words.split_once(',').unwrap_or((words, "1"));
    Some((start.parse().ok()?, count.parse().ok()?))
}

struct Hunk {
    old: (u32, u32),
    new: (u32, u32),
}

fn hunk(line: &str) -> Option<(Hunk, &str)> {
    let (places, after) = line.strip_prefix("@@ -")?.split_once(" @@")?;
    let (old, new) = places.split_once(" +")?;
    let hunk = Hunk {
        old: range(old)?,
        new: range(new)?,
    };
    Some((hunk, after.trim()))
}

impl Hunk {
    fn take<'a>(&mut self, line: &'a str) -> Line<'a> {
        let step = |(at, left): &mut (u32, u32)| {
            let now = *at;
            *at = at.saturating_add(1);
            *left = left.saturating_sub(1);
            Some(now)
        };
        let text = line.get(1..).unwrap_or_default();
        let (kind, number) = match line.as_bytes().first() {
            Some(b'+') => (Kind::Added, step(&mut self.new)),
            Some(b'-') => (Kind::Removed, step(&mut self.old)),
            Some(b'\\') => (Kind::Note, None),
            _ => {
                step(&mut self.old);
                (Kind::Same, step(&mut self.new))
            }
        };
        Line { kind, number, text }
    }

    fn over(&self) -> bool {
        self.old.1 == 0 && self.new.1 == 0
    }
}

fn note(line: &str) -> Option<&str> {
    if line.starts_with("new file") {
        Some("New file")
    } else if line.starts_with("deleted file") {
        Some("Deleted")
    } else if line.starts_with("Binary files") || line.starts_with("GIT binary") {
        Some("This file is not text.")
    } else if line.starts_with("rename from ") {
        Some(line)
    } else {
        None
    }
}

/// The lines of the file at `wanted`, from every part of the diff it is in.
pub fn lines<'a>(diff: &'a str, wanted: &str) -> Vec<Line<'a>> {
    let mut out = Vec::new();
    let mut own = false;
    let mut open: Option<Hunk> = None;
    for line in diff.lines() {
        if out.len() >= MOST {
            break;
        }
        // Every line of a hunk starts with one of these, if its counts are right.
        let inside = matches!(
            line.as_bytes().first(),
            None | Some(b' ' | b'+' | b'-' | b'\\')
        );
        if let Some(hunk) = open.as_mut().filter(|h| inside && !h.over()) {
            if own {
                out.push(hunk.take(line));
            } else {
                hunk.take(line);
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("diff --git ") {
            own = path(rest) == wanted;
            open = None;
        } else if let Some((found, about)) = hunk(line) {
            if own && found.new.0 > 1 {
                let kind = Kind::Jump;
                out.push(Line {
                    kind,
                    number: None,
                    text: about,
                });
            }
            open = Some(found);
        } else if own && let Some(text) = note(line) {
            out.push(Line {
                kind: Kind::Note,
                number: None,
                text,
            });
        }
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Plain,
    Comment,
    Text,
    Word,
}

const WORDS: &[&str] = &[
    "as",
    "async",
    "await",
    "break",
    "case",
    "class",
    "const",
    "continue",
    "def",
    "do",
    "elif",
    "else",
    "enum",
    "export",
    "extends",
    "false",
    "fi",
    "fn",
    "for",
    "from",
    "func",
    "function",
    "if",
    "impl",
    "import",
    "in",
    "interface",
    "let",
    "loop",
    "match",
    "mod",
    "mut",
    "new",
    "nil",
    "none",
    "null",
    "package",
    "pub",
    "return",
    "self",
    "static",
    "struct",
    "switch",
    "then",
    "this",
    "throw",
    "trait",
    "true",
    "try",
    "type",
    "use",
    "var",
    "void",
    "where",
    "while",
];

/// How a comment starts in this kind of file.
fn comment(path: &str) -> &'static [&'static str] {
    let end = path.rsplit_once('.').map_or(path, |(_, end)| end);
    match end {
        "md" | "txt" | "json" | "html" | "xml" | "svg" | "css" => &[],
        "py" | "rb" | "sh" | "bash" | "toml" | "yml" | "yaml" | "conf" | "Dockerfile"
        | "Makefile" | "fish" | "zsh" | "nix" => &["#"],
        "sql" | "lua" | "hs" => &["--"],
        _ => &["//"],
    }
}

fn prose(path: &str) -> bool {
    [".md", ".txt"].iter().any(|end| path.ends_with(end))
}

/// The parts of a line and how each one looks, without gaps.
pub fn tones<'a>(path: &str, line: &'a str) -> Vec<(Tone, &'a str)> {
    if prose(path) || line.len() > 2000 {
        return vec![(Tone::Plain, line)];
    }
    let starts = comment(path);
    let mut out = Vec::new();
    let mut rest = line;
    let mut before = ' ';
    // Every round takes at least one character.
    while let Some(first) = rest.chars().next() {
        let fresh = !before.is_alphanumeric() && before != '_';
        let begins = starts.iter().any(|s| rest.starts_with(s));
        let (tone, size) = if begins && (before.is_whitespace() || first != '#') {
            (Tone::Comment, rest.len())
        } else if matches!(first, '"' | '`') || (first == '\'' && fresh) {
            quoted(rest, first).map_or((Tone::Plain, first.len_utf8()), |size| (Tone::Text, size))
        } else if first.is_alphabetic() || first == '_' {
            let size = rest.find(|c: char| !c.is_alphanumeric() && c != '_');
            let size = size.unwrap_or(rest.len());
            let word = rest.get(..size).unwrap_or_default();
            let known = fresh && WORDS.binary_search(&word).is_ok();
            (if known { Tone::Word } else { Tone::Plain }, size)
        } else {
            (Tone::Plain, first.len_utf8())
        };
        let (part, after) = rest.split_at_checked(size).unwrap_or((rest, ""));
        before = part.chars().next_back().unwrap_or(' ');
        out.push((tone, part));
        rest = after;
    }
    out
}

/// Bytes of a text in quotes, both of them included.
fn quoted(rest: &str, quote: char) -> Option<usize> {
    let mut skip = false;
    for (at, c) in rest.char_indices().skip(1) {
        if skip {
            skip = false;
        } else if c == '\\' {
            skip = true;
        } else if c == quote {
            return Some(at.saturating_add(c.len_utf8()));
        }
    }
    None
}
