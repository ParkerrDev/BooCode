//! Text on its way to a person.
//!
//! The core never prints. A command that has something to say says it to a
//! [`Say`], and the program, which is the only code that writes to standard
//! output or standard error, is the one that implements it over the terminal.
//! That keeps the words in step with what else is going on: a banner comes up
//! before the question that follows it, and whatever was said before a
//! command failed is still there to be seen, as it was when each line was
//! printed the moment it was known.
//!
//! A [`Report`] is the other implementation. It keeps the words as values, for
//! whoever wants to look at them afterwards.

/// Somewhere a command says what it has to say, as it says it.
pub trait Say {
    /// Text for standard output, exactly as given.
    fn out(&mut self, text: &str);

    /// Text for standard error, exactly as given.
    fn err(&mut self, text: &str);

    /// One line for standard output, ended for the caller.
    fn line(&mut self, line: impl AsRef<str>) {
        self.out(line.as_ref());
        self.out("\n");
    }

    /// One line for standard error, ended for the caller.
    fn err_line(&mut self, line: impl AsRef<str>) {
        self.err(line.as_ref());
        self.err("\n");
    }
}

/// What a command has said, on each of the two streams.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Report {
    out: String,
    err: String,
}

impl Report {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Everything said for standard output.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.out
    }

    /// Everything said for standard error.
    #[must_use]
    pub fn stderr(&self) -> &str {
        &self.err
    }

    /// Whether nothing at all was said, on either stream.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.out.is_empty() && self.err.is_empty()
    }
}

impl Say for Report {
    fn out(&mut self, text: &str) {
        self.out.push_str(text);
    }

    fn err(&mut self, text: &str) {
        self.err.push_str(text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_ended_and_pushed_text_is_left_alone() {
        let mut report = Report::new();
        assert!(report.is_empty());
        report.line("first");
        report.out("no ending");
        report.line(format!(" until {}", "here"));
        report.line("");
        assert_eq!(report.as_str(), "first\nno ending until here\n\n");
    }

    #[test]
    fn the_two_streams_are_kept_apart() {
        let mut report = Report::new();
        report.line("for the output");
        report.err_line("for the errors");
        report.err("and more");
        assert_eq!(report.as_str(), "for the output\n");
        assert_eq!(report.stderr(), "for the errors\nand more");
        assert!(!report.is_empty());
    }
}
