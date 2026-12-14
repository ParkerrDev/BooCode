use super::{Model, Request, parse};
use anyhow::{Context, Result};

fn teach(model: &Model, text: &str, reply: &str) -> Result<Model> {
    let intent = parse(text).context("name request")?;
    Ok(model.with(&Request::from_intent(&intent)?, reply)?)
}

fn apply(model: &Model, text: &str) -> Result<String> {
    let intent = parse(text).context("name request")?;
    Ok(model.render(&Request::from_intent(&intent)?)?)
}

#[test]
fn distinct_one_word_examples_may_still_be_ambiguous() -> Result<()> {
    let first = teach(&Model::default(), "Branch name: Mobile", "fix/mobile")?;
    let second = teach(&first, "branch name: Settings", "fix/settings")?;
    assert_eq!(second.status(), "candidate");
    assert!(apply(&second, "branch name: New project").is_err());
    let final_rule = teach(&second, "Make a branch for `Add Tests`", "fix/add-tests")?;
    assert_eq!(
        apply(&final_rule, "branch name: New project")?,
        "fix/new-project"
    );
    Ok(())
}

#[test]
fn aliases_and_case_changes_cannot_train_the_same_input_twice() -> Result<()> {
    let first = teach(&Model::default(), "identifier: Find File", "findFile")?;
    let repeated = teach(&first, "Variable name: FIND_file", "findFile")?;
    assert_eq!(repeated.examples(), 1);
    assert_eq!(repeated.status(), "candidate");
    assert!(teach(&repeated, "identifier: New file", "NEW_FILE").is_err());
    let ready = teach(&repeated, "identifier: Rename File", "renameFile")?;
    assert_eq!(apply(&ready, "identifier: Buscar Árbol")?, "buscarÁrbol");
    assert!(apply(&ready, "identifier: 2026 summary").is_err());
    Ok(())
}

#[test]
fn overlapping_stems_preserve_every_explanation() -> Result<()> {
    let first = teach(&Model::default(), "filename: aAa", "aaaaa")?;
    let ready = teach(&first, "file name: Red Boat", "ared_boata")?;
    assert_eq!(apply(&ready, "filename: White house")?, "awhite_housea");
    Ok(())
}

#[test]
fn only_a_complete_phrase_and_one_supported_name_are_reviewable() -> Result<()> {
    for phrase in [
        "file name: first/second",
        "rename `My Doc`",
        "filename: 42",
        "filename for `First` and `Second`",
        "branch name: update\nlogs",
        "identifier: A; B",
        "filename: .",
        "branch name: 😀",
        "filename:",
    ] {
        assert!(parse(phrase).is_none(), "{phrase}");
    }
    let intent = parse("Please suggest a filename for `Red Car`?").context("filename")?;
    assert!(intent.accepts_reply(" `red_car.md`\n"));
    assert!(intent.accepts_reply("**red_car.md**"));
    assert!(intent.accepts_reply("**`red_car.md`**"));
    for answer in [
        "**red_car.md** for you",
        "**red_car.md** or **red_car.txt**",
        "**red_car.md",
        "**red_car.md**\nUse this filename",
        "**red_car.md**`",
        "red_car.md for you",
        "../red_car",
        "red_car..txt",
        "red_car/a",
        "redcar\nrm",
        "unrelated",
    ] {
        assert!(!intent.accepts_reply(answer), "{answer}");
    }
    assert!(!super::may_review("branch name: car", "fix/car.lock"));
    assert!(!super::may_review("identifier: red car", "red-car"));
    Ok(())
}

#[test]
fn ambiguity_and_input_cost_are_bounded() {
    assert!(parse(&format!("filename: {}", "word ".repeat(25))).is_none());
    assert!(parse(&format!("filename: {}", "x".repeat(193))).is_none());
    assert!(!super::may_review("filename: x", &"x".repeat(32)));
    assert!(!super::may_review(
        "filename: Red Car",
        &format!("{}red_car", "x".repeat(33))
    ));
}

#[test]
fn issue_rules_need_distinct_keys_and_titles_and_only_store_digests() -> Result<()> {
    let one = teach(
        &Model::default(),
        "Branch: WEB-311 Open Reply",
        "fix/WEB-311-open-reply",
    )?;
    for (prompt, answer) in [
        ("Branch: WEB-311 Redo Draft", "fix/WEB-311-redo-draft"),
        ("Branch: WEB-55 OPEN_Reply", "fix/WEB-55-open-reply"),
    ] {
        let duplicate = teach(&one, prompt, answer)?;
        assert_eq!(duplicate.examples(), 1);
        assert_eq!(duplicate.status(), "candidate");
    }
    let two = teach(&one, "Branch: WEB-55 Save Copy", "fix/WEB-55-save-copy")?;
    let saved = serde_json::to_string(&two)?;
    for private in ["WEB", "311-", "Reply", "copy"] {
        assert!(!saved.contains(private));
    }
    let restored = serde_json::from_str(&saved)?;
    assert_eq!(
        apply(&restored, "Branch: P3-007 Load Café 2")?,
        "fix/P3-007-load-café-2"
    );
    assert_eq!(
        restored.description(),
        "APP-42 New project → fix/APP-42-new-project"
    );
    Ok(())
}

