use super::{
    App, Reader, Said, count,
    read::{claude, codex, drop_templates, typed},
};
use crate::Store;
use serde_json::json;

fn said(at: i64, body: &str) -> Said {
    Said {
        at: Some(at),
        app: App::Claude,
        body: body.to_owned(),
    }
}

#[test]
fn only_what_a_person_typed_is_kept() {
    let line = |extra: serde_json::Value, text: &str| {
        let mut v = json!({"type":"user","message":{"role":"user","content":text}});
        if let (Some(v), Some(extra)) = (v.as_object_mut(), extra.as_object()) {
            v.extend(extra.clone());
        }
        claude(&v)
    };
    assert_eq!(line(json!({}), "fix it"), Some("fix it".into()));
    for extra in [
        json!({"isMeta": true}),
        json!({"isSidechain": true}),
        json!({"isCompactSummary": true}),
        json!({"promptSource": "system"}),
    ] {
        assert_eq!(line(extra, "fix it"), None);
    }
    let sent = "[File: notes.txt; ref=1]\nread the notes";
    assert_eq!(typed(sent), Some("read the notes".into()));
    let text = "<system-reminder>secret plan</system-reminder>\nfix a < b";
    assert_eq!(typed(text), Some("fix a < b".into()));
    for added in [
        "<task-notification>done</task-notification>",
        "# AGENTS.md instructions",
        "/clear",
        "Delegated task finished. Read the result.",
        "[Historical user; user_message; thread=1] go on",
        "Act as the research sub-agent for this task.",
        "  ",
    ] {
        assert_eq!(typed(added), None);
    }
    let asked = |role: &str| {
        codex(&json!({"payload":{"type":"message","role":role,
            "content":[{"type":"input_text","text":"go on"}]}}))
    };
    assert_eq!(asked("user"), Some("go on".into()));
    assert_eq!(asked("developer"), None);
}

#[test]
fn habits_count_prompts_sentences_words_and_phrases() {
    let all = [
        said(3_600, "Fix this. The model picker is wrong"),
        said(7_200, "fix this! Now the model picker is slow"),
        said(7_300, "Continue"),
        said(90_000, "continue"),
        said(90_100, "Open the model picker\n```\nfix this fix this\n```"),
    ];
    let habits = count(&all, None, 0);
    assert_eq!((habits.prompts, habits.days), (5, 2));
    assert_eq!(habits.hour, Some(1));
    assert_eq!(habits.longest, 12);
    assert_eq!(habits.middle, 9);
    let first = |rows: &[super::Often]| rows.first().map(|o| (o.words.clone(), o.times));
    assert_eq!(first(&habits.repeated), Some(("continue".into(), 2)));
    assert_eq!(first(&habits.sentences), Some(("fix this!".into(), 2)));
    assert_eq!(first(&habits.phrases), Some(("model picker".into(), 3)));
    assert_eq!(first(&habits.common), Some(("model".into(), 3)));
    assert_eq!(count(&all, Some(90_000), 0).prompts, 2);
    assert_eq!(count(&[], None, 0), super::Habits::default());
}

#[test]
fn a_long_prompt_that_keeps_returning_is_a_schedule() {
    let long = "check the site and write a report ".repeat(12);
    let mut all: Vec<_> = (0..3).map(|day| said(day * 90_000, &long)).collect();
    all.extend((0..3).map(|day| said(day * 90_000, "continue")));
    all.push(said(5, &format!("{long} once")));
    drop_templates(&mut all);
    assert_eq!(all.len(), 4);
}

/// One session a person had with Codex and one another agent started.
fn codex_sessions(folder: &std::path::Path) -> anyhow::Result<()> {
    std::fs::create_dir_all(folder)?;
    let asked = json!({"timestamp":"1970-01-01T04:00:00Z","payload":{"type":"message",
        "role":"user","content":[{"type":"input_text","text":"from codex"}]}});
    for (name, kind) in [("mine", "user"), ("helper", "subagent")] {
        let meta = json!({"type":"session_meta","payload":{"thread_source":kind}});
        std::fs::write(
            folder.join(format!("{name}.jsonl")),
            format!("{meta}\n{asked}\n"),
        )?;
    }
    Ok(())
}

#[test]
fn a_reader_finds_every_app_once() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path().join("app"))?;
    let thread = store.thread(1, "Codex", None)?;
    store.write(|db| {
        db.execute(
            "INSERT INTO messages(thread,role,body) VALUES(?,'user','hello there')",
            [thread],
        )?;
        db.execute("UPDATE message_times SET at=1000", [])?;
        Ok(())
    })?;
    let line = |at: &str, body: &str| {
        json!({"type":"user","timestamp":at,"message":{"role":"user","content":body}}).to_string()
    };
    let claude = dir.path().join("claude");
    std::fs::create_dir_all(claude.join("one/subagents"))?;
    let chat = claude.join("one/a.jsonl");
    std::fs::write(
        &chat,
        format!(
            "{}
{}
",
            line("1970-01-01T00:16:45Z", "hello there"),
            line("1970-01-01T02:00:00Z", "and more")
        ),
    )?;
    std::fs::write(
        claude.join("one/subagents/b.jsonl"),
        line("1970-01-01T03:00:00Z", "a helper"),
    )?;
    let codex = dir.path().join("codex");
    codex_sessions(&codex)?;
    let roots = || {
        [(claude.clone(), App::Claude), (codex.clone(), App::Codex)]
            .into_iter()
            .collect()
    };
    let mut reader = Reader::default();
    let said = reader.gather(&store, roots())?;
    let bodies: Vec<_> = said.iter().map(|s| (s.app, s.body.as_str())).collect();
    assert_eq!(
        bodies,
        [
            (App::BooCode, "hello there"),
            (App::Claude, "and more"),
            (App::Codex, "from codex")
        ]
    );
    std::fs::remove_file(chat)?;
    assert_eq!(reader.gather(&store, roots())?.len(), 2);
    Ok(())
}

#[test]
fn what_was_written_on_another_computer_is_no_habit_of_this_one() -> crate::Result<()> {
    use crate::away::{Guest, Line, Origin};
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    let at = Origin {
        device: "a".repeat(32),
        thread: 7,
    };
    let copy = store.open_copy(&at, &Guest::default())?;
    let line = Line {
        id: 3,
        role: "user".into(),
        body: "Repaint the wall".into(),
    };
    store.update_copy(copy, &[line], true)?;
    assert_eq!(store.own_prompts()?, [] as [crate::habits::Said; 0]);
    Ok(())
}
