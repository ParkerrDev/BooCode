//! Logging through a sink the binary provides, so the library never prints.
//!
//! Callers pass method names, sizes and timings only: never message bodies
//! and never environment values.

use std::fmt;

/// Where log lines go.
pub type Sink = Box<dyn Fn(&str) + Send>;

/// A logger with a verbose switch.
pub struct Log {
    verbose: bool,
    sink: Sink,
}

impl fmt::Debug for Log {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Log")
            .field("verbose", &self.verbose)
            .finish_non_exhaustive()
    }
}

impl Log {
    /// A logger writing to `sink`.
    #[must_use]
    pub fn new(verbose: bool, sink: Sink) -> Self {
        Self { verbose, sink }
    }

    /// A logger that drops everything.
    #[must_use]
    pub fn quiet() -> Self {
        Self::new(false, Box::new(|_| {}))
    }

    /// A line shown only with `--verbose`.
    pub fn info(&self, args: fmt::Arguments<'_>) {
        if self.verbose {
            (self.sink)(&args.to_string());
        }
    }

    /// A line always shown.
    pub fn warn(&self, args: fmt::Arguments<'_>) {
        (self.sink)(&args.to_string());
    }
}
