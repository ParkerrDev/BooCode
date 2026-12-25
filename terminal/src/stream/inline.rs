//! Marks inside a paragraph: bold, italic, code, links and the like.
use super::{
    clean::steers,
    doc::{Piece, Show, Style, part, small},
};

/// Marks inside marks go this deep.
const DEEPEST: usize = 6;
/// A link is looked for in this many bytes.
const LINK_REACH: usize = 4096;

/// Kinds of marks that have no end in the rest of a paragraph, so that they
/// are looked for once.
#[derive(Default)]
struct Dead {
    ticks: u32,
    marks: u32,
}

impl Dead {
    fn bit(mark: u8, count: usize) -> u32 {
        let group = match mark {
            b'*' => 0,
            b'_' => 4,
            _ => 8,
        };
        1_u32
            .checked_shl(
                u32::try_from(count.min(3))
                    .unwrap_or(3)
                    .saturating_add(group),
            )
            .unwrap_or_default()
    }
}

pub struct Inline<'a> {
    pub text: &'a str,
    pub out: &'a mut Vec<Piece>,
    pub links: &'a mut Vec<String>,
    /// The end of the text when more of it is on its way. A mark without an
    /// end there is taken as open, so the words do not jump when it ends.
    pub open: Option<usize>,
    /// The paragraph is in a quote, so its lines begin with a mark.
    pub quoted: bool,
}

/// Where the words before a mark end, where the next begin and where to look
/// on.
type Next = Option<(usize, usize)>;

