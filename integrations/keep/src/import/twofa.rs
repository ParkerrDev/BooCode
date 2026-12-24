//! Handing two-factor secrets to `twofa`, the program that keeps those. keep
//! has no place for one: whoever holds it can make every code to come.

use crate::wipe::{to_text, Parsed};
use boocode_sudo::util::run_capture;
use serde_json::{json, Value};
use zeroize::Zeroizing;

/// How long one account may take twofa, in seconds.
const PATIENCE: &str = "20";

/// Whether codes are passed on, and to what.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Codes {
    /// The person did not ask for it.
    Leave,
    /// They did, and twofa is not there.
    Missing,
    /// To this program.
    To(String),
}

impl Codes {
    /// As the person asked. A test never finds the real twofa.
    #[must_use]
    pub fn wanted(yes: bool) -> Self {
        if !yes {
            Self::Leave
        } else if cfg!(test) {
            Self::Missing
        } else {
            boocode_sudo::util::which("twofa").map_or(Self::Missing, Self::To)
        }
    }
}

/// Passes codes on, and stops asking a twofa that cannot take any.
pub struct Adder {
    codes: Codes,
    stopped: Option<String>,
}

impl Adder {
    #[must_use]
    pub fn new(codes: Codes) -> Self {
        Self {
            codes,
            stopped: None,
        }
    }

    /// Add the account whose secret is `code`.
    ///
    /// # Errors
    ///
    /// Why it was not added, in words with nothing of the secret in them.
    pub fn add(&mut self, code: &str, who: (&str, &str), sites: &[String]) -> Result<(), String> {
        const NOT: &str = "two-factor code not imported";
        let program = match &self.codes {
            Codes::Leave => return Err(NOT.into()),
            Codes::Missing => return Err(format!("{NOT}: twofa is not installed")),
            Codes::To(program) => program,
        };
        if let Some(why) = &self.stopped {
            return Err(format!("{NOT}: {why}"));
        }
        if sites.is_empty() {
            return Err(format!("{NOT}: the entry names no website to use it on"));
        }
        let Some(uri) = uri_of(code, who) else {
            return Err(format!("{NOT}: it is of a kind twofa does not make"));
        };
        let request = Parsed(json!({ "uri": uri.as_str(), "domains": sites }));
        match ask(program, &request) {
            Ok(()) => Ok(()),
            Err(Refused { why, all }) => {
                if all {
                    self.stopped = Some(why.clone());
                }
                Err(format!("{NOT}: {why}"))
            }
        }
    }
}

struct Refused {
    why: String,
    /// It would refuse the next one too.
    all: bool,
}

fn ask(program: &str, request: &Parsed) -> Result<(), Refused> {
    let broken = |why: &str| Refused {
        why: why.into(),
        all: true,
    };
    let line = to_text(&request.0).map_err(|_| broken("it could not be written"))?;
    let args = [PATIENCE, program, "agent", "add"];
    let out = run_capture("timeout", &args, Some(&line))
        .map_err(|_| broken("twofa could not be started"))?;
    if out.status == 124 {
        return Err(broken("twofa did not answer"));
    }
    let said: Value =
        serde_json::from_slice(&out.stdout).map_err(|_| broken("twofa gave no answer"))?;
    if said.get("ok").and_then(Value::as_bool) == Some(true) {
        return Ok(());
    }
    // twofa's words are not passed on: they could quote what it was given.
    let error = said.get("error").and_then(Value::as_str).unwrap_or("");
    Err(match error {
        "locked" => broken("twofa is locked. Unlock it and import again"),
        e if e.contains("already in the vault") => Refused {
            why: "twofa has that account already".into(),
            all: false,
        },
        _ => Refused {
            why: "twofa did not take it".into(),
            all: false,
        },
    })
}

/// The link for `code`: itself when it is one, and one made from the entry's
/// title and username when it is a bare secret.
fn uri_of(code: &str, (title, user): (&str, &str)) -> Option<Zeroizing<String>> {
    if code.contains("://") {
        let ours = code.starts_with("otpauth://");
        return ours.then(|| super::kept(code));
    }
    let mut secret = Zeroizing::new(String::with_capacity(code.len()));
    for c in code.chars().filter(|c| !" -=".contains(*c)) {
        let c = c.to_ascii_uppercase();
        if !(c.is_ascii_uppercase() || ('2'..='7').contains(&c)) {
            return None;
        }
        secret.push(c);
    }
    if secret.is_empty() {
        return None;
    }
    let title = percent(title);
    let user = percent(if user.is_empty() { "account" } else { user });
    Some(Zeroizing::new(format!(
        "otpauth://totp/{title}:{user}?secret={}&issuer={title}",
        secret.as_str()
    )))
}

fn percent(text: &str) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            out.push(char::from(byte));
        } else {
            // Writing to a string does not fail.
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bare_secret_becomes_a_link_and_a_link_stays() {
        let made = uri_of("jbsw y3dp ehpk 3pxp", ("My: Site", "a@b.c")).unwrap();
        assert_eq!(
            made.as_str(),
            "otpauth://totp/My%3A%20Site:a%40b.c?secret=JBSWY3DPEHPK3PXP&issuer=My%3A%20Site"
        );
        let link = "otpauth://totp/X:y?secret=JBSWY3DP&issuer=X&digits=8";
        assert_eq!(uri_of(link, ("a", "b")).unwrap().as_str(), link);
        assert!(uri_of("steam://ABCDEF", ("a", "b")).is_none());
        assert!(uri_of("not base32 !", ("a", "b")).is_none());
    }
}
