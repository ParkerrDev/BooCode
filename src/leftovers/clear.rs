//! Clearing what the person chose. Build files go at once, which is what
//! frees the disk. Everything else goes to the trash.
use super::{Found, Item, Kind, Part, Verdict, git, now, scan};
use crate::{Result, Store, check, rpc::invalid, switches::Switch};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicBool, AtomicU64},
};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cleared {
    pub bytes: u64,
    /// Folders that stayed because something works in them.
    pub busy: usize,
    /// It went to the trash, so the room comes back once that is emptied.
    pub trash: bool,
}

pub(crate) fn trash(path: &Path) -> Result<()> {
    let mut cmd = if cfg!(target_os = "macos") {
        let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let mut cmd = Command::new("mv");
        cmd.arg("-n")
            .arg(path)
            .arg(home.join(".Trash").join(format!("{name}-{}", now())));
        cmd
    } else {
        let mut cmd = Command::new("gio");
        cmd.args(["trash", "--"]).arg(path);
        cmd
    };
    let done = cmd.output()?;
    check(
        done.status.success() && !path.exists(),
        "The trash did not take it. Nothing was deleted.",
    )
}

/// The folder itself, and not a link that was put in its place.
fn same(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_dir())
        && path.canonicalize().is_ok_and(|real| real == path)
}

/// When a folder was last used, with a stop for one that is in use anyway.
fn used(part: &Part) -> i64 {
    let (stop, seen) = (AtomicBool::new(false), AtomicU64::new(0));
    let walk = scan::Walk {
        stop: &stop,
        seen: &seen,
        threads: &[],
    };
    walk.measure(&part.path, None).used
}

fn clear(item: &Item) -> Result<Cleared> {
    let occupied = scan::occupied();
    let mut out = Cleared {
        trash: item.kind != Kind::Build,
        ..Cleared::default()
    };
    if item.kind == Kind::Build {
        check(
            scan::build(&item.path).is_some(),
            "This is no longer a build folder. Look again first.",
        )?;
    }
    if item.kind == Kind::Copy && matches!(git::state(&item.path), git::State::Only(_)) {
        return Err(invalid("There is new work in it. Look again first."));
    }
    for part in &item.parts {
        if !same(&part.path) || !part.path.starts_with(&item.path) {
            continue;
        }
        if scan::busy(&part.path, used(part), &occupied) {
            out.busy = out.busy.saturating_add(1);
            continue;
        }
        if item.kind == Kind::Build {
            fs::remove_dir_all(&part.path)?;
        } else {
            trash(&part.path)?;
        }
        out.bytes = out.bytes.saturating_add(part.bytes);
    }
    if out.trash && out.busy < item.parts.len() && out.bytes == 0 {
        out.bytes = item.bytes;
    }
    Ok(out)
}

impl Store {
    /// Clears what the last look found at these places. Something in use
    /// stays, and so does what changed since.
    /// # Errors
    /// Rejects places the last look did not find, and reports what could not
    /// be cleared.
    pub fn clear_leftovers(&self, chosen: &[(PathBuf, Kind)]) -> Result<Cleared> {
        let (_, mut found) = self
            .leftovers()?
            .ok_or_else(|| invalid("Look for leftovers first"))?;
        let mut total = Cleared::default();
        let mut failed = None;
        for (path, kind) in chosen.iter().take(4096) {
            let Some(at) = found
                .items
                .iter()
                .position(|i| i.path == *path && i.kind == *kind)
            else {
                return Err(invalid("Look again first: this was not found last time"));
            };
            let Some(item) = found.items.get(at) else {
                continue;
            };
            match clear(item) {
                Ok(done) => {
                    total.bytes = total.bytes.saturating_add(done.bytes);
                    total.busy = total.busy.saturating_add(done.busy);
                    total.trash |= done.trash;
                    keep_busy(&mut found, at);
                }
                Err(e) => failed = Some(e),
            }
        }
        self.save_leftovers(&found)?;
        match failed {
            Some(e) if total.bytes == 0 => Err(e),
            _ => Ok(total),
        }
    }

    /// Clears build files nobody used for as long as the person chose. The
    /// last look says where they are.
    /// # Errors
    /// Returns storage errors.
    pub fn sweep_builds(&self) -> Result<Cleared> {
        let days = self.switch(Switch::BuildDays)?;
        let Some((_, found)) = self.leftovers()?.filter(|_| days > 0) else {
            return Ok(Cleared::default());
        };
        let line = now().saturating_sub(days.saturating_mul(86_400));
        let mut total = Cleared::default();
        let old = found
            .items
            .iter()
            .filter(|i| i.kind == Kind::Build && i.verdict == Verdict::Safe);
        for item in old {
            let mut parts = item.parts.clone();
            parts.retain(|p| p.used < line && same(&p.path) && used(p) < line);
            let item = Item {
                parts,
                ..item.clone()
            };
            // One that cannot go is offered again on the page.
            let done = clear(&item).unwrap_or_default();
            total.bytes = total.bytes.saturating_add(done.bytes);
        }
        Ok(total)
    }
}

/// Leaves of an item what is still there.
fn keep_busy(found: &mut Found, at: usize) {
    let Some(item) = found.items.get_mut(at) else {
        return;
    };
    item.parts.retain(|p| p.path.exists());
    if item.parts.is_empty() {
        found.items.remove(at);
    } else {
        item.verdict = Verdict::Busy;
        item.why = "In use".into();
        item.bytes = item
            .parts
            .iter()
            .fold(0, |sum, p| sum.saturating_add(p.bytes));
    }
}

impl From<Cleared> for String {
    fn from(done: Cleared) -> Self {
        let gb = crate::machine::gigabytes(done.bytes);
        match (done.trash, done.busy) {
            (true, _) => format!("Moved {gb} GB to the trash. Empty it to get the room back."),
            (_, 0) => format!("Freed {gb} GB."),
            (_, n) => format!("Freed {gb} GB. {n} folders are in use and stay."),
        }
    }
}
