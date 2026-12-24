//! Finds text by the words typed: in any order, in part, and with a slip.

/// How much of a long text is compared letter by letter. Whole words and parts
/// of words are found anywhere in it.
const NEAR: usize = 16 * 1024;
/// More words than this are not read, so one paste cannot stall a search.
const WORDS: usize = 12;

/// The words of a query, ready to be compared.
#[must_use]
pub fn words(query: &str) -> Vec<String> {
    query
        .split_whitespace()
        .take(WORDS)
        .map(str::to_lowercase)
        .collect()
}

/// How far `text` is from holding every word, or nothing when it does not.
/// Zero is the words as typed. `text` is already lowercase.
#[must_use]
pub fn distance(words: &[String], text: &str) -> Option<u32> {
    let mut far = 0_u32;
    for word in words {
        far = far.saturating_add(one(word, text)?);
    }
    if words.len() > 1 && !text.contains(&words.join(" ")) {
        far = far.saturating_add(1);
    }
    Some(far)
}

fn one(word: &str, text: &str) -> Option<u32> {
    if let Some(at) = text.find(word) {
        let starts = text
            .get(..at)
            .and_then(|before| before.chars().next_back())
            .is_none_or(|c| !c.is_alphanumeric());
        return Some(if starts { 0 } else { 2 });
    }
    let allowed = match word.chars().count() {
        0..=3 => return None,
        4..=7 => 1,
        _ => 2,
    };
    let wanted: Vec<char> = word.chars().take(48).collect();
    let end = text.floor_char_boundary(NEAR.min(text.len()));
    text.get(..end)?
        .split(|c: char| !c.is_alphanumeric())
        .filter_map(|found| slips(&wanted, found, allowed))
        .min()
        .map(|n| n.saturating_mul(4))
}

/// The slips between a typed word and the start of a found one: a letter that
/// is wrong, missing, extra or swapped with the next.
fn slips(wanted: &[char], found: &str, allowed: u32) -> Option<u32> {
    let room = usize::try_from(allowed).unwrap_or(0);
    let found: Vec<char> = found
        .chars()
        .take(wanted.len().saturating_add(room))
        .collect();
    if found.len().saturating_add(room) < wanted.len() || wanted.first() != found.first() {
        return None;
    }
    let width = found.len().saturating_add(1);
    let mut before: Vec<u32> = vec![0; width];
    let mut last: Vec<u32> = (0..).take(width).collect();
    for (i, letter) in wanted.iter().enumerate() {
        let mut next = vec![u32::try_from(i).ok()?.saturating_add(1)];
        for (j, other) in found.iter().enumerate() {
            let swap = last.get(j)?.saturating_add(u32::from(letter != other));
            let edge = last
                .get(j.saturating_add(1))?
                .min(next.get(j)?)
                .saturating_add(1);
            let mut best = swap.min(edge);
            let turned = i > 0
                && j > 0
                && wanted.get(i.saturating_sub(1)) == Some(other)
                && found.get(j.saturating_sub(1)) == Some(letter);
            if turned {
                best = best.min(before.get(j.saturating_sub(1))?.saturating_add(1));
            }
            next.push(best);
        }
        before = std::mem::replace(&mut last, next);
    }
    // What the found word goes on with is not a slip: it is still being typed.
    last.into_iter().min().filter(|n| *n <= allowed)
}

/// Keeps what matches, best first. What matches equally keeps its order.
pub fn rank<T>(items: impl IntoIterator<Item = (u32, T)>) -> Vec<T> {
    let mut found: Vec<(u32, T)> = items.into_iter().collect();
    found.sort_by_key(|(far, _)| *far);
    found.into_iter().map(|(_, item)| item).collect()
}

#[cfg(test)]
mod tests {
    use super::{distance, words};

    fn far(query: &str, text: &str) -> Option<u32> {
        distance(&words(query), &text.to_lowercase())
    }

    #[test]
    fn words_match_in_any_order_in_part_and_with_a_slip() {
        let text = "Fix the parser's error messages in main.rs";
        assert_eq!(far("parser", text), Some(0));
        assert!(far("messages parser", text).is_some());
        assert!(far("pars mess", text).is_some());
        assert!(far("parsre", text) > far("parser", text));
        assert!(far("mesages", text).is_some());
        assert_eq!(far("compiler", text), None);
        assert_eq!(far("parser compiler", text), None);
        assert_eq!(far("fxi", text), None, "short words are taken as typed");
        assert_eq!(far("", text), Some(0));
    }

    #[test]
    fn the_words_as_typed_come_first() {
        let near = far("dark theme", "a dark theme please");
        assert!(near < far("dark theme", "theme it dark"));
        assert!(near < far("dark theme", "darken the themes"));
    }
}