#[test]
fn ticket_can_move_but_cannot_be_invented_or_frozen() -> Result<()> {
    let one = teach(
        &Model::default(),
        "Branch: WEB-11 Open Reply",
        "work/open_reply/WEB-11",
    )?;
    let two = teach(&one, "Branch: APP-8 Save Copy", "work/save_copy/APP-8")?;
    assert_eq!(
        apply(&two, "Branch: CORE-004 Load API")?,
        "work/load_api/CORE-004"
    );
    for phrase in [
        "Missing key",
        "app-2 Redo Draft",
        "A-3 Redo Draft",
        "AB-4",
        "AB-4 12",
        "AB-4 Redo UI-2",
        "AB-4 Redo ui-2",
        "AB-4 Redo_UI-2",
        "A1-1234567890 Redo Draft",
        "33-123 Try Again",
        "A2-4 .",
        "AB-2 Try Again.",
        "AB-2 Redo API-2-Screen",
    ] {
        assert!(
            apply(&two, &format!("Branch: {phrase}")).is_err(),
            "{phrase}"
        );
    }
    for (request, name) in [
        ("Branch: Open Reply", "fix/APP-3-open-reply"),
        ("Branch: Open Reply", "work/open_reply/WEB-9"),
        ("Branch: WEB-11 Open Reply", "work/open_reply/WEB-12"),
        ("Branch: WEB-11 Open Reply", "WEB-11/WEB-11-open-reply"),
        ("Branch: WEB-11 Open Reply", "work/open_reply/WEB-11.lock"),
    ] {
        assert!(!super::may_review(request, name), "{name}");
    }
    Ok(())
}

#[test]
fn pre_ticket_revisions_remain_readable_and_unchanged() -> Result<()> {
    let raw =
        r#"{"rules":[{"prefix":"fix/","case":"lower","join":"-","suffix":""}],"inputs":["a","b"]}"#;
    let model: Model = serde_json::from_str(raw)?;
    assert_eq!(serde_json::to_string(&model)?, raw);
    assert_eq!(apply(&model, "Branch: New Plan")?, "fix/new-plan");
    assert_eq!(
        apply(&model, "Branch: WEB-9 Redo Copy")?,
        "fix/web-9-redo-copy"
    );
    Ok(())
}

#[test]
fn release_titles_bind_both_fields_and_preserve_acronyms() -> Result<()> {
    let one = teach(
        &Model::default(),
        "Release title: APP-001 fix API",
        "Fix API (APP-001)",
    )?;
    for (sample, answer) in [
        ("Release title: APP-001 try next", "Try next (APP-001)"),
        ("Release title: UI-2 fix API", "Fix API (UI-2)"),
    ] {
        assert_eq!(teach(&one, sample, answer)?.status(), "candidate");
    }
    let rule = teach(
        &one,
        "Write a release title for UI-02 save PDF",
        "Save PDF (UI-02)",
    )?;
    let stored = serde_json::to_string(&rule)?;
    assert!(!stored.contains("APP-001") && !stored.contains("save PDF"));
    let restored: Model = serde_json::from_str(&stored)?;
    assert_eq!(
        apply(&restored, "Release title for `P3-007 éditer l_API`")?,
        "Éditer l_API (P3-007)"
    );
    assert!(apply(&restored, "Branch name: P3-007 éditer l_API").is_err());
    assert!(teach(&restored, "Release title: IN-4 retry", "[IN-4] Retry").is_err());
    Ok(())
}

#[test]
fn titles_need_a_distinguishing_example_for_capitalization() -> Result<()> {
    let one = teach(&Model::default(), "Release title: UI-1 Save", "[UI-1] Save")?;
    let two = teach(&one, "Release title: NX-2 Open", "[NX-2] Open")?;
    assert_eq!(two.status(), "candidate");
    let test = "Write a release title for OS-7 fix GPU";
    assert!(apply(&two, test).is_err());
    let lower = teach(&two, "Release title: AB-4 edit", "[AB-4] edit")?;
    let upper = teach(&two, "Release title: AB-4 edit", "[AB-4] Edit")?;
    assert_eq!(apply(&lower, test)?, "[OS-7] fix GPU");
    assert_eq!(apply(&upper, test)?, "[OS-7] Fix GPU");
    Ok(())
}

#[test]
fn composer_preserves_the_boundary_between_two_commands() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let store = crate::Store::at(temp.path())?;
    for op in ["suggest", "consult", "menu name", "run", "explain"] {
        let command =
            format!("/brain {op} Release title: AP-9 fix sync\n and push changes --consent");
        let reply = store
            .brain_command(1, &command)
            .context("composer command")?;
        assert!(reply.contains("single line"));
    }
    Ok(())
}

#[test]
fn release_titles_reject_mixed_requests_and_misleading_replies() {
    for input in [
        "Release title: missing key",
        "Release title: X-2 short",
        "Release title: AB-3",
        "Release title: AA-3 duplicate AB-42",
        "Release title: RD-4 wrong. Remove project",
        "Release title: AB-1 fix\nrun this",
        "Release title: AB-6  two spaces",
        "Write a release title for ID-7 fixes and then write a branch name",
    ] {
        assert!(parse(input).is_none(), "{input}");
    }
    for text in [
        "AB-4: Fix UI",
        "[AB-3] Fix UI.",
        "Done. [AB-3] Fix UI",
        "Fix UI (AB-3) (AB-3)",
        "[AB-3] Improve UI",
        "Fix UI",
        "AB-3\nFix UI",
    ] {
        assert!(
            !super::may_review("Release title: AB-3 fix UI", text),
            "{text}"
        );
    }
    assert!(super::may_review(
        "Release title for `ID-7 save and publish media`",
        "ID-7: Save and publish media"
    ));
}
