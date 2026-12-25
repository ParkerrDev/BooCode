//! Colors for code, one line at a time. It knows a language by its name and
//! only what can be told without the lines around it.
use super::doc::{Piece, Show, Style, large, part, small};

/// How a language writes its remarks, and what else is special in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Family {
    Plain,
    Diff,
    Slash,
    Hash,
    /// Words after a `$` stand for something, and lines begin with a program.
    Shell,
    Dash,
    /// Names, each with a value.
    Data,
    Markup,
}

#[derive(Clone, Copy, Debug)]
pub struct Lang {
    family: Family,
    /// Its words, with a space between them.
    keys: &'static str,
}

const RUST: &str = "as async await break const continue crate dyn else enum extern false fn for if impl in \
    let loop match mod move mut pub ref return self Self static struct super trait true type \
    unsafe use where while";
const SCRIPT: &str = "as async await break case catch class const continue default delete do else enum export \
    extends false finally for from function if implements import in instanceof interface let \
    new null of private public readonly return static super switch this throw true try type \
    typeof undefined var void while yield";
const GO: &str = "break case chan const continue default defer else false for func go goto if import \
    interface map nil package range return select struct switch true type var";
const BRACES: &str = "abstract auto break case catch class const continue default do else enum extends extern \
    false final finally fn for fun func guard if implements import in include inline \
    interface internal is let namespace new nil null nullptr object override package private \
    protected public return self sizeof static struct super switch template this throw true \
    try typedef typename union using val var virtual void when while";
const PYTHON: &str = "and as assert async await break class continue def del elif else except False finally \
    for from global if import in is lambda None nonlocal not or pass raise return self True \
    try while with yield";
const RUBY: &str = "and begin break case class def do else elsif end ensure false for if in let module next \
    nil not or require rescue return self then true unless until when while with yield";
const SHELL: &str = "case do done elif else esac exit export fi for function if in local return set then \
    until while";
const DASHED: &str = "all alter and as asc begin by case commit create data default delete desc distinct do \
    drop else elseif end exists false for foreign from function group having if import in \
    index inner insert into is join key left let limit local module nil not null on or order \
    outer primary references return select set table then true union unique update values \
    view when where while with";
const VALUES: &str = "false no null off on true yes";

/// What is known by this name after the marks that open a block of code.
pub fn lang(name: &str) -> Lang {
    let of = |family, keys| Lang { family, keys };
    match name.to_ascii_lowercase().as_str() {
        "diff" | "patch" => DIFF,
        "rust" | "rs" => of(Family::Slash, RUST),
        "js" | "jsx" | "ts" | "tsx" | "javascript" | "typescript" | "mjs" | "vue" | "svelte" => {
            of(Family::Slash, SCRIPT)
        }
        "go" | "golang" => of(Family::Slash, GO),
        "py" | "python" => of(Family::Hash, PYTHON),
        "rb" | "ruby" | "perl" | "r" | "nix" | "elixir" | "ex" => of(Family::Hash, RUBY),
        "sh" | "bash" | "zsh" | "fish" | "shell" | "console" | "dockerfile" | "make"
        | "makefile" => of(Family::Shell, SHELL),
        "yaml" | "yml" | "toml" | "conf" | "ini" | "env" | "json" | "jsonc" | "json5" | "css"
        | "scss" => of(Family::Data, VALUES),
        "sql" | "lua" | "haskell" | "hs" | "elm" => of(Family::Dash, DASHED),
        "html" | "xml" | "svg" => of(Family::Markup, ""),
        "" | "text" | "txt" | "md" | "markdown" | "plain" | "log" | "output" => {
            of(Family::Plain, "")
        }
        _ => of(Family::Slash, BRACES),
    }
}

const DIFF: Lang = Lang {
    family: Family::Diff,
    keys: "",
};

/// A line of a diff: what was added, taken away, or tells where it is.
pub fn change(words: &str) -> Style {
    whole(words, DIFF)
}

/// The color of a whole line: remarks step back, changes stand out.
pub fn whole(words: &str, lang: Lang) -> Style {
    let begins = |mark: &str| words.starts_with(mark);
    match lang.family {
        Family::Diff if begins("+") => Style::GOOD,
        Family::Diff if begins("-") => Style::BAD,
        Family::Diff if begins("@@") || begins("diff ") || begins("index ") => Style::MUTED,
        // Inside of a longer remark.
        Family::Slash if words == "*" || begins("* ") || begins("*/") => Style::MUTED,
        _ => Style::PLAIN,
    }
}

