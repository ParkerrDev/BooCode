//! `boocode sudo scrub`: a filter that takes the credential out of whatever passes
//! through it.
//!
//! The program reads standard input, hands it over here, and writes back what
//! comes out. Exit status 10 is the signal to a hook that something was found.

use crate::scrub::{self, Scrubber};
use crate::{audit, config, store};

/// What the filter has to say about its input.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Filtered {
    /// What goes to standard output: the input with the credential taken out,
    /// or the input as it came where there is no credential to take out, or
    /// nothing at all when only detection was asked for.
    pub output: Vec<u8>,
    /// What is said on standard error, a line each.
    pub notes: Vec<String>,
    /// Whether the credential, or part of it, turned up. The program exits
    /// with status 10 when it did.
    pub found: bool,
}

/// Filter `input`. `args` may carry `--paranoid` (also look for partial
/// matches, which are reported and not redacted) and `--detect` (write
/// nothing to standard output, only report).
///
/// # Errors
///
/// Fails when there is not enough memory to hold the redacted text.
pub fn run(args: &[String], input: Vec<u8>) -> Result<Filtered, scrub::Error> {
    let paranoid = args.iter().any(|a| a == "--paranoid");
    let detect_only = args.iter().any(|a| a == "--detect");

    // Not set up, or no credential to look for: pass the text through
    // untouched rather than eating it.
    let Ok(cfg) = config::Config::load() else {
        return Ok(passed_through(input));
    };
    let Ok(secret) = store::load_configured(&cfg) else {
        return Ok(passed_through(input));
    };

    let scrubber = Scrubber::new(&secret);
    let (clean, hits) = scrubber.scrub(&input)?;
    let near = if paranoid {
        scrubber
            .paranoid_hits(&input, scrub::DEFAULT_PARANOID_WINDOW)
            .len()
    } else {
        0
    };

    let mut notes = Vec::new();
    if hits > 0 {
        notes.push(format!(
            "BooCode: redacted {hits} occurrence(s) of the stored credential from this text"
        ));
        audit::event("scrub", &format!("redacted {hits} occurrences"));
    }
    if near > 0 {
        notes.push(format!(
            "BooCode: {near} partial match(es) of the credential also present (not redacted; \
             a partial match has no well-defined extent)"
        ));
    }
    Ok(Filtered {
        output: if detect_only { Vec::new() } else { clean },
        found: hits > 0 || near > 0,
        notes,
    })
}

/// The input, unchanged, with nothing to report.
fn passed_through(input: Vec<u8>) -> Filtered {
    Filtered {
        output: input,
        ..Filtered::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing;

    fn args(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| (*w).to_string()).collect()
    }

    #[test]
    fn with_nothing_set_up_the_text_passes_through_even_when_only_detection_was_asked() {
        testing::sandbox(|_| {
            for flags in [&[][..], &["--detect"], &["--paranoid"]] {
                let filtered = run(&args(flags), b"nothing to find here".to_vec()).unwrap();
                assert_eq!(filtered.output, b"nothing to find here");
                assert_eq!(filtered.notes, Vec::<String>::new());
                assert!(!filtered.found);
            }
        });
    }

    #[test]
    fn the_credential_is_taken_out_and_the_exit_status_says_it_was_there() {
        testing::sandbox(|home| {
            home.store_credential("a-credential-worth-hiding");
            let input = b"login with a-credential-worth-hiding now\n".to_vec();
            let filtered = run(&[], input.clone()).unwrap();
            assert!(filtered.found);
            assert_eq!(filtered.output.len(), input.len());
            assert!(!String::from_utf8_lossy(&filtered.output).contains("worth-hiding"));
            assert_eq!(
                filtered.notes,
                ["BooCode: redacted 1 occurrence(s) of the stored credential from this text"]
            );

            let detected = run(&args(&["--detect"]), input).unwrap();
            assert!(detected.found);
            assert_eq!(detected.output, Vec::<u8>::new());
        });
    }

    #[test]
    fn text_without_it_comes_through_unchanged_and_clean() {
        testing::sandbox(|home| {
            home.store_credential("a-credential-worth-hiding");
            let filtered = run(&[], b"ordinary output\n".to_vec()).unwrap();
            assert_eq!(filtered.output, b"ordinary output\n");
            assert_eq!(filtered.notes, Vec::<String>::new());
            assert!(!filtered.found);
        });
    }

    #[test]
    fn a_partial_match_is_reported_when_asked_for_and_not_redacted() {
        testing::sandbox(|home| {
            home.store_credential("a-credential-worth-hiding");
            // Eight credential bytes in a row, and not the whole of it.
            let input = b"half of it: a-creden".to_vec();
            let quiet = run(&[], input.clone()).unwrap();
            assert!(!quiet.found);

            let filtered = run(&args(&["--paranoid"]), input.clone()).unwrap();
            assert!(filtered.found);
            assert_eq!(filtered.output, input);
            assert_eq!(filtered.notes.len(), 1);
            assert!(filtered.notes[0].starts_with("BooCode: 1 partial match(es) of the credential"));
        });
    }
}
