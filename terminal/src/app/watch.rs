//! Hears when another window changed the store, so nothing has to be asked
//! again and again.
use super::{Event, Tx};
use anyhow::Result;
use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher, event::ModifyKind};
use omarchycode::Store;
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

/// Set while the loop has not looked at an earlier change yet.
#[derive(Clone, Default)]
pub struct Bell(Arc<AtomicBool>);

impl Bell {
    fn ring(&self) -> bool {
        !self.0.swap(true, Ordering::AcqRel)
    }

    pub fn heard(&self) {
        self.0.store(false, Ordering::Release);
    }
}

fn name(path: &Path) -> &str {
    path.file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
}

fn changed(path: &Path, files: &BTreeSet<PathBuf>) -> bool {
    matches!(
        name(path),
        "state.db"
            | "changed"
            | "show.json"
            | "preferences.json"
            | "colors.toml"
            | "current"
            | "theme"
            | "providers.json"
            | "provider-change"
    ) || files.contains(path)
}

/// Watches until it is dropped.
pub fn watch(store: &Store, tx: Tx) -> Result<(RecommendedWatcher, Bell)> {
    let seats = store.seats()?;
    let files: BTreeSet<PathBuf> = store.watched_files()?.into_iter().take(64).collect();
    let mut dirs = BTreeSet::from([store.directory().to_owned(), seats]);
    if let Some(theme) = omarchycode::theme_path() {
        // A new theme replaces the folder, not the file.
        dirs.extend(theme.ancestors().skip(1).take(3).map(Path::to_owned));
    }
    dirs.extend(files.iter().filter_map(|f| f.parent()).map(Path::to_owned));
    let bell = Bell::default();
    let ring = bell.clone();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        let Ok(event) = event else { return };
        if matches!(event.kind, EventKind::Access(_)) {
            return;
        }
        let mut paths = event.paths.iter().take(32);
        if paths.any(|p| p.extension().is_some_and(|e| e == "wanted")) {
            let _heard = tx.send(Event::Wanted);
            return;
        }
        // Only new pages say something. The file itself comes and goes with
        // everyone who reads, this window too.
        let pages = matches!(event.kind, EventKind::Modify(ModifyKind::Data(_)))
            && event
                .paths
                .iter()
                .take(32)
                .any(|p| name(p) == "state.db-wal");
        let mut paths = event.paths.iter().take(32);
        // One ring is enough until the loop has looked.
        if (pages || paths.any(|p| changed(p, &files))) && ring.ring() {
            let _heard = tx.send(Event::Changed);
        }
    })?;
    for dir in dirs.iter().take(70).filter(|dir| dir.is_dir()) {
        watcher.watch(dir, RecursiveMode::NonRecursive)?;
    }
    Ok((watcher, bell))
}
