use super::*;
use crate::routines::Job;

fn write(store: &Store, id: &str, text: &str) -> Result<PathBuf> {
    let folder = store.extension_home().join(id);
    std::fs::create_dir_all(&folder)?;
    std::fs::write(folder.join(FILE), text)?;
    Ok(folder)
}

#[test]
fn an_extension_runs_only_when_it_is_on() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    let folder = write(
        &store,
        "shout",
        r#"{"name":"Shout","before-send":"tr a-z A-Z","tell":"Be loud",
         "on":{"app-started":"printf %s \"$BOOCODE_EVENT $SETTING_WORD\" > heard"},
         "settings":[{"key":"word","title":"Word","start":"hey"}],
         "routines":[{"title":"Beat","when":"every minute","run":"true"}],
         "servers":{"loud":{"command":"x","env":{"A":"$word","B":"$none"}}}}"#,
    )?;
    assert_eq!(store.before_send(None, "hi")?, "hi");
    store.fire(Event::AppStarted, None);
    assert_eq!(store.routines()?.len(), 0);
    store.set_extension("shout", true)?;
    assert_eq!(store.before_send(None, "hi")?, "HI");
    assert!(
        store
            .set_extension_setting("shout", "nope", Value::Null)
            .is_err()
    );
    store.set_extension_setting("shout", "word", "you".into())?;
    store.fire(Event::AppStarted, None);
    let heard = folder.join("heard");
    for _ in 0..200 {
        if heard.metadata().is_ok_and(|m| m.len() > 0) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(std::fs::read_to_string(heard)?, "app-started you");
    let routines = store.routines()?;
    assert_eq!(
        routines.first().map(|r| &r.job),
        Some(&Job::Run("true".into()))
    );
    let db = store.db()?;
    assert_eq!(store.extension_servers(&db)?.len(), 1);
    let cmd = store.extension_server("shout", "loud")?;
    let env: Vec<_> = cmd.get_envs().filter_map(|(k, v)| Some((k, v?))).collect();
    assert_eq!(
        env,
        [
            ("A".as_ref(), "you".as_ref()),
            ("B".as_ref(), "$none".as_ref())
        ]
    );
    let words = store.extension_words(&db)?.unwrap_or_default();
    assert!(words.contains("Be loud"), "{words}");
    Ok(())
}

#[test]
fn mistakes_are_named_and_hold_a_prompt_back() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    write(&store, "typo", r#"{"name":"Typo","onn":{}}"#)?;
    let problem = store.extension("typo")?.problem.unwrap_or_default();
    assert!(
        problem.contains("onn") && problem.contains("expected"),
        "{problem}"
    );
    assert!(store.set_extension("typo", true).is_err());
    write(
        &store,
        "needy",
        r#"{"name":"Needy","needs":["no-such-command-here"]}"#,
    )?;
    assert!(store.set_extension("needy", true).is_err());
    write(
        &store,
        "guard",
        r#"{"name":"Guard","before-send":"echo Not now >&2; exit 1"}"#,
    )?;
    store.set_extension("guard", true)?;
    let held = store.before_send(None, "x").err().map(|e| e.to_string());
    assert_eq!(held.as_deref(), Some("Guard: Not now"));
    assert!(store.new_extension("../up", "Up").is_err());
    store.new_extension("mine", "Mine")?;
    assert_eq!(store.extension("mine")?.problem, None);
    Ok(())
}

#[test]
fn skills_are_linked_and_only_ours_are_taken_away() -> Result<()> {
    let home = tempfile::tempdir()?;
    let folder = home.path().join("ext");
    for name in ["mine", "taken"] {
        std::fs::create_dir_all(folder.join("skills").join(name))?;
        std::fs::write(folder.join("skills").join(name).join("SKILL.md"), "x")?;
    }
    let place = home.path().join(".claude/skills");
    std::fs::create_dir_all(place.join("taken"))?;
    link_skills(home.path(), &folder, true)?;
    assert!(place.join("mine/SKILL.md").is_file() && !place.join("taken/SKILL.md").exists());
    link_skills(home.path(), &folder, false)?;
    assert!(!place.join("mine").exists() && place.join("taken").is_dir());
    Ok(())
}

#[test]
fn a_panel_is_text_or_rows() -> Result<()> {
    assert_eq!(View::read("a\nb")?.rows.len(), 2);
    let rows = View::read(
        r#"[{"title":"T"},{"bar":0.5,"label":"x"},{"line":[{"button":"Go","run":"true"}]}]"#,
    )?;
    assert_eq!(rows.rows.len(), 3);
    assert!(View::read(r#"[{"nope":1}]"#).is_err());
    assert_eq!(view::color("#fff"), Some([255; 4]));
    assert_eq!(view::color("#01020304"), Some([1, 2, 3, 4]));
    assert_eq!(view::color("red"), None);
    Ok(())
}

/// What the skill shows agents is what the app reads.
#[test]
fn the_skill_teaches_the_real_format() -> Result<()> {
    let skill = include_str!("../../integrations/boocode/skill/boocode-extensions/SKILL.md");
    let mut examples = skill
        .split("```json\n")
        .skip(1)
        .filter_map(|part| part.split("```").next());
    let manifest = examples.next().unwrap_or_default();
    let folder = tempfile::tempdir()?;
    std::fs::write(folder.path().join(FILE), manifest)?;
    let read = Manifest::read(folder.path())?;
    assert_eq!(read.panels.len(), 1);
    assert_eq!(read.look.corners, Some(6.));
    assert_eq!(
        View::read(examples.next().unwrap_or_default())?.rows.len(),
        8
    );
    let make = include_str!("../../integrations/boocode/skill/boocode-make/SKILL.md");
    let part = make.split("```json\n").nth(1);
    let server = part.and_then(|p| p.split("```").next()).unwrap_or_default();
    std::fs::write(folder.path().join(FILE), server)?;
    assert_eq!(Manifest::read(folder.path())?.servers.len(), 1);
    Ok(())
}
