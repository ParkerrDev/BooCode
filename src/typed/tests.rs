use super::{End, Journal, Save, Step, step};
use crate::Store;

/// Types a text letter by letter, as the prompt box does.
fn letters(journal: &mut Journal, from: &str, more: &str, out: &mut Vec<Save>) -> String {
    let mut text = from.to_owned();
    for letter in more.chars() {
        text.push(letter);
        out.extend(journal.change(&text, 0));
    }
    text
}

#[test]
fn growing_shrinking_and_replacing_are_told_apart() {
    assert_eq!(step("ab", "ab"), Step::Same);
    assert_eq!(step("ab", "axb"), Step::Grew);
    assert_eq!(step("aaa", "aaaa"), Step::Grew);
    assert_eq!(step("axb", "ab"), Step::Shrank);
    assert_eq!(step("abc", "axc"), Step::Changed);
    assert_eq!(step("ä", "ö"), Step::Changed);
}

#[test]
fn a_branch_lost_to_undo_is_kept_and_so_is_the_one_typed_over_it() {
    let (mut journal, mut kept) = (Journal::default(), Vec::new());
    let first = letters(&mut journal, "", "Fix the parser and its tests", &mut kept);
    assert_eq!(kept.len(), 0);
    // Undo, letter by letter, then other words.
    for cut in (7..first.len()).rev() {
        kept.extend(journal.change(first.get(..cut).unwrap_or_default(), 0));
    }
    assert_eq!(kept.iter().map(|s| &s.body).collect::<Vec<_>>(), [&first]);
    let second = letters(&mut journal, "Fix the", " lexer", &mut kept);
    assert_eq!(kept.len(), 1);
    assert_eq!(journal.pause().map(|s| s.body), Some(second.clone()));
    kept.extend(journal.change("", 0));
    assert_eq!(
        kept.last(),
        Some(&Save {
            over: None,
            body: second,
            end: End::Cleared
        })
    );
    assert_eq!(journal.finish(End::Sent), None);
}

#[test]
fn versions_outlive_their_thread_and_are_found_again() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    let id = store.thread(1, "Codex", None)?;
    let mut journal = Journal::default();
    journal.change("One idea", 0);
    let save = journal.pause().ok_or_else(|| anyhow::anyhow!("nothing"))?;
    let row = store.keep_typed(1, Some(id), &save)?;
    journal.saved(row, &save.body);
    assert_eq!(journal.pause(), None);
    journal.change("One idea, 100% better", 0);
    let save = journal
        .finish(End::Sent)
        .ok_or_else(|| anyhow::anyhow!("nothing"))?;
    assert_eq!(store.keep_typed(1, Some(id), &save)?, row);
    store.keep_typed(
        1,
        None,
        &Save {
            over: None,
            body: "Other".into(),
            end: End::Cleared,
        },
    )?;
    // The same again is no new version, and keeps what became of it.
    store.keep_typed(
        1,
        None,
        &Save {
            over: None,
            body: "Other".into(),
            end: End::Typed,
        },
    )?;
    store.change("DELETE FROM threads WHERE id=?", [id])?;
    let all = store.typed(None, "")?;
    assert_eq!(all.len(), 2);
    let found = store.typed(None, "100%")?;
    assert_eq!(found.first().map(|v| (v.id, v.end)), Some((row, End::Sent)));
    assert_eq!(store.typed(Some(id), "")?.len(), 1);
    store.forget_typed(None)?;
    assert_eq!(store.typed(None, "")?.len(), 0);
    Ok(())
}
