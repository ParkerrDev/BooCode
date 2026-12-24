use super::{Entry, entries};
use crate::{Panel, Studio, check::click, tests::workspace};
use anyhow::{Context, Result, ensure};
use omarchycode::abilities::{Abilities, Command, Origin, Skill};
use rune::{Key, KeyEvent, Mods, Runtime, TextEdit};
use tempfile::TempDir;

fn skill(name: &str, detail: &str) -> Skill {
    Skill {
        name: name.into(),
        detail: detail.into(),
        origin: Origin::Personal,
        path: None,
    }
}

/// A window whose agent offers three skills and two commands.
fn desk(dir: &TempDir) -> Result<Runtime<Studio>> {
    let mut rt = workspace(dir, 2)?;
    let provider = rt.state.active.provider.clone();
    let command = |name: &str| Command {
        name: name.into(),
        detail: String::new(),
    };
    let found = Abilities {
        skills: vec![
            skill("prune", "Find what is unused"),
            skill("github-prior-art", "Search GitHub first"),
            skill("humanizer", "Rewrite prose"),
        ],
        commands: vec![command("compact"), command("prune")],
        ..Abilities::default()
    };
    rt.update(|s, _| {
        s.panel = None;
        let folder = s
            .working_folder()
            .map(str::to_owned)
            .or_else(|| s.project()?.roots.first().cloned())
            .or_else(|| std::env::var("HOME").ok())
            .unwrap_or_default();
        s.accept_abilities((provider, folder), found);
    });
    Ok(rt)
}

fn typed(rt: &mut Runtime<Studio>, words: &str) {
    rt.update(|s, tx| {
        s.active.draft = TextEdit::new("");
        s.focus_editor(tx);
        s.active.draft.insert(words);
        s.sync_suggest();
        tx.settle();
    });
    rt.frame(0.);
}

fn rows(rt: &Runtime<Studio>) -> Vec<String> {
    let items = &rt.state.suggest.items;
    items.iter().map(|i| i.label.clone()).collect()
}

fn key(rt: &mut Runtime<Studio>, key: Key) {
    rt.key(KeyEvent {
        key,
        mods: Mods::default(),
    });
    rt.settle_all();
    rt.frame(0.);
}

#[test]
fn a_known_word_is_a_chip_before_it_is_sent_and_stays_plain_text() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = desk(&dir)?;
    let chips = |rt: &Runtime<Studio>| {
        let draft = &rt.state.active.draft;
        let ids = draft.pills().map(|(range, _)| range);
        ids.filter_map(|r| draft.text.get(r).map(str::to_owned))
            .collect::<Vec<_>>()
    };
    typed(&mut rt, "clean up with $pru");
    key(&mut rt, Key::Enter);
    assert_eq!(rt.state.active.draft.text, "clean up with $prune ");
    assert_eq!(chips(&rt), ["$prune"]);
    let sent = rt.state.active.composed()?;
    assert_eq!(sent.trim_end(), "clean up with $prune");
    typed(&mut rt, "$");
    assert_eq!(
        rows(&rt).first().map(String::as_str),
        Some("organize-threads")
    );
    key(&mut rt, Key::Down);
    typed(&mut rt, "/organ");
    key(&mut rt, Key::Enter);
    assert_eq!(rt.state.active.draft.text, "$organize-threads ");
    assert_eq!(chips(&rt), ["$organize-threads"]);
    ensure!(rt.state.active.organizing());
    Ok(())
}

#[test]
fn skills_are_offered_as_they_are_typed_and_picked_with_the_keyboard() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = desk(&dir)?;
    typed(&mut rt, "please $");
    assert_eq!(rows(&rt), ["github-prior-art", "humanizer", "prune"]);
    ensure!(rt.find("suggest-menu").is_some(), "no menu");
    typed(&mut rt, "please $pr");
    assert_eq!(rows(&rt), ["prune", "github-prior-art", "humanizer"]);
    key(&mut rt, Key::Down);
    key(&mut rt, Key::Enter);
    assert_eq!(rt.state.active.draft.text, "please $github-prior-art ");
    ensure!(rt.find("suggest-menu").is_none(), "the menu stayed open");
    typed(&mut rt, "it costs $5");
    ensure!(rt.find("suggest-menu").is_none(), "a price opened the menu");
    Ok(())
}

#[test]
fn a_slash_lists_commands_then_skills_and_only_skills_inside_a_message() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = desk(&dir)?;
    typed(&mut rt, "/");
    let all = rows(&rt);
    ensure!(all.contains(&"/model".into()) && all.contains(&"/compact".into()));
    ensure!(
        !all.contains(&"/prune".into()) && all.contains(&"prune".into()),
        "a skill shows twice: {all:?}"
    );
    typed(&mut rt, "then /");
    let inside = rows(&rt);
    ensure!(inside.contains(&"/model".into()) && !inside.contains(&"/compact".into()));
    typed(&mut rt, "/skill:hum");
    assert_eq!(rows(&rt), ["humanizer"]);
    typed(&mut rt, "/mod");
    key(&mut rt, Key::Tab);
    assert_eq!(rt.state.panel, Some(Panel::Picker));
    assert_eq!(rt.state.active.draft.text, "");
    Ok(())
}

#[test]
fn an_at_sign_offers_files_folders_and_threads_and_escape_closes() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = desk(&dir)?;
    let root = dir.path().to_string_lossy().into_owned();
    rt.update(|s, _| {
        for project in &mut s.data.overview.projects {
            project.roots = vec![root.clone()];
        }
        s.data.workspace = Some(7);
        s.suggest.root = Some(root.clone());
        s.suggest.entries = entries(vec!["src/main.rs".into(), "read me.md".into()]);
    });
    typed(&mut rt, "see @src");
    assert_eq!(rows(&rt), ["src", "main.rs"]);
    typed(&mut rt, "see @me.md");
    let id = rt.state.suggest.items.first().context("row")?.id.clone();
    click(&mut rt, &super::view::row_key(&id))?;
    assert_eq!(rt.state.active.draft.text, "see @\"read me.md\" ");
    let title = rt
        .state
        .data
        .overview
        .threads
        .iter()
        .find(|t| Some(t.id) != rt.state.active.target.thread)
        .context("thread")?
        .title
        .clone();
    typed(
        &mut rt,
        &format!("@{}", title.split(' ').next().context("word")?),
    );
    ensure!(rows(&rt).contains(&title), "no thread row");
    key(&mut rt, Key::Escape);
    ensure!(rt.find("suggest-menu").is_none(), "Escape left the menu");
    Ok(())
}

#[test]
fn files_bring_the_folders_they_stand_in() {
    let made = |path: &str, folder| Entry {
        path: path.into(),
        folder,
    };
    assert_eq!(
        entries(vec!["a/b/c.rs".into(), "d.rs".into()]),
        [
            made("a", true),
            made("a/b", true),
            made("a/b/c.rs", false),
            made("d.rs", false)
        ]
    );
}
