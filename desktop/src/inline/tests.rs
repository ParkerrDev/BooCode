use super::{Kind, dress, styled, tokens};
use rune::TextEdit;
use std::collections::BTreeSet;

fn found(text: &str) -> Vec<(Kind, String, bool)> {
    let skills = BTreeSet::from(["omarchy", "keep"]);
    let commands = BTreeSet::from(["review"]);
    tokens(text, &skills, &commands)
        .into_iter()
        .map(|t| {
            let word = text.get(t.range).unwrap_or_default().to_owned();
            (t.kind, word, t.done)
        })
        .collect()
}

#[test]
fn only_words_that_do_something_are_marked() {
    let skill = |word: &str, done| (Kind::Skill, word.to_owned(), done);
    assert_eq!(
        found("Use $omarchy and $keep, then stop"),
        [skill("$omarchy", true), skill("$keep", true)]
    );
    assert_eq!(found("use $keep"), [skill("$keep", false)]);
    assert_eq!(found("costs $5 or $keeper or a$keep b"), []);
    assert_eq!(
        found("$organize-threads\nby topic"),
        [(Kind::Organize, "$organize-threads".to_owned(), true)]
    );
    assert_eq!(found("please $organize-threads now"), []);
    assert_eq!(
        found("  /review the diff"),
        [(Kind::Command, "/review".to_owned(), true)]
    );
    assert_eq!(
        found("/github pulls"),
        [(Kind::Command, "/github".to_owned(), true)]
    );
    assert_eq!(
        found("/goal pass"),
        [(Kind::Goal, "/goal".to_owned(), true)]
    );
    assert_eq!(found("see /review now"), []);
}

#[test]
fn chips_follow_the_words_and_leave_other_chips_alone() {
    let skills = BTreeSet::from(["keep"]);
    let none = BTreeSet::new();
    let mut draft = TextEdit::new("");
    draft.insert_pill("https://github.com/o/r/pull/1", "Fix");
    draft.insert(" $keep it");
    let marks = tokens(&draft.text, &skills, &none);
    assert!(dress(&mut draft, &marks));
    assert!(!dress(&mut draft, &marks));
    assert_eq!(draft.pills().count(), 2);
    assert_eq!(
        crate::references::markdown(&draft),
        "[Fix](https://github.com/o/r/pull/1) $keep it"
    );
    assert!(dress(&mut draft, &[]));
    assert_eq!(draft.pills().filter(|(_, id)| styled(id)).count(), 0);
    assert_eq!(draft.pills().count(), 1);
}