type Span = (usize, usize, Style);

struct Scan<'a> {
    words: &'a str,
    lang: Lang,
    at: usize,
    /// The next word of a shell is a program.
    program: bool,
    out: Vec<Span>,
}

fn letter(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_' || !b.is_ascii()
}

impl Scan<'_> {
    fn byte(&self, at: usize) -> u8 {
        self.words.as_bytes().get(at).copied().unwrap_or(b' ')
    }

    fn rest(&self) -> &str {
        self.words.get(self.at..).unwrap_or_default()
    }

    /// The end of the bytes from here on that are all like this.
    fn run(&self, from: usize, like: impl Fn(u8) -> bool) -> usize {
        let rest = self.words.as_bytes().get(from..).unwrap_or_default();
        let count = rest.iter().take_while(|b| like(**b)).count();
        from.saturating_add(count)
    }

    fn push(&mut self, to: usize, style: Style) {
        if style != Style::PLAIN && to > self.at {
            self.out.push((self.at, to, style));
        }
        self.at = to.max(self.at.saturating_add(1));
    }

    /// The end of a remark that begins here.
    fn remark(&self) -> Option<usize> {
        let begins = |mark: &str| self.rest().starts_with(mark);
        let before = self.at.checked_sub(1).map_or(b' ', |at| self.byte(at));
        let free = before.is_ascii_whitespace();
        let all = self.words.len();
        let until = |mark: &str| {
            let found = self.rest().find(mark);
            found.map_or(all, |n| {
                self.at.saturating_add(n).saturating_add(mark.len())
            })
        };
        match self.lang.family {
            Family::Slash if begins("//") => Some(all),
            Family::Slash | Family::Data if begins("/*") => Some(until("*/")),
            Family::Data if free && begins("//") => Some(all),
            Family::Hash | Family::Shell | Family::Data if free && begins("#") => Some(all),
            Family::Dash if begins("--") => Some(all),
            Family::Markup if begins("<!--") => Some(until("-->")),
            _ => None,
        }
    }

    /// The end of the text in quotes that begins here. An apostrophe needs
    /// its other half, and that close by where one may also be a lifetime.
    fn quoted(&self, mark: u8) -> Option<usize> {
        let mut at = self.at.saturating_add(1);
        for _ in 0..self.words.len() {
            let b = *self.words.as_bytes().get(at)?;
            let next = at.saturating_add(1);
            if b == mark {
                return Some(next).filter(|end| self.whole_quote(mark, *end));
            }
            let skip = b == b'\\' && self.byte(next).is_ascii();
            at = next.saturating_add(usize::from(skip));
        }
        None
    }

    /// In Rust an apostrophe may also begin a lifetime, so it holds one
    /// character or one that is written with a backslash.
    fn whole_quote(&self, mark: u8, end: usize) -> bool {
        if mark != b'\'' || self.lang.keys != RUST {
            return true;
        }
        let from = self.at.saturating_add(1);
        let inner = self.words.get(from..end.saturating_sub(1));
        inner.is_some_and(|w| w.starts_with('\\') || w.chars().count() == 1)
    }

    fn quote(&mut self, mark: u8) {
        let set = self.value();
        let end = self.quoted(mark);
        // The other half may be on another line, or on its way.
        let open = (mark != b'\'').then_some(self.words.len());
        let Some(end) = end.or(open) else {
            return self.push(self.at.saturating_add(1), Style::PLAIN);
        };
        let style = if self.names(end) {
            Style::KIND
        } else {
            Style::STRING
        };
        self.push(end, style);
        self.program &= set;
    }

    /// In data, whether what ends here is the name of what comes after it.
    fn names(&self, end: usize) -> bool {
        let after = self.run(end, |b| b == b' ');
        self.lang.family == Family::Data && matches!(self.byte(after), b':' | b'=')
    }

    /// What begins here is what a name is set to, so the program comes after.
    fn value(&self) -> bool {
        self.at
            .checked_sub(1)
            .is_some_and(|at| self.byte(at) == b'=')
    }

    fn number(&mut self) {
        let set = self.value();
        let end = self.run(self.at, |b| {
            b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.') || !b.is_ascii()
        });
        // `1..5` is a range of two numbers.
        let words = self.words.get(self.at..end).unwrap_or_default();
        let range = words.find("..").filter(|n| *n > 0);
        let end = range.map_or(end, |n| self.at.saturating_add(n));
        self.push(end, Style::NUMBER);
        self.program &= set;
    }

    fn word(&mut self) {
        let shell = self.lang.family == Family::Shell;
        let data = matches!(self.lang.family, Family::Data | Family::Markup);
        let end = self.run(self.at, |b| {
            letter(b) || b.is_ascii_digit() || (b == b'-' && (shell || data))
        });
        let word = self.words.get(self.at..end).unwrap_or_default();
        let before = self.at.checked_sub(1).map_or(b' ', |at| self.byte(at));
        let style = match self.lang.family {
            _ if before == b'.' && self.byte(end) != b'(' => Style::PLAIN,
            Family::Shell => self.program(word, end),
            Family::Markup if matches!(before, b'<' | b'/') => Style::KEY,
            Family::Markup if self.byte(end) == b'=' => Style::KIND,
            Family::Markup => Style::PLAIN,
            Family::Data if self.names(end) => Style::KIND,
            _ if self.known(word) => Style::KEY,
            Family::Data => Style::PLAIN,
            _ => self.named(word, end),
        };
        self.push(end, style);
    }

    fn known(&self, word: &str) -> bool {
        let any = self.lang.family == Family::Dash;
        let same = |key: &str| key == word || (any && key.eq_ignore_ascii_case(word));
        self.lang.keys.split(' ').any(same)
    }

    /// A type begins with a capital letter, a call ends in a bracket.
    fn named(&self, word: &str, end: usize) -> Style {
        let first = word.bytes().next().is_some_and(|b| b.is_ascii_uppercase());
        let small = word.bytes().any(|b| b.is_ascii_lowercase());
        let next = (self.byte(end), self.byte(end.saturating_add(1)));
        let bytes = word.trim_start_matches(['u', 'i', 'f']);
        let size = word.len() == bytes.len().saturating_add(1)
            && matches!(bytes, "8" | "16" | "32" | "64" | "128" | "size");
        if matches!(next, (b'(', _) | (b'!', b'(' | b'[' | b'{')) {
            Style::CALL
        } else if (first && small)
            || size
            || matches!(word, "str" | "bool" | "int" | "string" | "number")
        {
            Style::KIND
        } else {
            Style::PLAIN
        }
    }

    /// The first word of a command, unless it sets something for it.
    fn program(&mut self, word: &str, end: usize) -> Style {
        let sets = self.byte(end) == b'=';
        let flag = word.starts_with('-');
        let first = self.program && !sets && !flag;
        let known = self.known(word);
        self.program = known || (self.program && sets);
        match (first, known) {
            (true, true) => Style::KEY,
            (true, false) => Style::CALL,
            _ => Style::PLAIN,
        }
    }

    /// `$NAME`, `${NAME:-3000}`, `$1`.
    fn variable(&mut self) {
        let set = self.value();
        let next = self.at.saturating_add(1);
        let end = if self.byte(next) == b'{' {
            let close = self.run(next, |b| b != b'}');
            close.saturating_add(1).min(self.words.len())
        } else {
            self.run(next, |b| {
                letter(b) || b.is_ascii_digit() || matches!(b, b'@' | b'?')
            })
        };
        self.push(end, Style::KIND);
        self.program &= set;
    }

    fn step(&mut self) {
        if let Some(end) = self.remark() {
            return self.push(end, Style::MUTED);
        }
        let shell = self.lang.family == Family::Shell;
        let tag = self.lang.family == Family::Markup;
        match self.byte(self.at) {
            b @ (b'"' | b'\'' | b'`') if !(shell && b == b'`') => {
                if !tag || self.at.checked_sub(1).is_some_and(|n| self.byte(n) == b'=') {
                    self.quote(b);
                } else {
                    self.push(self.at.saturating_add(1), Style::PLAIN);
                }
            }
            b'$' if shell => self.variable(),
            b if b.is_ascii_digit() => self.number(),
            b if letter(b) => self.word(),
            b => {
                self.program |= matches!(b, b'|' | b'&' | b';' | b'(' | b'`');
                self.push(self.at.saturating_add(1), Style::PLAIN);
            }
        }
    }
}

