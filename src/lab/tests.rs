use super::{History, Lab, Past, Trick};
use crate::Store;
use anyhow::Result;
use std::sync::atomic::AtomicBool;

fn past(all: &[(bool, &str)]) -> Vec<Past> {
    all.iter()
        .map(|(asked, text)| Past {
            asked: *asked,
            text: format!("{text}\n"),
        })
        .collect()
}

fn chat() -> Vec<Past> {
    past(&[
        (true, "Why is the gallery slow to open?"),
        (
            false,
            "The gallery decodes every thumbnail before it draws.",
        ),
        (true, "Write the release notes"),
        (false, "Notes written:\n```md\n# Notes\n```\nAnything else?"),
        (true, "What is the capital of France?"),
        (false, "Paris."),
    ])
}

fn on() -> Lab {
    Lab {
        on: true,
        ..Lab::default()
    }
}

#[test]
fn only_what_the_prompt_is_about_goes_along() {
    let kept = on().choose(&chat(), "Make the gallery thumbnails load faster");
    assert_eq!(kept.len(), 4, "{kept:?}");
    assert!(kept.first().is_some_and(|t| t.contains("gallery slow")));
    assert!(kept.last().is_some_and(|t| t.contains("Paris")));
    let alone = Lab { keep: 0, ..on() };
    assert_eq!(alone.choose(&chat(), "gallery thumbnails").len(), 2);
    assert_eq!(alone.choose(&chat(), "").len(), 0);
    let none = Lab {
        history: History::None,
        ..on()
    };
    assert_eq!(none.choose(&chat(), "gallery").len(), 0);
}

#[test]
fn the_newest_go_along_until_the_budget_is_spent() {
    let newest = Lab {
        history: History::Newest,
        budget: 20,
        ..on()
    };
    let kept = newest.choose(&chat(), "");
    assert_eq!(kept.len(), 2, "{kept:?}");
    let all = Lab {
        budget: 8_000,
        ..newest
    };
    assert_eq!(all.choose(&chat(), "").len(), 6);
}

#[test]
fn code_and_long_messages_are_cut() {
    let mut lab = Lab {
        history: History::Newest,
        ..on()
    };
    lab.tricks.insert(Trick::Code);
    let kept = lab.choose(&chat(), "").concat();
    assert!(kept.contains("[Code left out]") && !kept.contains("# Notes"));
    assert!(kept.contains("Anything else?"));
    lab.shorten = 5;
    let kept = lab.choose(&past(&[(true, &"é".repeat(400))]), "");
    assert!(
        kept.iter()
            .all(|t| t.len() < 60 && t.contains("[Shortened]"))
    );
}

#[test]
fn a_thread_sends_what_the_switches_say() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let seen = dir.path().join("seen");
    let profiles = serde_json::json!([{
        "name": "Agent", "command": "sh",
        "args": ["-c", format!("cat > '{}'; echo Paris", seen.display())],
    }]);
    std::fs::write(dir.path().join("providers.json"), profiles.to_string())?;
    let store = Store::at(dir.path())?;
    let id = store.thread(1, "Agent", None)?;
    let say = |prompt: &str| -> Result<String> {
        store.run(id, prompt, &AtomicBool::new(false), |_| {})?;
        Ok(std::fs::read_to_string(&seen)?)
    };
    say("The capital of France?")?;
    assert!(say("And its river?")?.contains("The capital of France?"));
    let mut lab = Lab { keep: 0, ..on() };
    lab.tricks.insert(Trick::Brief);
    store.set_lab(&lab)?;
    assert_eq!(store.lab()?, lab);
    let sent = say("Write a poem about autumn")?;
    assert!(
        !sent.contains("France") && sent.contains("few short sentences"),
        "{sent}"
    );
    let preview = store.lab_preview(id, "The river of France")?;
    assert!(
        preview.tokens > 0 && preview.tokens < preview.plain,
        "{preview:?}"
    );
    store.set_lab(&Lab { on: false, ..lab })?;
    store.set_lab_alone(id, true)?;
    assert_eq!(store.lab_preview(id, "France")?.messages, 0);
    assert!(store.lab_alone()?.contains(&id));
    let sent = say("Only this")?;
    assert!(!sent.contains("France"), "{sent}");
    assert!(store.lab_alone()?.is_empty());
    assert!(say("And now?")?.contains("France"));
    Ok(())
}