impl Inline<'_> {
    fn byte(&self, at: usize) -> u8 {
        self.text.as_bytes().get(at).copied().unwrap_or(b' ')
    }

    /// The same, for looking back.
    fn before(&self, at: usize) -> u8 {
        at.checked_sub(1).map_or(b' ', |at| self.byte(at))
    }

    /// How often the byte repeats from here.
    fn count(&self, at: usize, to: usize) -> usize {
        let first = self.byte(at);
        let bytes = self.text.as_bytes().get(at..to).unwrap_or_default();
        bytes.iter().take_while(|b| **b == first).count()
    }

    pub fn read(&mut self, (from, to): (usize, usize), look: (Style, u32), depth: usize) {
        let mut dead = Dead::default();
        let (mut plain, mut at) = (from, from);
        while at < to {
            let found = match self.byte(at) {
                b'\\' => self.escape((plain, at, to), look),
                b'`' => Some(self.code((plain, at, to), look, &mut dead)),
                b'*' | b'_' | b'~' if depth < DEEPEST => {
                    self.mark((plain, at, to), look, (depth, &mut dead))
                }
                b'[' if look.1 == 0 => self.link((plain, at, at, to), look, depth),
                b'!' if look.1 == 0 && self.byte(at.saturating_add(1)) == b'[' => {
                    self.link((plain, at, at.saturating_add(1), to), look, depth)
                }
                b'<' => self.tag((plain, at, to), look),
                b'h' if look.1 == 0 => self.address((plain, at, to), look),
                b'&' => self.entity((plain, at, to), look),
                _ => None,
            };
            (plain, at) = found.unwrap_or((plain, at.saturating_add(1)));
        }
        self.words(plain, to, look);
    }

    /// Plain words. A line break in the source is a space on the screen.
    fn words(&mut self, from: usize, to: usize, (style, link): (Style, u32)) {
        let mut at = from;
        while at < to {
            let rest = part(self.text, at, to);
            let stop = rest.find('\n').map_or(to, |n| at.saturating_add(n));
            let last = stop == to;
            let kept = if last {
                rest
            } else {
                part(self.text, at, stop).trim_end()
            };
            let hard = !last && stop.saturating_sub(at.saturating_add(kept.len())) >= 2;
            if !kept.is_empty() {
                let end = at.saturating_add(kept.len());
                self.out.push(Piece {
                    link,
                    ..Piece::source(at, end, style)
                });
            }
            if last {
                break;
            }
            let next = self.margin(stop.saturating_add(1), to);
            let show = if hard {
                Show::Break
            } else {
                Show::Fill(' ', 1)
            };
            self.out.push(Piece {
                show,
                link,
                ..Piece::source(stop, next, style)
            });
            at = next;
        }
    }

    /// Past the spaces and quote marks a line begins with.
    fn margin(&self, from: usize, to: usize) -> usize {
        let rest = part(self.text, from, to).bytes();
        let quoted = self.quoted;
        let skip = rest.take_while(|b| matches!(b, b' ' | b'\t') || (quoted && *b == b'>'));
        from.saturating_add(skip.count())
    }

    fn escape(&mut self, (plain, at, to): (usize, usize, usize), look: (Style, u32)) -> Next {
        let next = at.saturating_add(1);
        let c = self.byte(next);
        if next < to && c.is_ascii_punctuation() {
            self.words(plain, at, look);
            return Some((next, next.saturating_add(1)));
        }
        if next < to && c == b'\n' {
            self.words(plain, at, look);
            let after = self.margin(next.saturating_add(1), to);
            self.out.push(Piece {
                show: Show::Break,
                ..Piece::source(at, after, look.0)
            });
            return Some((after, after));
        }
        None
    }

    fn code(
        &mut self,
        (plain, at, to): (usize, usize, usize),
        look: (Style, u32),
        dead: &mut Dead,
    ) -> (usize, usize) {
        let count = self.count(at, to);
        let from = at.saturating_add(count);
        let bit = 1_u32
            .checked_shl(u32::try_from(count).unwrap_or(31))
            .unwrap_or(0);
        let mut close = None;
        let mut look_at = if dead.ticks & bit == 0 { from } else { to };
        while let Some(n) = part(self.text, look_at, to).find('`') {
            let tick = look_at.saturating_add(n);
            let run = self.count(tick, to);
            look_at = tick.saturating_add(run);
            if run == count {
                close = Some((tick, look_at));
                break;
            }
        }
        if close.is_none() {
            dead.ticks |= bit;
        }
        let open = self.open == Some(to) && from <= to;
        let Some((end, next)) = close.or(open.then_some((to, to))) else {
            return (plain, from);
        };
        self.words(plain, at, look);
        let inner = part(self.text, from, end);
        let pad = inner.starts_with(' ') && inner.ends_with(' ') && !inner.trim().is_empty();
        let pad = usize::from(pad);
        let (first, last) = (from.saturating_add(pad), end.saturating_sub(pad));
        self.words(first, last, (look.0.and(Style::CODE), look.1));
        (next, next)
    }

    /// Bold, italic and struck words.
    fn mark(
        &mut self,
        (plain, at, to): (usize, usize, usize),
        look: (Style, u32),
        (depth, dead): (usize, &mut Dead),
    ) -> Next {
        let mark = self.byte(at);
        let count = self.count(at, to);
        let from = at.saturating_add(count);
        let keep = Some((plain, from));
        let style = match (mark, count) {
            (b'~', 2) => Style::STRUCK,
            (b'*' | b'_', 1) => Style::ITALIC,
            (b'*' | b'_', 2) => Style::BOLD,
            (b'*' | b'_', 3) => Style::BOLD.and(Style::ITALIC),
            _ => return keep,
        };
        let (left, right) = (self.before(at), self.byte(from));
        let inside = left.is_ascii_alphanumeric() || !left.is_ascii();
        if from < to && (right.is_ascii_whitespace() || (mark == b'_' && inside)) {
            return keep;
        }
        if inside && right.is_ascii_punctuation() && mark == b'*' {
            return keep;
        }
        let bit = Dead::bit(mark, count);
        let close = if dead.marks & bit == 0 {
            self.close((mark, count), from, to)
        } else {
            None
        };
        if close.is_none() {
            dead.marks |= bit;
        }
        let open = self.open == Some(to) && (count > 1 || !inside);
        let Some(end) = close.or(open.then_some(to)) else {
            return keep;
        };
        self.words(plain, at, look);
        self.read(
            (from, end),
            (look.0.and(style), look.1),
            depth.saturating_add(1),
        );
        let next = end.saturating_add(count).min(to);
        Some((next, next))
    }

    /// Where the words between two marks end.
    fn close(&self, (mark, count): (u8, usize), from: usize, to: usize) -> Option<usize> {
        let mut at = from;
        while at < to {
            let byte = self.byte(at);
            if byte == b'\\' {
                at = at.saturating_add(2);
                continue;
            }
            if byte != mark && byte != b'`' {
                at = at.saturating_add(1);
                continue;
            }
            let run = self.count(at, to);
            let next = at.saturating_add(run);
            if byte == b'`' {
                at = self.skip_code(next, run, to);
                continue;
            }
            let ends = !self.before(at).is_ascii_whitespace() && at > from;
            let after = self.byte(next);
            let word = mark == b'_' && next < to && after.is_ascii_alphanumeric();
            if ends && !word && (run == count || run >= 3) {
                return Some(next.saturating_sub(count));
            }
            at = next;
        }
        None
    }

    /// Past code that begins here, or no further when it has no end.
    fn skip_code(&self, from: usize, ticks: usize, to: usize) -> usize {
        let mut at = from;
        while let Some(n) = part(self.text, at, to).find('`') {
            let tick = at.saturating_add(n);
            let run = self.count(tick, to);
            at = tick.saturating_add(run);
            if run == ticks {
                return at;
            }
        }
        from
    }

    /// `[words](target)`, and pictures, of which the words stay.
    fn link(
        &mut self,
        (plain, at, bracket, to): (usize, usize, usize, usize),
        look: (Style, u32),
        depth: usize,
    ) -> Next {
        let from = bracket.saturating_add(1);
        let limit = to.min(from.saturating_add(LINK_REACH));
        let close = self.pair((b'[', b']'), from, limit)?;
        let paren = close.saturating_add(1);
        if paren >= to || self.byte(paren) != b'(' {
            return None;
        }
        let first = paren.saturating_add(1);
        let limit = to.min(first.saturating_add(LINK_REACH));
        let end = self.pair((b'(', b')'), first, limit);
        if end.is_none() && self.open != Some(to) {
            return None;
        }
        let target = part(self.text, first, end.unwrap_or(first)).trim();
        let target = match target.strip_prefix('<') {
            Some(rest) => rest.split('>').next().unwrap_or_default(),
            None => target.split([' ', '\n']).next().unwrap_or_default(),
        };
        let (target, named) = (target.to_owned(), close > from);
        self.words(plain, at, look);
        let link = self.target(target);
        let style = look.0.and(Style::LINK);
        if named {
            self.read((from, close), (style, link), depth.saturating_add(1));
        } else {
            self.words(first, end.unwrap_or(first), (style, link));
        }
        let next = end.map_or(to, |end| end.saturating_add(1));
        Some((next, next))
    }

    fn target(&mut self, target: String) -> u32 {
        if target.is_empty() {
            // Not there yet: it looks like a link and leads nowhere.
            return u32::MAX;
        }
        self.links.push(target);
        small(self.links.len())
    }

    /// The end of a pair that was opened before `from`.
    fn pair(&self, (open, close): (u8, u8), from: usize, to: usize) -> Option<usize> {
        let (mut at, mut deep) = (from, 0_usize);
        while at < to {
            let byte = self.byte(at);
            if byte == b'\\' {
                at = at.saturating_add(1);
            } else if byte == open {
                deep = deep.saturating_add(1);
            } else if byte == close {
                if deep == 0 {
                    return Some(at);
                }
                deep = deep.saturating_sub(1);
            }
            at = at.saturating_add(1);
        }
        None
    }

    /// `<https://...>`, `<br>` and comments. Other tags stay as they are.
    fn tag(&mut self, (plain, at, to): (usize, usize, usize), look: (Style, u32)) -> Next {
        let from = at.saturating_add(1);
        let limit = to.min(from.saturating_add(LINK_REACH));
        let rest = part(self.text, from, limit);
        if rest.starts_with("!--") {
            let end = rest
                .find("-->")
                .map(|n| from.saturating_add(n).saturating_add(3))?;
            self.words(plain, at, look);
            return Some((end, end));
        }
        let size = rest.find(['>', ' ', '\n', '<'])?;
        let name = rest.get(..size).unwrap_or_default();
        let end = from.saturating_add(size);
        let next = part(self.text, end, limit).find('>');
        let next = end.saturating_add(next?).saturating_add(1);
        if name.trim_end_matches('/').eq_ignore_ascii_case("br") {
            self.words(plain, at, look);
            self.out.push(Piece {
                show: Show::Break,
                ..Piece::source(at, next, look.0)
            });
            return Some((next, next));
        }
        let web = name.starts_with("http://") || name.starts_with("https://");
        if look.1 != 0 || !(web || name.starts_with("mailto:")) || self.byte(end) != b'>' {
            return None;
        }
        self.words(plain, at, look);
        let link = self.target(name.to_owned());
        self.words(from, end, (look.0.and(Style::LINK), link));
        Some((next, next))
    }

    /// An address in the middle of the words.
    fn address(&mut self, (plain, at, to): (usize, usize, usize), look: (Style, u32)) -> Next {
        let rest = part(self.text, at, to.min(at.saturating_add(LINK_REACH)));
        let left = self.before(at);
        let scheme = ["https://", "http://"]
            .iter()
            .find(|s| rest.starts_with(**s))?;
        if left.is_ascii_alphanumeric() {
            return None;
        }
        let stop = |c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '`' | '|');
        let mut url = rest.split(stop).next().unwrap_or_default();
        while let Some(last) = url.chars().last() {
            let opened = url.matches('(').count() >= url.matches(')').count();
            let word = !matches!(
                last,
                '.' | ',' | ':' | ';' | '!' | '?' | '\'' | '*' | '_' | '~' | ']' | ')'
            );
            if word || (last == ')' && opened) {
                break;
            }
            url = url.get(..url.len().saturating_sub(1)).unwrap_or_default();
        }
        if url.len() <= scheme.len() {
            return None;
        }
        let end = at.saturating_add(url.len());
        let url = url.to_owned();
        self.words(plain, at, look);
        let link = self.target(url);
        self.words(at, end, (look.0.and(Style::LINK), link));
        Some((end, end))
    }

    fn entity(&mut self, (plain, at, to): (usize, usize, usize), look: (Style, u32)) -> Next {
        let rest = part(self.text, at.saturating_add(1), to);
        let size = rest.bytes().take(10).position(|b| b == b';')?;
        let c = match rest.get(..size)? {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            "nbsp" => '\u{a0}',
            number => {
                let number = number.strip_prefix('#')?;
                let code = match number.strip_prefix(['x', 'X']) {
                    Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                    None => number.parse().ok()?,
                };
                char::from_u32(code).filter(|c| !steers(*c) && *c != '\n' && *c != '\t')?
            }
        };
        self.words(plain, at, look);
        let end = at.saturating_add(size).saturating_add(2);
        self.out.push(Piece {
            link: look.1,
            ..Piece::fill(c, 1, look.0).over(at, end)
        });
        Some((end, end))
    }
}
