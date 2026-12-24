//! CSV: 1Password's, Bitwarden's, and any other whose columns have names keep
//! knows, such as a browser's.

use super::draft::{finish, Draft};
use super::{bitwarden, kept, Contents, Error, Kind, Skipped, Source, MAX_ENTRIES};
use csv_core::ReadFieldResult;
use zeroize::Zeroizing;

/// The most columns a table has. More is not one of passwords.
const MAX_COLUMNS: usize = 256;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Column {
    Title,
    User,
    /// A username only when no other column has one.
    Email,
    Pass,
    Url,
    Note,
    Totp,
    Group,
    Type,
    /// Bitwarden's custom fields, all in one.
    Fields,
    Archived,
    /// Times, marks and ids that are nothing to save or to miss.
    Ignored,
    Other(String),
}

impl Column {
    fn named(header: &str) -> Self {
        let name = header.trim().to_lowercase();
        match name.as_str() {
            "title" | "name" | "account" | "item name" => Self::Title,
            "username" | "user name" | "login_username" | "login" | "user" => Self::User,
            "email" | "e-mail" => Self::Email,
            "password" | "login_password" | "pass" => Self::Pass,
            "url" | "urls" | "uri" | "login_uri" | "website" | "web site" | "site"
            | "login uri" => Self::Url,
            "notes" | "note" | "extra" | "comments" | "notesplain" => Self::Note,
            "otpauth" | "totp" | "login_totp" | "otp" | "otpsecret" | "otpurl"
            | "one-time password" => Self::Totp,
            "folder" | "group" | "grouping" | "vault" | "collections" | "category" | "tags" => {
                Self::Group
            }
            "type" => Self::Type,
            "fields" => Self::Fields,
            "archived" | "archiveddate" => Self::Archived,
            "favorite"
            | "fav"
            | "favourite"
            | "reprompt"
            | "icon"
            | "guid"
            | "httprealm"
            | "formactionorigin"
            | "timecreated"
            | "timelastused"
            | "timepasswordchanged"
            | "created"
            | "last modified"
            | "createtime"
            | "modifytime"
            | "created date"
            | "modified date"
            | "" => Self::Ignored,
            _ => Self::Other(header.trim().to_string()),
        }
    }
}

type Row = Vec<Zeroizing<String>>;

/// Rows of `text`, one at a time, with every field in a buffer that is wiped.
struct Rows<'a> {
    reader: csv_core::Reader,
    left: &'a [u8],
    /// As large as the text, so any field fits.
    field: Zeroizing<Vec<u8>>,
}

impl<'a> Rows<'a> {
    fn new(text: &'a str, delimiter: u8) -> Self {
        Self {
            reader: csv_core::ReaderBuilder::new().delimiter(delimiter).build(),
            left: text.as_bytes(),
            field: Zeroizing::new(vec![0; text.len().saturating_add(1)]),
        }
    }

    fn next(&mut self) -> Result<Option<Row>, Error> {
        const BAD: Error = Error::Damaged("a row of the table");
        let mut row = Row::new();
        let mut length: usize = 0;
        // A row has one pass a field, and two more at the end of the text.
        for _ in 0..=MAX_COLUMNS.saturating_mul(4) {
            let room = self.field.get_mut(length..).ok_or(BAD)?;
            let (result, used, wrote) = self.reader.read_field(self.left, room);
            self.left = self.left.get(used..).unwrap_or_default();
            length = length.saturating_add(wrote);
            match result {
                // The next pass, with nothing left, is told it is the end.
                ReadFieldResult::InputEmpty => {}
                ReadFieldResult::OutputFull => return Err(BAD),
                ReadFieldResult::Field { record_end } => {
                    let field = self.field.get(..length).ok_or(BAD)?;
                    row.push(kept(std::str::from_utf8(field).map_err(|_| BAD)?));
                    length = 0;
                    if record_end {
                        return Ok(Some(row));
                    }
                }
                ReadFieldResult::End => return Ok(None),
            }
        }
        Err(BAD)
    }
}

