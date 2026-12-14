//! Freeze both the error and the order visible after each atomic save.
use crate::{connect, id_table};
use anyhow::{Result, ensure};
use omarchycode::Store;
use std::{fmt::Write as _, fs, path::Path};

const SAVES: &[(&[i64], bool)] = &[
    (&[11, 2], true),
    (&[2, 11, 2], false),
    (&[2, 11, 9999], false),
    (&[0], false),
    (&[-1], false),
    (&[i64::MIN], false),
    (&[i64::MAX], false),
    (&[2, 2, 9999], false),
    (&[9999, 2, 2], false),
    (&[9999, 2, 2, 3, 4], false),
    (&[1, 2, 3, 4, 5], false),
    (&[13, 21, 5, 2], true),
    (&[2, 5, 21, 13], true),
    (&[5], true),
    (&[5], true),
    (&[], true),
    (&[], true),
    (&[9999], false),
    (&[2, 11], true),
];

pub(super) fn freeze(store: &Store, out: &Path) -> Result<()> {
    let db = connect(store.directory())?;
    let mut calls = String::new();
    ensure!(store.layout()? == [2, 11]);
    for &(ids, accepted) in SAVES {
        let version = || db.query_row("PRAGMA data_version", [], |r| r.get::<_, i64>(0));
        let before = version()?;
        let previous = store.layout()?;
        let result = store.save_layout(ids);
        ensure!(result.is_ok() == accepted, "{ids:?} returned {result:?}");
        let current = store.layout()?;
        if accepted {
            ensure!(current == ids);
        } else {
            ensure!(current == previous && version()? == before);
        }
        calls.push_str("save-layout");
        for id in ids.iter().take(5) {
            write!(calls, " {id}")?;
        }
        let answer = result.map_or_else(|e| e.to_string(), |()| "ok".to_owned());
        let order = id_table(&current).replace('\n', " ");
        writeln!(calls, "\t{answer}\t{}", order.trim_end())?;
    }
    fs::write(out.join("layouts.txt"), calls)?;
    Ok(())
}
