//! From an entry of someone else's file to the items keep would save: which
//! of its fields are secrets, what each is called, and where it may be filled.

use super::{Contents, Entry, Error, Kind, Skipped, Source, MAX_ENTRIES};
use crate::item::{self, Item};
use crate::{audit, fill, store};
use std::collections::{HashMap, HashSet};
use zeroize::Zeroizing;

/// The longest name keep takes.
const MAX_NAME: usize = 64;
/// The most of a name that says which field of an entry it is.
const MAX_PART: usize = 24;
/// The most of a title, a group or a username that is kept.
const MAX_TITLE: usize = 200;
/// The most sites kept for one entry.
const MAX_SITES: usize = 32;

/// A secret of an entry besides its main one.
pub struct Extra {
    pub name: String,
    pub kind: Kind,
    pub value: Zeroizing<String>,
}

/// One entry of a file, as its reader found it.
#[derive(Default)]
pub struct Draft {
    pub title: String,
    pub username: String,
    pub urls: Vec<String>,
    pub group: String,
    pub kind: Kind,
    pub main: Option<Zeroizing<String>>,
    pub extras: Vec<Extra>,
    pub notes: Zeroizing<String>,
    pub totp: Vec<Zeroizing<String>>,
    /// Fields that are not secrets and have no place in keep, by name.
    pub plain: Vec<String>,
    /// Parts of it keep cannot hold, in words.
    pub lost: Vec<&'static str>,
    /// All that keep knew about it, when keep wrote the file.
    pub whole: Option<Item>,
}

impl Draft {
    /// A field of the entry: a secret when it was hidden or is named like one.
    pub fn field(&mut self, name: &str, value: &str, hidden: bool) {
        if value.trim().is_empty() {
            return;
        }
        if hidden || looks_secret(name) {
            self.extras.push(Extra {
                name: item::one_line(name),
                kind: Kind::Secret,
                value: super::kept(value),
            });
        } else {
            self.plain.push(item::one_line(name));
        }
    }

    pub fn code(&mut self, value: &str) {
        if !value.trim().is_empty() {
            self.totp.push(super::kept(value.trim()));
        }
    }

    /// Its value, when there is one and nothing was found before.
    pub fn set_main(&mut self, value: &str) {
        if self.main.is_none() && !value.is_empty() {
            self.main = Some(super::kept(value));
        }
    }

    fn called(&self) -> String {
        let title = short(&self.title);
        if !title.is_empty() {
            return title;
        }
        let site = sites_of(&self.urls).into_iter().next();
        site.unwrap_or_else(|| "untitled".into())
    }
}

/// One line, and not too long of one.
fn short(text: &str) -> String {
    let line: String = item::one_line(text)
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_TITLE)
        .collect();
    line.trim().to_string()
}

/// Is a field of this name a secret, though nobody hid it? Some formats do not
/// say what was hidden, and people put keys in plain fields.
fn looks_secret(name: &str) -> bool {
    let name = name.to_lowercase();
    let holds = [
        "password",
        "passwd",
        "passphrase",
        "secret",
        "token",
        "credential",
        "recovery",
        "backup code",
        "api key",
        "apikey",
        "api_key",
        "access key",
        "private key",
        "license key",
        "security code",
        "seed",
    ];
    let is = ["pin", "cvv", "cvc", "key", "puk"];
    holds.iter().any(|w| name.contains(w))
        || name
            .split(|c: char| !c.is_alphanumeric())
            .any(|w| is.contains(&w))
}

/// The hosts of `urls` that keep can fill on.
pub fn sites_of(urls: &[String]) -> Vec<String> {
    let mut sites: Vec<String> = Vec::new();
    for url in urls {
        let url = url.trim();
        let web = url
            .split_once("://")
            .is_none_or(|(scheme, _)| ["http", "https"].contains(&&*scheme.to_ascii_lowercase()));
        let host = fill::host_of(url);
        let host = without_www(host.trim_end_matches('.'));
        if web
            && sites.len() < MAX_SITES
            && item::is_domain(host)
            && !sites.iter().any(|s| s == host)
        {
            sites.push(host.to_string());
        }
    }
    sites
}

/// `www.github.com` was saved for all of `github.com`. What is left has to be
/// a site's own name: never `co.uk`, or anything as short in both parts.
fn without_www(host: &str) -> &str {
    let Some(rest) = host.strip_prefix("www.") else {
        return host;
    };
    match rest.split_once('.') {
        Some((name, end)) if name.len() > 3 || end.contains('.') => rest,
        _ => host,
    }
}