/// What the first line keeps its columns apart with.
fn delimiter_of(text: &str) -> u8 {
    let line = text.lines().next().unwrap_or("");
    b",;\t"
        .iter()
        .copied()
        .find(|d| line.contains(char::from(*d)))
        .unwrap_or(b',')
}

fn source_of(headers: &Row) -> Source {
    let names: Vec<String> = headers.iter().map(|h| h.trim().to_lowercase()).collect();
    let has = |name: &str| names.iter().any(|n| n == name);
    if has("login_password") && has("login_uri") {
        Source::Bitwarden
    } else if has("title") && (has("otpauth") || has("one-time password")) && has("archived") {
        Source::OnePassword
    } else {
        Source::Csv
    }
}

struct Read {
    draft: Draft,
    archived: bool,
}

fn row_draft(columns: &[Column], row: &Row) -> Read {
    let mut draft = Draft::default();
    let mut email = "";
    let (mut archived, mut note) = (false, false);
    for (column, field) in columns.iter().zip(row) {
        let value = field.as_str();
        if value.is_empty() {
            continue;
        }
        let first = |held: &mut String| {
            if held.is_empty() {
                *held = value.to_string();
            }
        };
        match column {
            Column::Title => first(&mut draft.title),
            Column::User => first(&mut draft.username),
            Column::Email => email = value,
            Column::Pass => draft.set_main(value),
            // Several are joined with commas, which no host has.
            Column::Url => draft.urls.extend(value.split(',').map(str::to_string)),
            Column::Note if draft.notes.is_empty() => draft.notes.clone_from(field),
            Column::Note => draft.field("second note", value, true),
            Column::Totp => draft.code(value),
            Column::Group => first(&mut draft.group),
            Column::Type => note = value.to_lowercase().contains("note"),
            Column::Fields => bitwarden::csv_fields(&mut draft, value),
            Column::Archived => {
                archived = !["false", "0", "no"].contains(&value.to_lowercase().as_str());
            }
            Column::Ignored => {}
            Column::Other(name) => draft.field(name, value, false),
        }
    }
    if draft.username.is_empty() {
        draft.username = email.to_string();
    } else if !email.is_empty() && email != draft.username {
        draft.plain.push("email".into());
    }
    // LastPass marks a note by its address.
    note = note || draft.urls.iter().any(|u| u == "http://sn");
    settle(&mut draft, note);
    Read { draft, archived }
}

/// Where the text of a note goes, which depends on the rest of the row.
fn settle(draft: &mut Draft, note: bool) {
    if draft.whole.is_some() {
        // keep's own: its note is in its field, and a value of several lines
        // is where a note's text is.
        let notes = std::mem::take(&mut draft.notes);
        if note {
            draft.set_main(&notes);
        }
    } else if note && draft.main.is_none() {
        draft.kind = Kind::Note;
        let notes = std::mem::take(&mut draft.notes);
        draft.set_main(&notes);
    }
}

/// The entries of a table.
///
/// # Errors
///
/// When its columns are not ones keep knows, or it holds too much.
pub fn read(text: &str) -> Result<Contents, Error> {
    let mut rows = Rows::new(text, delimiter_of(text));
    let headers = rows.next()?.ok_or(Error::Unknown)?;
    let columns: Vec<Column> = headers.iter().map(|h| Column::named(h)).collect();
    let has = |wanted: &[Column]| columns.iter().any(|c| wanted.contains(c));
    let about = [Column::Title, Column::Url, Column::User, Column::Email];
    if !has(&[Column::Pass]) || !has(&about) {
        return Err(Error::Unknown);
    }
    let (mut drafts, mut skipped) = (Vec::new(), Vec::new());
    for _ in 0..=MAX_ENTRIES {
        let Some(row) = rows.next()? else {
            let source = bitwarden::source_of(&drafts, source_of(&headers));
            return finish(source, drafts, skipped);
        };
        let Read { draft, archived } = row_draft(&columns, &row);
        if archived {
            skipped.push(Skipped {
                title: crate::item::one_line(&draft.title),
                reason: "it is archived".into(),
            });
        } else {
            drafts.push(draft);
        }
    }
    Err(Error::TooMany)
}
