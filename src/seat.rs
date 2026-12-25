//! Which app a thread is open in, and what is unsent there.
//!
//! A terminal that shows a thread sits on it: it holds a lock, which the
//! system lets go of when the terminal ends, whatever ended it. What is
//! written in the thread and not sent lies in a file beside that lock, so the
//! app that opens the thread next goes on with it. Only who sits there writes
//! that file.
#[cfg(test)]
mod tests;

use crate::{
    Citation, DeliveryTarget, DraftFile, Error, MAX_CITATIONS, MAX_FILES, MAX_PROMPT_BYTES, Result,
    Store, check, lock::Lock, session,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs::{self, File, TryLockError},
    io::ErrorKind,
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// Messages that can wait: a full line, and one that came back unsent.
pub const MAX_WAITING: usize = 9;
/// A draft may be too long to send. It is still kept.
const MAX_DRAFT: usize = 2 * MAX_PROMPT_BYTES + 1;
/// Seats and drafts looked at in one go.
const MOST: usize = 4096;
/// How long a handed-over draft is left for the terminal that is starting.
const GRACE: Duration = Duration::from_secs(30);
/// Someone who only looks lets go at once, so a taken seat is tried again.
const TRIES: u32 = 8;
const PAUSE: Duration = Duration::from_millis(25);

/// What one window at a time can have.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Place {
    Thread(i64),
    Usage,
    Changes,
}

/// Why nobody can tell whether a message reached another computer. Only the
/// person sends such a message again.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Doubt {
    /// The newest message there before it was sent.
    pub after: i64,
    pub why: String,
}

/// A message that waits for the turn before it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Waiting {
    pub prompt: String,
    pub files: Vec<DraftFile>,
    pub quotes: Vec<Citation>,
    /// Where it was meant to go. Without one it is looked at before it goes.
    pub delivery: Option<DeliveryTarget>,
    /// What was typed, when the prompt is only what stands in for nothing.
    pub empty_draft: Option<String>,
    pub organizer: bool,
    /// It may have arrived on another computer already.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub doubt: Option<Doubt>,
}

/// What a thread has that nobody sent yet.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Unsent {
    /// The composer's text as Markdown. Threads it names are links.
    pub draft: String,
    pub files: Vec<DraftFile>,
    pub quotes: Vec<Citation>,
    pub organizer: bool,
    pub queue: Vec<Waiting>,
    /// The line went on by itself where it comes from. After a crash it is
    /// false, and the person starts the line again.
    pub running: bool,
}

#[derive(Serialize, Deserialize)]
struct Kept {
    #[serde(flatten)]
    unsent: Unsent,
    /// When a window left this for a terminal that is still starting.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    handed: Option<u64>,
}

/// The right to write what is unsent in one place, for as long as it is held.
pub struct Seat {
    place: Place,
    folder: PathBuf,
    // Let go of after the file is removed, which `Drop` does first.
    _lock: Lock,
}

impl Place {
    fn name(self) -> String {
        match self {
            Self::Thread(id) => format!("thread-{id}"),
            Self::Usage => "usage".into(),
            Self::Changes => "changes".into(),
        }
    }

    fn of(name: &str) -> Option<Self> {
        match name {
            "usage" => Some(Self::Usage),
            "changes" => Some(Self::Changes),
            _ => name.strip_prefix("thread-")?.parse().ok().map(Self::Thread),
        }
    }

    fn file(self, folder: &Path, kind: &str) -> PathBuf {
        folder.join(format!("{}.{kind}", self.name()))
    }
}

impl Unsent {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.draft.is_empty()
            && self.files.is_empty()
            && self.quotes.is_empty()
            && self.queue.is_empty()
    }

    fn validate(&self) -> Result<()> {
        check(self.draft.len() <= MAX_DRAFT, "This draft is too long")?;
        check(self.queue.len() <= MAX_WAITING, "Too many queued messages")?;
        attached(&self.files, &self.quotes)?;
        for item in self.queue.iter().take(MAX_WAITING) {
            crate::validate_body(&item.prompt)?;
            check(
                !crate::local_prompt(&item.prompt),
                "Local commands cannot be queued",
            )?;
            attached(&item.files, &item.quotes)?;
        }
        Ok(())
    }
}

fn attached(files: &[DraftFile], quotes: &[Citation]) -> Result<()> {
    check(files.len() <= MAX_FILES, "Too many attached files")?;
    check(quotes.len() <= MAX_CITATIONS, "Too many saved quotes")?;
    for quote in quotes.iter().take(MAX_CITATIONS) {
        quote.validate()?;
    }
    Ok(())
}

fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |d| d.as_secs())
}