/// `text` as a name keep takes: `My Bank (joint)` becomes `my-bank-joint`.
fn slug(text: &str, most: usize) -> String {
    let mut out = String::new();
    for c in text.chars().flat_map(char::to_lowercase) {
        if out.len() >= most {
            break;
        }
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_string()
}

/// `base` with `end` after it, cut so that the end is always whole.
pub fn fit(base: &str, end: &str) -> String {
    let room = MAX_NAME.saturating_sub(end.len());
    let base = base
        .get(..room)
        .unwrap_or(base)
        .trim_end_matches(['-', '.', '_']);
    format!("{base}{end}")
}

/// Hands out names, each once.
#[derive(Default)]
pub struct Names {
    used: HashSet<String>,
    next: HashMap<String, usize>,
}

impl Names {
    /// `wanted`, or `wanted-2` and on when it is used.
    pub fn unique(&mut self, wanted: &str) -> String {
        if self.used.insert(wanted.to_string()) {
            return wanted.to_string();
        }
        let next = self.next.entry(wanted.to_string()).or_insert(2);
        let mut name = String::new();
        // There are only so many entries for a number to belong to.
        for _ in 0..=MAX_ENTRIES.saturating_mul(4) {
            name = fit(wanted, &format!("-{next}"));
            *next = next.saturating_add(1);
            if self.used.insert(name.clone()) {
                break;
            }
        }
        name
    }

    pub fn take(&mut self, name: &str) {
        self.used.insert(name.to_string());
    }
}

/// A secret of a draft, and which field it was: none for its main one.
type Piece = (String, Kind, Option<Zeroizing<String>>);

/// The secrets of `draft`, its main one first.
fn pieces(draft: &mut Draft) -> Vec<Piece> {
    let mut extras = std::mem::take(&mut draft.extras);
    if !draft.notes.trim().is_empty() {
        extras.push(Extra {
            name: "note".into(),
            kind: Kind::Note,
            value: std::mem::take(&mut draft.notes),
        });
    }
    let mut found: Vec<Piece> = Vec::new();
    match draft.main.take() {
        Some(value) => found.push((String::new(), draft.kind, Some(value))),
        // The only secret an entry has is the entry.
        None if extras.len() == 1 => {
            let only = extras.pop();
            found.extend(only.map(|e| {
                let kind = match (e.kind, draft.kind) {
                    (Kind::Secret, Kind::Card | Kind::ApiKey) => draft.kind,
                    (kind, _) => kind,
                };
                (String::new(), kind, Some(e.value))
            }));
        }
        None => {}
    }
    found.extend(extras.into_iter().map(|e| (e.name, e.kind, Some(e.value))));
    if found.is_empty() && !draft.totp.is_empty() {
        found.push((String::new(), Kind::Code, None));
    }
    found
}

/// Why keep cannot hold `value`, if it cannot.
fn unfit(value: &str) -> Option<String> {
    let most = boocode_sudo::secret::MAX_SECRET_LEN;
    if value.len() > most {
        return Some(format!("longer than the {most} bytes keep can hold"));
    }
    store::check_held(value.as_bytes())
        .err()
        .map(|e| e.to_string())
}

struct Maker {
    source: Source,
    names: Names,
    entries: Vec<Entry>,
    skipped: Vec<Skipped>,
}

impl Maker {
    fn skip(&mut self, title: &str, reason: impl Into<String>) {
        self.skipped.push(Skipped {
            title: title.to_string(),
            reason: reason.into(),
        });
    }

    /// The item for one piece of a draft.
    fn item(&mut self, draft: &Draft, base: &str, part: &str, value: Option<&str>) -> Item {
        let wanted = match slug(part, MAX_PART) {
            end if end.is_empty() => base.to_string(),
            end => fit(base, &format!("-{end}")),
        };
        let name = self.names.unique(&wanted);
        let called = draft.called();
        let label = if part.is_empty() {
            called
        } else {
            format!("{called}: {}", short(part))
        };
        let mut new = Item::new(&name, &label);
        new.username = short(&draft.username);
        new.domains = sites_of(&draft.urls);
        let group = short(&draft.group);
        new.note = format!("Imported from {}", self.source.word());
        if !group.is_empty() {
            new.note = format!("{}, {group}", new.note);
        }
        new.created = audit::now();
        // Whether it asks is for the import to say. What keep wrote says so
        // itself.
        new.confirm = false;
        if value.is_some_and(store::has_lines) {
            // A prompt or a form takes one line.
            new.uses = vec![item::Use::Run];
        }
        new
    }

    /// What keep itself wrote is taken as it was, but for a name used twice.
    fn restore(&mut self, mut old: Item) -> Item {
        let name = self.names.unique(&old.name);
        if name != old.name {
            if old.env == item::default_env(&old.name) {
                old.env = item::default_env(&name);
            }
            old.name = name;
        }
        old
    }

    fn add(&mut self, mut draft: Draft, base: &str) -> Result<(), Error> {
        let called = draft.called();
        let mut whole = draft.whole.take();
        if whole
            .as_ref()
            .is_some_and(|i| i.is_over(item::seconds_now()))
        {
            self.skip(&called, "it was temporary, and its time is over");
            return Ok(());
        }
        let found = pieces(&mut draft);
        if found.is_empty() && draft.lost.is_empty() {
            self.skip(&called, "it has no password or other secret");
            return Ok(());
        }
        let mut codes = std::mem::take(&mut draft.totp).into_iter();
        for (part, kind, value) in found {
            let shown = if part.is_empty() {
                called.clone()
            } else {
                format!("{called} ({})", short(&part))
            };
            if let Some(why) = value.as_ref().and_then(|v| unfit(v)) {
                self.skip(&shown, why);
                continue;
            }
            // What keep wrote is the first. The rest was added since.
            let new = match whole.take() {
                Some(old) => self.restore(old),
                None => self.item(&draft, base, &part, value.as_ref().map(|v| v.as_str())),
            };
            if let Err(why) = new.check() {
                self.skip(&shown, why.to_string());
                continue;
            }
            self.push(new, &draft, (kind, value, codes.next()))?;
        }
        // Codes beyond the first, or whose secret keep could not hold.
        for code in codes {
            let new = self.item(&draft, base, "two-factor", None);
            self.push(new, &draft, (Kind::Code, None, Some(code)))?;
        }
        self.leave_out(&called, &draft);
        Ok(())
    }

    fn push(
        &mut self,
        item: Item,
        draft: &Draft,
        (kind, value, totp): (Kind, Option<Zeroizing<String>>, Option<Zeroizing<String>>),
    ) -> Result<(), Error> {
        if self.entries.len() >= MAX_ENTRIES {
            return Err(Error::TooMany);
        }
        self.entries.push(Entry {
            title: item.label.clone(),
            group: short(&draft.group),
            item,
            kind,
            value,
            totp,
        });
        Ok(())
    }

    /// Say what of a draft does not come over.
    fn leave_out(&mut self, called: &str, draft: &Draft) {
        for lost in &draft.lost {
            self.skip(called, format!("{lost}, which keep cannot hold"));
        }
        let mut names: Vec<String> = draft.plain.iter().map(|n| short(n)).collect();
        names.retain(|n| !n.is_empty());
        names.dedup();
        if !names.is_empty() {
            self.skip(
                called,
                format!(
                    "only its secrets are saved, not these fields: {}",
                    short(&names.join(", "))
                ),
            );
        }
    }
}

/// Turn what a reader found into entries with names.
///
/// # Errors
///
/// When there are more than keep takes from one file.
pub fn finish(
    source: Source,
    drafts: Vec<Draft>,
    skipped: Vec<Skipped>,
) -> Result<Contents, Error> {
    if drafts.len().saturating_add(skipped.len()) > MAX_ENTRIES {
        return Err(Error::TooMany);
    }
    let by_title = |d: &Draft| match slug(&d.called(), MAX_NAME) {
        name if name.is_empty() => "item".to_string(),
        name => name,
    };
    let mut times: HashMap<String, usize> = HashMap::new();
    for draft in &drafts {
        let count = times.entry(by_title(draft)).or_insert(0);
        *count = count.saturating_add(1);
    }
    let mut maker = Maker {
        source,
        names: Names::default(),
        entries: Vec::new(),
        skipped,
    };
    for draft in drafts {
        let mut base = by_title(&draft);
        // Two accounts at one site are told apart by who they are.
        if times.get(&base).is_some_and(|n| *n > 1) {
            let user = slug(&draft.username, 32);
            if !user.is_empty() {
                base = fit(&base, &format!("-{user}"));
            }
        }
        maker.add(draft, &base)?;
    }
    Ok(Contents {
        source,
        entries: maker.entries,
        skipped: maker.skipped,
    })
}
