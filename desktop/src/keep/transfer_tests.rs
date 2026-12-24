use super::{
    sample::found,
    tests::studio,
    transfer::{Looked, Moving},
    *,
};
use crate::check::click;
use anyhow::Result;
use omarchycode::keep::Found;
use rune::Runtime;

fn page(dir: &tempfile::TempDir) -> Result<Runtime<Studio>> {
    let mut rt = studio(dir)?;
    rt.update(|s, tx| {
        s.show(Panel::Settings, tx);
        s.set_section(Page::Passwords);
        s.keep.options = Some(Options::default());
        s.keep.saved = Some(Saved::default());
        tx.settle();
    });
    rt.frame(0.);
    Ok(rt)
}

fn why(rt: &Runtime<Studio>) -> String {
    rt.state.keep.transfer.problem.clone().unwrap_or_default()
}

fn chosen(rt: &Runtime<Studio>) -> Vec<u64> {
    rt.state.keep.transfer.chosen.iter().copied().collect()
}

#[test]
fn an_export_is_looked_at_chosen_from_and_reported() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = page(&dir)?;
    rt.update(|s, tx| {
        s.keep.transfer.moving = Moving::In;
        s.keep.transfer.path = Some("/tmp/export.1pux".into());
        s.looked(Looked("/tmp/export.1pux".into(), Ok(found())));
        tx.settle();
    });
    rt.frame(0.);
    assert_eq!(chosen(&rt), [0, 2]);
    for key in ["taken-skip", "import-twofa", "import-trust", "import-go"] {
        assert!(rt.find(key).is_some(), "{key}");
    }
    assert_eq!(rt.state.keep.transfer.coming(&found()), 1);
    click(&mut rt, "taken-replace")?;
    assert_eq!(rt.state.keep.transfer.coming(&found()), 2);
    click(&mut rt, "import-item-2")?;
    assert_eq!(chosen(&rt), [0]);
    click(&mut rt, "import-all")?;
    assert_eq!(chosen(&rt), [0, 1, 2]);
    rt.update(|s, tx| {
        s.imported(Ok(Imported {
            added: 2,
            ..Imported::default()
        }));
        tx.settle();
    });
    rt.frame(0.);
    assert!(rt.find("import-shred").is_some());
    click(&mut rt, "import-close")?;
    assert_eq!(rt.state.keep.transfer.moving, Moving::Nothing);
    Ok(())
}

#[test]
fn a_wrong_password_for_a_file_is_said_beside_it() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = page(&dir)?;
    rt.update(|s, tx| {
        s.keep.transfer.moving = Moving::In;
        s.keep.transfer.path = Some("/tmp/export.json".into());
        let locked = Found {
            locked: true,
            wrong: true,
            ..Found::default()
        };
        s.looked(Looked("/tmp/other.json".into(), Ok(found())));
        s.looked(Looked("/tmp/export.json".into(), Ok(locked)));
        tx.settle();
    });
    rt.frame(0.);
    assert!(rt.find("import-password").is_some());
    assert!(why(&rt).contains("not the file's password"));
    Ok(())
}

#[test]
fn an_export_wants_a_long_password_twice() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = page(&dir)?;
    click(&mut rt, "passwords-export")?;
    click(&mut rt, "export-go")?;
    assert!(why(&rt).contains("8 characters"));
    click(&mut rt, "export-password")?;
    rt.paste("long enough one");
    rt.frame(0.);
    click(&mut rt, "export-go")?;
    assert!(why(&rt).contains("not the same"));
    click(&mut rt, "transfer-close")?;
    let options = Options {
        clipboard_seconds: 90,
        ..Options::default()
    };
    rt.update(|s, tx| s.keep_input(Input::Options(options), tx));
    let options = rt.state.keep.options.unwrap_or_default();
    assert_eq!(options.clipboard_seconds, 90);
    Ok(())
}