/// Removes a file that may not be there.
fn clear(path: &Path) -> Result<bool> {
    match fs::remove_file(path) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

impl Kept {
    /// Still meant for a terminal that has not come up.
    fn fresh(&self) -> bool {
        self.handed
            .is_some_and(|at| now().abs_diff(at) < GRACE.as_secs())
    }
}

fn read(folder: &Path, thread: i64) -> Result<Option<Kept>> {
    let kept: Option<Kept> = session::read(&Place::Thread(thread).file(folder, "json"))?;
    if let Some(kept) = &kept {
        kept.unsent.validate()?;
    }
    Ok(kept)
}

impl Seat {
    #[must_use]
    pub fn place(&self) -> Place {
        self.place
    }

    fn put(&self, unsent: &Unsent, handed: Option<u64>) -> Result<()> {
        let Place::Thread(_) = self.place else {
            return Err(Error::Invalid("Only a thread has a draft".into()));
        };
        unsent.validate()?;
        let path = self.place.file(&self.folder, "json");
        if unsent.is_empty() {
            return clear(&path).map(drop);
        }
        let bytes = serde_json::to_vec(&Kept {
            unsent: unsent.clone(),
            handed,
        })?;
        // Nothing is written when nothing changed.
        if fs::read(&path).is_ok_and(|old| old == bytes) {
            return Ok(());
        }
        session::write(&path, &bytes)
    }

    /// Keeps what is unsent. It is on disk when this returns. Nothing unsent
    /// leaves no file.
    /// # Errors
    /// Rejects what no window could open again, and a place without a draft.
    pub fn save(&self, unsent: &Unsent) -> Result<()> {
        self.put(unsent, None)
    }

    /// The person opened the thread somewhere else and waits for its draft.
    #[must_use]
    pub fn wanted(&self) -> bool {
        self.place.file(&self.folder, "wanted").exists()
    }

    /// Stays here for now, as when a turn runs in this process.
    /// # Errors
    /// Returns storage errors.
    pub fn refuse(&self) -> Result<()> {
        clear(&self.place.file(&self.folder, "wanted"))?;
        File::create(self.place.file(&self.folder, "refused"))?;
        Ok(())
    }

    /// Lets go and has the open desktop window show the thread. False when no
    /// window is open, and then the caller starts one.
    /// # Errors
    /// Returns storage errors.
    pub fn to_desktop(self) -> Result<bool> {
        let open = self.folder.parent().is_some_and(|store| {
            let window = File::options()
                .write(true)
                .open(store.join("desktop-1.lock"));
            window.is_ok_and(|w| matches!(Lock::acquire(w), Err(TryLockError::WouldBlock)))
        });
        if open {
            File::create(self.place.file(&self.folder, "show"))?;
        }
        Ok(open)
    }
}

impl Drop for Seat {
    fn drop(&mut self) {
        // The next one to sit here makes the file again.
        let _gone = fs::remove_file(self.place.file(&self.folder, "seat"));
    }
}

impl Store {
    /// Where seats are kept, made when it is missing.
    /// # Errors
    /// Returns storage errors.
    pub fn seats(&self) -> Result<PathBuf> {
        let folder = self.directory().join("seats");
        let mut builder = fs::DirBuilder::new();
        builder.recursive(true).mode(0o700).create(&folder)?;
        Ok(folder)
    }

    /// Locks a place, unless somebody has it.
    fn claim(&self, place: Place) -> Result<Option<Seat>> {
        let folder = self.seats()?;
        let path = place.file(&folder, "seat");
        for _ in 0..TRIES {
            let file = File::options()
                .create(true)
                .truncate(false)
                .write(true)
                .mode(0o600)
                .open(&path)?;
            let mine = file.metadata()?.ino();
            match Lock::acquire(file) {
                // The one before removed this file just as it was opened.
                Ok(lock) if fs::metadata(&path).is_ok_and(|now| now.ino() == mine) => {
                    return Ok(Some(Seat {
                        place,
                        folder,
                        _lock: lock,
                    }));
                }
                Ok(_) => (),
                Err(TryLockError::WouldBlock) => std::thread::sleep(PAUSE),
                Err(TryLockError::Error(e)) => return Err(e.into()),
            }
        }
        Ok(None)
    }

    /// Takes a place for a terminal. `None` when another terminal has it.
    /// # Errors
    /// Returns storage errors.
    pub fn sit(&self, place: Place) -> Result<Option<Seat>> {
        let Some(seat) = self.claim(place)? else {
            return Ok(None);
        };
        // Asked of the one before.
        for kind in ["wanted", "refused", "show"] {
            clear(&place.file(&seat.folder, kind))?;
        }
        // It arrived, so nobody has to wait for it any longer.
        if let Place::Thread(id) = place
            && let Ok(Some(kept)) = read(&seat.folder, id)
            && kept.handed.is_some()
        {
            seat.save(&kept.unsent)?;
        }
        Ok(Some(seat))
    }

    /// What was left unsent in a thread. Sit there first.
    /// # Errors
    /// Rejects a damaged file, which stays where it is.
    pub fn unsent(&self, thread: i64) -> Result<Option<Unsent>> {
        Ok(read(&self.seats()?, thread)?.map(|kept| kept.unsent))
    }

    /// Every place that is open in a terminal right now.
    /// # Errors
    /// Returns storage errors.
    pub fn seated(&self) -> Result<BTreeSet<Place>> {
        let mut found = BTreeSet::new();
        for (path, place) in self.marks("seat")? {
            let file = match File::open(&path) {
                Ok(file) => file,
                Err(e) if e.kind() == ErrorKind::NotFound => continue,
                Err(e) => return Err(e.into()),
            };
            // Shared, so that two who look do not see each other.
            match file.try_lock_shared() {
                Ok(()) => file.unlock()?,
                Err(TryLockError::WouldBlock) => {
                    found.insert(place);
                }
                Err(TryLockError::Error(e)) => return Err(e.into()),
            }
        }
        Ok(found)
    }

    fn marks(&self, kind: &str) -> Result<Vec<(PathBuf, Place)>> {
        let mut found = Vec::new();
        for entry in fs::read_dir(self.seats()?)?.take(MOST) {
            let path = entry?.path();
            let ours = path.extension().is_some_and(|e| e == kind);
            let name = path.file_stem().and_then(|s| s.to_str());
            if let Some(place) = name.filter(|_| ours).and_then(Place::of) {
                found.push((path, place));
            }
        }
        Ok(found)
    }

    /// Leaves a thread's draft for a terminal that is about to start.
    /// # Errors
    /// Fails when a terminal has the thread already, and when it cannot be kept.
    pub fn hand_over(&self, thread: i64, unsent: &Unsent) -> Result<()> {
        let seat = self
            .claim(Place::Thread(thread))?
            .ok_or_else(|| Error::Invalid("This thread is open in a terminal already.".into()))?;
        seat.put(unsent, Some(now()))
    }

    /// Takes a hand-over back. False when a terminal has it by now.
    /// # Errors
    /// Returns storage errors.
    pub fn take_back(&self, thread: i64) -> Result<bool> {
        match self.claim(Place::Thread(thread))? {
            Some(seat) => seat.save(&Unsent::default()).map(|()| true),
            None => Ok(false),
        }
    }

    /// Threads whose draft no terminal has any more.
    /// # Errors
    /// Returns storage errors.
    pub fn left_unsent(&self) -> Result<Vec<i64>> {
        let taken = self.seated()?;
        let folder = self.seats()?;
        let mut left = Vec::new();
        for (_, place) in self.marks("json")? {
            if let Place::Thread(id) = place
                && !taken.contains(&place)
                && !matches!(read(&folder, id), Ok(Some(kept)) if kept.fresh())
            {
                left.push(id);
            }
        }
        left.sort_unstable();
        Ok(left)
    }

    /// Picks up a draft a terminal left. Save what remains of it on the seat
    /// once the rest is safe elsewhere. `None` when a terminal has it.
    /// # Errors
    /// Rejects a damaged file, which stays where it is.
    pub fn pick_up(&self, thread: i64) -> Result<Option<(Seat, Unsent)>> {
        let Some(seat) = self.claim(Place::Thread(thread))? else {
            return Ok(None);
        };
        let kept = read(&seat.folder, thread)?.filter(|kept| !kept.fresh());
        Ok(kept.map(|kept| (seat, kept.unsent)))
    }

    /// Asks the terminal that has a thread to let it go.
    /// # Errors
    /// Returns storage errors.
    pub fn want(&self, thread: i64) -> Result<()> {
        let folder = self.seats()?;
        clear(&Place::Thread(thread).file(&folder, "refused"))?;
        File::create(Place::Thread(thread).file(&folder, "wanted"))?;
        Ok(())
    }

    /// Whether the terminal said it stays there. Says so once.
    /// # Errors
    /// Returns storage errors.
    pub fn refused(&self, thread: i64) -> Result<bool> {
        clear(&Place::Thread(thread).file(&self.seats()?, "refused"))
    }

    /// Threads a terminal sent to the desktop window. Says so once.
    /// # Errors
    /// Returns storage errors.
    pub fn sent_here(&self) -> Result<Vec<i64>> {
        let mut found = Vec::new();
        for (path, place) in self.marks("show")? {
            if let Place::Thread(id) = place
                && clear(&path)?
            {
                found.push(id);
            }
        }
        Ok(found)
    }

    /// Threads that are open in a terminal or have something unsent there.
    pub(crate) fn kept_threads(&self) -> Result<BTreeSet<i64>> {
        let mut found = self.seated()?;
        found.extend(self.marks("json")?.into_iter().map(|(_, place)| place));
        Ok(found
            .into_iter()
            .filter_map(|place| match place {
                Place::Thread(id) => Some(id),
                _ => None,
            })
            .collect())
    }
}
