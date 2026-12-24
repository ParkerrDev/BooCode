//! The other computer shows only the end of an answer while it is written.
//! This finds what is new in each look.

#[derive(Default)]
pub struct Words(String);

impl Words {
    /// What follows the words from last time. A gap is marked.
    pub fn next(&mut self, now: &str) -> String {
        let before = std::mem::replace(&mut self.0, now.to_owned());
        if before.is_empty() {
            return now.to_owned();
        }
        // The longest end of the old words that starts the new ones.
        let starts = std::iter::once(0).chain(before.char_indices().map(|(at, _)| at));
        for at in starts {
            if let Some(rest) = before.get(at..).and_then(|end| now.strip_prefix(end))
                && at < before.len()
            {
                return rest.to_owned();
            }
        }
        if now.is_empty() {
            self.0 = before;
            return String::new();
        }
        format!("\n\n…\n\n{now}")
    }
}

#[cfg(test)]
mod tests {
    use super::Words;

    #[test]
    fn only_new_words_are_told() {
        let mut words = Words::default();
        assert_eq!(words.next("Hello"), "Hello");
        assert_eq!(words.next("Hello wörld"), " wörld");
        assert_eq!(words.next("wörld, how are you"), ", how are you");
        assert_eq!(words.next("wörld, how are you"), "");
        assert_eq!(words.next(""), "");
        assert_eq!(words.next("wörld, how are you?"), "?");
        assert_eq!(words.next("Much later"), "\n\n…\n\nMuch later");
    }
}
