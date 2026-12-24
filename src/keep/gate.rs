//! The check every message passes on its way to a model and back. A saved
//! password is replaced by its name before anything is stored or sent.
use super::{Cleaned, Exposure, Keep};
use crate::{
    Error, Output, Result, Store, Tool, ToolState,
    notices::{Kind, Place},
};
use rusqlite::{Connection, OptionalExtension};
use std::cell::Cell;

/// Open when keep is not installed or the person turned the check off.
#[derive(Default)]
pub(crate) struct Gate {
    keep: Option<Keep>,
    /// The agent hands every tool result to keep before its model reads it,
    /// while this app still gets to see the original.
    covered: Cell<bool>,
    /// The person was told that a check did not run.
    warned: Cell<bool>,
}

fn list(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [most @ .., last] => format!("{} and {last}", most.join(", ")),
    }
}

fn unchecked(what: &str, why: &Error) -> Error {
    let why = why.to_string();
    Error::Invalid(format!(
        "Nothing was sent: {what} could not be checked for saved passwords. {}. \
         Try again, or turn the check off in Settings, Passwords.",
        why.trim_end_matches('.')
    ))
}

impl Gate {
    pub(crate) fn new(keep: Option<Keep>) -> Self {
        Self {
            keep,
            ..Self::default()
        }
    }

    pub(crate) fn keep(&self) -> Option<&Keep> {
        self.keep.as_ref()
    }

    pub(crate) fn cover(&self) {
        self.covered.set(true);
    }

    fn check(&self, texts: &[&str], place: (&str, bool)) -> Result<Cleaned> {
        self.keep
            .as_ref()
            .map_or_else(|| Ok(Cleaned::default()), |k| k.clean(texts, place))
    }

    /// Text on its way out, with the names of what was taken out of it.
    /// Nothing is sent when it cannot be checked.
    pub(crate) fn outgoing(&self, text: &str, place: &str) -> Result<(String, Vec<String>)> {
        let cleaned = self
            .check(&[text], (place, false))
            .map_err(|e| unchecked("the message", &e))?;
        let clean = cleaned.texts.into_iter().next();
        Ok((clean.unwrap_or_else(|| text.to_owned()), cleaned.names))
    }

    /// A file cannot be changed on its way, so one with a password stays here.
    pub(crate) fn attached(&self, name: &str, text: &str) -> Result<()> {
        let found = self
            .check(&[text], ("", false))
            .map_err(|e| unchecked(name, &e))?;
        crate::check(
            found.names.is_empty(),
            &format!(
                "Nothing was sent: {name} has your saved {} in it. Take the file off the message, \
                 or take the password out of it.",
                list(&found.names)
            ),
        )
    }

    /// What to tell the person once their message went out without a password.
    pub(crate) fn told(names: &[String]) -> Option<String> {
        (!names.is_empty()).then(|| {
            format!(
                "Took your saved {} out of the message before sending it. The agent can use it by name.",
                list(names)
            )
        })
    }

    fn unread(&self, why: &Error, emit: &mut impl FnMut(Output<'_>)) {
        if !self.warned.replace(true) {
            let note = format!("Could not check this turn for saved passwords. {why}");
            emit(Output::Progress(&note));
        }
    }

    /// A tool call on its way in. The agent's stream shows what its model read,
    /// except when keep already took the password out behind it.
    pub(crate) fn tool(&self, tool: &Tool, emit: &mut impl FnMut(Output<'_>)) -> Option<Tool> {
        self.keep.as_ref()?;
        let (input, output) = (&tool.body.input, &tool.body.output);
        let cleaned = match self.check(&[&tool.detail, input, output], ("", false)) {
            Ok(cleaned) => cleaned,
            Err(why) => {
                self.unread(&why, emit);
                return None;
            }
        };
        let [detail, clean_input, clean_output] = <[String; 3]>::try_from(cleaned.texts).ok()?;
        if tool.state != ToolState::Running {
            let asked = format!("{} call", tool.name);
            let said = format!("{} output", tool.name);
            let noted = self.check(&[&tool.detail, input], (&asked, true));
            let noted = noted.and_then(|_| {
                let place = if self.covered.get() { "" } else { &said };
                self.check(&[output], (place, true))
            });
            if let Err(why) = noted {
                self.unread(&why, emit);
            }
        }
        let mut tool = tool.clone().describe(&detail);
        tool.body.input = clean_input;
        tool.body.output = clean_output;
        Some(tool)
    }

    /// Something a model wrote. A password in it has reached that model.
    pub(crate) fn reply(
        &self,
        text: &str,
        place: &str,
        emit: &mut impl FnMut(Output<'_>),
    ) -> Option<String> {
        match self.check(&[text], (place, true)) {
            Ok(cleaned) => cleaned.texts.into_iter().next(),
            Err(why) => {
                self.unread(&why, emit);
                None
            }
        }
    }
}

/// What the person was told about an exposure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Told {
    pub title: String,
    pub body: String,
    /// A model has read the password.
    pub reached: bool,
}

fn wording(row: &Exposure) -> (String, String) {
    let label = if row.label.is_empty() {
        &row.name
    } else {
        &row.label
    };
    if row.reached {
        (
            format!("A model has read {label}"),
            format!(
                "It was in {}. Change it where you use it, then save the new one.",
                row.place
            ),
        )
    } else {
        (
            format!("{label} was kept from a model"),
            format!("It was in {} and taken out on the way.", row.place),
        )
    }
}

impl Store {
    /// Whether messages are checked for saved passwords. On until turned off.
    /// # Errors
    /// Returns storage errors.
    pub fn password_check(&self) -> Result<bool> {
        Self::password_check_in(&self.db()?)
    }

    fn password_check_in(db: &Connection) -> Result<bool> {
        let on = db
            .query_row("SELECT checked FROM password_check WHERE id=1", [], |r| {
                r.get(0)
            })
            .optional()?;
        Ok(on.unwrap_or(true))
    }

    /// # Errors
    /// Returns storage errors.
    pub fn set_password_check(&self, on: bool) -> Result<()> {
        self.change(
            "INSERT INTO password_check(id,checked) VALUES(1,?)
             ON CONFLICT(id) DO UPDATE SET checked=excluded.checked",
            [on],
        )?;
        Ok(())
    }

    pub(crate) fn gate(&self) -> Result<Gate> {
        let on = self.password_check()?;
        Ok(Gate::new(if on { Keep::find() } else { None }))
    }

    /// Post a notice for every exposure that has none yet. Returns what the
    /// new ones say, oldest first.
    /// # Errors
    /// Returns storage errors.
    pub fn note_exposures(&self, rows: &[Exposure]) -> Result<Vec<Told>> {
        let mut new = Vec::new();
        for row in rows.iter().rev().take(500).rev() {
            let key = format!("keep:{}:{}:{}", row.at, row.name, row.place);
            let (title, body) = wording(row);
            let kind = if row.reached {
                Kind::Exposed
            } else {
                Kind::Password
            };
            let posted = self.notify_once(&key, kind, (&title, &body), &Place::Passwords)?;
            if posted.is_some() {
                new.push(Told {
                    title,
                    body,
                    reached: row.reached,
                });
            }
        }
        Ok(new)
    }
}