fn spans(words: &str, lang: Lang) -> Vec<Span> {
    let mut scan = Scan {
        words,
        lang,
        at: 0,
        program: true,
        out: Vec::new(),
    };
    if matches!(lang.family, Family::Plain | Family::Diff) {
        return scan.out;
    }
    // Every step takes at least one byte.
    while scan.at < words.len() {
        scan.step();
    }
    scan.out
}

/// Cuts the pieces of the line `from..to` where its colors change.
pub fn color(text: &str, run: Vec<Piece>, (from, to): (usize, usize), lang: Lang) -> Vec<Piece> {
    let found = spans(part(text, from, to), lang);
    if found.is_empty() {
        return run;
    }
    let whole = |(a, b, style): Span| (from.saturating_add(a), from.saturating_add(b), style);
    let mut spans = found.into_iter().map(whole).peekable();
    let mut out = Vec::new();
    for piece in run {
        if piece.show != Show::Source {
            out.push(piece);
            continue;
        }
        let (mut at, end) = (large(piece.from), large(piece.to));
        while at < end {
            while spans.next_if(|(_, to, _)| *to <= at).is_some() {}
            let next = spans.peek().copied().filter(|(first, _, _)| *first < end);
            let (stop, style) = match next {
                Some((first, _, _)) if first > at => (first, piece.style),
                Some((_, last, style)) => (last.min(end), style),
                None => (end, piece.style),
            };
            out.push(Piece {
                from: small(at),
                to: small(stop),
                style,
                ..piece
            });
            at = stop;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The words that have a color, each with the first letter of its name.
    fn shown(name: &str, words: &str) -> String {
        let run = vec![Piece::source(0, words.len(), Style::PLAIN)];
        let run = color(words, run, (0, words.len()), lang(name));
        let all: String = run.iter().map(|p| p.words(words)).collect();
        assert_eq!(all, words);
        let named = |style: Style| match style {
            Style::KEY => Some('k'),
            Style::STRING => Some('s'),
            Style::NUMBER => Some('n'),
            Style::KIND => Some('t'),
            Style::CALL => Some('c'),
            Style::MUTED => Some('m'),
            _ => None,
        };
        let parts = run
            .iter()
            .filter_map(|p| Some(format!("{}:{}", named(p.style)?, p.words(words))));
        parts.collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn common_languages_have_colors() {
        for (name, words, colors) in [
            (
                "rust",
                "let mut draft = TextEdit::new(saved.text, 0..5); // 'x",
                "k:let k:mut t:TextEdit c:new n:0 n:5 m:// 'x",
            ),
            (
                "rust",
                "fn a<'a>(b: &'a str) -> u16 { '\\'' }",
                "k:fn t:str t:u16 s:'\\''",
            ),
            (
                "ts",
                "const port = Number(process.env.PORT ?? 3000);",
                "k:const c:Number n:3000",
            ),
            (
                "js",
                "throw new Error(\"no \\\" port\") /* why */;",
                "k:throw k:new c:Error s:\"no \\\" port\" m:/* why */",
            ),
            (
                "sh",
                "PORT=\"${PORT:-3000}\" npm start | wc -l # count",
                "s:\"${PORT:-3000}\" c:npm c:wc m:# count",
            ),
            ("sh", "if test $A; then", "k:if c:test t:$A k:then"),
            (
                "json",
                "{ \"port\": 3000, \"on\": true, \"a\": \"b\" }",
                "t:\"port\" n:3000 t:\"on\" k:true t:\"a\" s:\"b\"",
            ),
            ("yaml", "max-age: 5 # days", "t:max-age n:5 m:# days"),
            (
                "sql",
                "SELECT id FROM orders -- all",
                "k:SELECT k:FROM m:-- all",
            ),
            (
                "py",
                "def port(self): return 'x' # 日本",
                "k:def c:port k:self k:return s:'x' m:# 日本",
            ),
            ("html", "<a href=\"x\">it's</a>", "k:a t:href s:\"x\" k:a"),
            ("text", "let it be \"plain\" 5", ""),
        ] {
            assert_eq!(shown(name, words), colors, "{words}");
        }
    }

    #[test]
    fn any_bytes_are_taken_as_they_are() {
        let odd = "\\日\"\\日'\\'`${ü 'é5é 1..2.3..= <!-- /* -- # $ \u{301}\"\\";
        for name in ["rust", "sh", "json", "sql", "html", "py", "css", "go", "?"] {
            for (at, _) in odd.char_indices() {
                shown(name, odd.get(at..).unwrap_or_default());
                shown(name, odd.get(..at).unwrap_or_default());
            }
        }
    }
}
