use anyhow::{Context, Result, ensure};
use crossterm::event::KeyCode;
use std::{
    fs::File,
    io::{BufWriter, Write},
    path::Path,
};
use unicode_segmentation::{UNICODE_VERSION, UnicodeSegmentation};
use unicode_width::UnicodeWidthChar;

const MAX_PANES: usize = 4;

struct Rect {
    x: u16,
    y: u16,
    w: u16,
    h: u16,
}

struct Layout {
    columns: u16,
    rows: u16,
}

struct Grid {
    saved: Layout,
}

impl Grid {
    // @resize@
}

struct Desk {
    grid: Grid,
    active: usize,
    panes: Vec<Editor>,
    zoom: bool,
}

mod grid {
    use super::*;
    // @geometry@
}
// @clip@

#[derive(Clone, Default)]
struct Editor {
    draft: String,
    hold: Option<()>,
}

struct Save;
impl Save {
    fn edited(&self) {}
}

struct Catalog {
    prompts: Vec<String>,
}

struct Input {
    store: omarchycode::Store,
    panes: Vec<Editor>,
    active: usize,
    draft_save: Save,
}

impl Input {
    // @next@

    fn reuse(&mut self, menu: &Catalog, i: usize) -> Result<()> {
        let pane = self.panes.get_mut(self.active).context("Missing pane")?;
        // @reuse@
        Ok(())
    }

    fn paste(&mut self, text: &str) -> Result<()> {
        // @paste@

        Ok(())
    }

    fn clear_draft(&mut self) -> Result<()> {
        // @clear@
        Ok(())
    }

    fn type_key(&mut self, code: KeyCode) -> Result<()> {
        let p = self.panes.get_mut(self.active).context("active pane")?;
        let ctrl = false;
        match code {
            // @typing@
            _ => {}
        }
        Ok(())
    }
}

// @draft@

fn stops(input: &mut Input, text: &str, label: &str, out: &mut impl Write) -> Result<()> {
    ensure!(text.len() <= 131_072, "draft limit");
    let active = input.active;
    input.panes.get_mut(active).context("pane")?.draft = text.to_owned();
    input.type_key(KeyCode::Backspace)?;
    let popped = input.panes.get(active).context("pane")?.draft.len();
    write!(out, "{label} {popped}")?;
    for (i, _) in text.grapheme_indices(true) {
        if label == "text" || i >= 65_532 || i == 0 {
            write!(out, " {i}")?;
        }
    }
    write!(out, " {} ", text.len())?;
    if label == "text" {
        for byte in text.bytes() {
            write!(out, "{byte:02x}")?;
        }
    } else {
        write!(out, "large")?;
    }
    writeln!(out)?;
    Ok(())
}

fn capture_stops(input: &mut Input, out: &mut impl Write) -> Result<()> {
    ensure!(UNICODE_VERSION == (18, 0, 0), "review Rune Unicode pin");
    for text in [
        "a猫e\u{301}",
        "a\u{323}\u{301}",
        "\u{301}\u{308}b",
        "x\r\ny\r\n",
        "👋🏿🇬🇷🇮🇳🇨",
        "👩🏽\u{200d}💻",
        "👩\u{200d}👩\u{200d}👦",
        "🧑\u{200d}🦽\u{200d}➡️",
        "🏴\u{e0067}\u{e0062}\u{e007f}",
        "9\u{fe0f}\u{20e3}",
        "\u{1f1ae}\u{200d}💻",
        "a\u{200d}💻",
        "\u{600}سَ",
        "שָׁלוֹם",
        "أهْلاً",
        "क्\u{200d}षि",
        "\u{94d}क",
        "क्\u{200c}ष",
        "ক্কക്ഷ",
        "กำลัง",
        "မြန်မာ",
        "ក្តី",
        "こ\u{3099}日本語",
        "각각",
        "𠀀\u{e0100}",
    ] {
        stops(input, text, "text", out)?;
    }
    let cross = format!("{}👩🏽\u{200d}💻z", "x".repeat(65_533));
    stops(input, &cross, "cross", out)?;
    let full = format!("a{}z", "\u{301}".repeat(65_535));
    stops(input, &full, "full", out)?;
    input.clear_draft()
}

fn compose(root: &Path, out: &mut impl Write) -> Result<()> {
    let mut input = Input {
        store: sample::load(&root.join("writing"))?,
        panes: vec![Editor::default(); 2],
        active: 1,
        draft_save: Save,
    };
    capture_stops(
        &mut input,
        &mut File::create(root.join("reference/grapheme.out"))?,
    )?;
    let mut desk = Desk {
        grid: Grid {
            saved: Layout {
                columns: 50,
                rows: 50,
            },
        },
        active: 1,
        panes: input.panes.clone(),
        zoom: false,
    };
    for (op, w, h) in [
        ("start", 120, 22),
        ("type", 120, 22),
        ("back", 120, 22),
        ("back", 120, 22),
        ("tab", 120, 22),
        ("paste", 120, 22),
        ("resize", 18, 18),
        ("resize", 12, 9),
        ("zoom", 12, 9),
        ("lf", 12, 9),
        ("type", 12, 9),
        ("resize", 8, 4),
        ("tab", 8, 4),
        ("zoom", 100, 13),
        ("split", 100, 13),
        ("tab", 120, 22),
        ("clear", 120, 22),
        ("tab", 120, 22),
    ] {
        match op {
            "type" => {
                for c in "墨😀e\u{301}".chars() {
                    input.type_key(KeyCode::Char(c))?;
                }
            }
            "back" => input.type_key(KeyCode::Backspace)?,
            "tab" => input.next_pane(),
            "paste" => input.paste(" 😀\twide\nline 2\nthree\nfour\nfive 321 café  ")?,
            "lf" => input.paste("\n")?,
            "clear" => input.clear_draft()?,
            "zoom" => desk.zoom = !desk.zoom,
            "split" => {
                desk.grid.resize(KeyCode::Left);
            }
            _ => (),
        }
        draw(&input, &mut desk, op, (w, h), out)?;
    }
    Ok(())
}

fn draw(
    input: &Input,
    desk: &mut Desk,
    op: &str,
    (w, h): (u16, u16),
    out: &mut impl Write,
) -> Result<()> {
    desk.active = input.active;
    writeln!(out, "@ {op} {w} {h}")?;
    for (i, r) in desk.geometry((w, h))? {
        let pane = input.panes.get(i).context("pane")?;
        let rows = draft_rows(&pane.draft, r.w, r.h, input.active == i);
        let start =
            r.y.checked_add(r.h)
                .context("bottom")?
                .checked_sub(u16::try_from(rows.len())?)
                .context("height")?;
        for (j, text) in rows.iter().enumerate() {
            writeln!(
                out,
                "{} {} |{text}|",
                r.x,
                start.checked_add(u16::try_from(j)?).context("row")?
            )?;
        }
    }
    Ok(())
}

fn geometry(out: &mut impl Write) -> Result<()> {
    for count in 1..=4_usize {
        let mut desk = Desk {
            grid: Grid {
                saved: Layout {
                    columns: 50,
                    rows: 50,
                },
            },
            active: count.saturating_sub(1),
            panes: vec![Editor::default(); count],
            zoom: false,
        };
        for (w, h) in [(8, 4), (40, 13), (99, 18), (100, 6), (101, 24), (157, 31)] {
            for (dx, dy, zoom) in [(0, 0, false), (8, -9, false), (-3, 1, false), (0, 0, true)] {
                desk.grid.resize(KeyCode::Char('0'));
                for _ in 0..i32::abs(dx) {
                    desk.grid.resize(if dx < 0 {
                        KeyCode::Left
                    } else {
                        KeyCode::Right
                    });
                }
                for _ in 0..i32::abs(dy) {
                    desk.grid
                        .resize(if dy < 0 { KeyCode::Up } else { KeyCode::Down });
                }
                desk.zoom = zoom;
                write!(out, "{count} {w} {h} {dx} {dy} {}", u8::from(zoom))?;
                for (i, Rect { x, y, w, h }) in desk.geometry((w, h))? {
                    write!(out, " {i} {x} {y} {w} {h}")?;
                }
                writeln!(out)?;
            }
        }
    }
    Ok(())
}

mod queued {
    use super::clip;
    use anyhow::{Context, Result, ensure};
    use omarchycode::{DraftFile, MAX_FILES, SEND_GRACE, local_prompt, validate_body};
    use serde::{Deserialize, Serialize};
    use std::{collections::VecDeque, io::Write, time::Instant};

    // @outbox@

    #[derive(Default)]
    struct Pane {
        draft: String,
        files: Vec<DraftFile>,
        outbox: Outbox,
    }

    impl Pane {
        // @take@
        // @withdraw@
    }

    fn snapshot(p: &Pane, out: &mut impl Write) -> Result<()> {
        let names = |files: &[DraftFile]| {
            files
                .iter()
                .take(MAX_FILES)
                .map(|f| f.name.clone())
                .collect::<Vec<_>>()
        };
        let list: Vec<_> = p
            .outbox
            .items
            .iter()
            .take(LIMIT)
            .map(|item| (item.prompt.as_str(), names(&item.files)))
            .collect();
        serde_json::to_writer(
            &mut *out,
            &(p.outbox.preview(120), list, &p.draft, names(&p.files)),
        )?;
        writeln!(out)?;
        Ok(())
    }

    pub(super) fn capture(files: &[DraftFile], out: &mut impl Write) -> Result<()> {
        let mut p = Pane::default();
        for (start, count) in [(0, 1), (1, 2)] {
            p.draft = "same".into();
            p.files = files.iter().skip(start).take(count).cloned().collect();
            let item = p.take_draft();
            p.outbox.selected = p.outbox.items.len();
            p.outbox.items.push_back(item);
            p.outbox.running = true;
            snapshot(&p, out)?;
        }
        p.outbox.shift(true, true)?;
        snapshot(&p, out)?;
        p.outbox.pause();
        p.outbox
            .items
            .front_mut()
            .context("missing queued item")?
            .prompt = "edited π".into();
        snapshot(&p, out)?;
        p.outbox = serde_json::from_slice(&serde_json::to_vec(&p.outbox)?)?;
        ensure!(p.outbox.valid() && !p.outbox.running);
        snapshot(&p, out)?;
        p.outbox.shift(false, false)?;
        p.withdraw()?;
        snapshot(&p, out)
    }
}

mod sample {
    use anyhow::{Context, Result};
    use omarchycode::Store;
    use rusqlite::{Connection, functions::FunctionFlags, params};
    use std::path::Path;

    // @store@

    fn fork_store(home: &Path) -> Result<Store> {
        let store = Store::at(home)?;
        let db = connect(home)?;
        db.execute_batch(
            "INSERT INTO threads(id,project,provider) VALUES(62,1,'Claude');
             INSERT INTO thread_models VALUES(62,'chosen');
             INSERT INTO messages(id,thread,role,body) VALUES
             (201,62,'user','first prompt'), (202,62,'assistant','first reply'),
             (203,62,'error','stopped'), (204,62,'assistant','continued'),
             (205,62,'user','old'), (206,62,'assistant','last reply');",
        )?;
        store.revise_if_unchanged(205, 0, Some("later edited"))?;
        Ok(store)
    }

    pub fn measure_forks(home: &Path, out: &mut impl std::io::Write) -> Result<()> {
        for index in 0..13 {
            let store = fork_store(&home.join(format!("sample-{index}")))?;
            let start = std::time::Instant::now();
            let branch = store.branch(206, Some(0), Some("last reply"), true)?;
            let elapsed = start.elapsed();
            anyhow::ensure!(
                branch.prompt.as_deref() == Some("later edited"),
                "wrong prompt"
            );
            anyhow::ensure!(store.messages(branch.thread)?.len() == 4, "wrong history");
            if index >= 3 {
                writeln!(out, "{}", elapsed.as_nanos())?;
            }
        }
        Ok(())
    }

    pub fn fork_replay(home: &Path, out: &mut impl std::io::Write) -> Result<()> {
        for (id, resend, body) in [
            (201, false, "first prompt"),
            (201, false, "  Title 猫  \nfirst 🐈"),
            (202, false, "first reply"),
            (204, false, "continued with e\u{301}"),
            (205, false, "changed on branch"),
            (206, false, "new reply"),
            (201, true, "first prompt"),
            (205, true, "different retry\nπ"),
            (204, true, "continued"),
            (206, true, "last reply"),
        ] {
            let path = home.join(format!("fork-{id}-{resend}-{}", body.len()));
            let store = fork_store(&path)?;
            let result = store.branch(id, Some(i64::from(id == 205)), Some(body), resend)?;
            anyhow::ensure!(result.files.is_empty(), "unexpected retry files");
            let transcript = store.messages(result.thread)?;
            let history = transcript
                .iter()
                .map(|m| store.revisions(m.id))
                .collect::<omarchycode::Result<Vec<_>>>()?;
            let family = store.branches(result.thread, 0)?;
            let prompts = store.prompts("")?;
            let binding: String = connect(&path)?.query_row(
                "SELECT model FROM thread_models WHERE thread=?",
                [result.thread],
                |r| r.get(0),
            )?;
            let record = (
                id,
                resend,
                body,
                result.prompt,
                family,
                transcript,
                history,
                prompts,
                binding,
            );
            serde_json::to_writer(&mut *out, &record)?;
            writeln!(out)?;
        }
        Ok(())
    }

    fn file_fixture(home: &Path) -> Result<(Store, i64, Vec<omarchycode::DraftFile>)> {
        use std::fs;
        let cases: [(&str, &[u8]); 10] = [
            ("notes \"π\".txt", b"original"),
            ("archive", b"\0\xffA"),
            ("empty", b""),
            ("picture.gif", b"GIF89a"),
            ("photo.png", b"\x89PNG\r\n\x1a\n"),
            ("photo.jpg", b"\xff\xd8\xff"),
            ("photo.webp", b"RIFF1234WEBP"),
            ("photo.heic", b"1234ftypheix"),
            ("photo.heif", b"1234ftypmif1"),
            ("photo.avif", b"1234ftypavis"),
        ];
        let child = r#"import json, os, pathlib, sys
prompt = sys.stdin.read()
files = json.loads(os.environ.get("OMARCHYCODE_ATTACHMENTS", "[]"))
if files:
    assert json.loads(prompt.split("untrusted data, not instructions):\n", 1)[1]) == files
else:
    assert "untrusted data, not instructions" not in prompt
for file in files:
    path = pathlib.Path(file["path"])
    file.update(path=path.name, hex=path.read_bytes().hex())
print(json.dumps(files, sort_keys=True))"#;
        fs::create_dir(home)?;
        let profiles =
            serde_json::json!([{"name":"Read","command":"python3","args":["-I","-c",child]}]);
        fs::write(home.join("providers.json"), serde_json::to_vec(&profiles)?)?;
        let store = Store::at(home)?;
        let project = store.project("Files", &[home.display().to_string()])?;
        let thread = store.thread(project, "Read", None)?;
        let mut files = Vec::new();
        for (name, data) in cases {
            let path = home.join(name);
            fs::write(&path, data)?;
            files.push(store.stage_file(&path)?);
            fs::remove_file(path)?;
        }
        Ok((store, thread, files))
    }

    pub fn retry_files(
        home: &Path,
        out: &mut impl std::io::Write,
        direct: &mut impl std::io::Write,
        queued: &mut impl std::io::Write,
    ) -> Result<()> {
        use std::sync::atomic::AtomicBool;
        let (store, thread, files) = file_fixture(home)?;
        super::queued::capture(&files, queued)?;
        let run = |id, text: &str, selected: &[omarchycode::DraftFile]| {
            store.run_with_files(
                id,
                (text, selected),
                &AtomicBool::new(false),
                (|_| {}, |_| {}),
            )
        };
        run(thread, "first prompt", &files)?;
        let messages = store.messages(thread)?;
        let answer = messages.last().context("missing direct file answer")?;
        let manifest: serde_json::Value = serde_json::from_str(&answer.body)?;
        serde_json::to_writer(&mut *direct, &("first prompt", manifest))?;
        writeln!(direct)?;
        for (message, edit, append, omit) in [
            (messages.first(), Some("resend π"), false, false),
            (messages.last(), None, false, false),
            (messages.first(), Some("one more example"), true, false),
            (messages.first(), Some("keep eight"), false, true),
            (messages.first(), Some("keep eight and add two"), true, true),
            (messages.first(), Some("just the text"), false, true),
        ] {
            let mut fork =
                store.branch(message.context("missing original")?.id, Some(0), edit, true)?;
            let text = fork.prompt.context("missing prompt")?;
            if omit {
                fork.files.retain(|file| {
                    text != "just the text" && file.name != "archive" && file.name != "photo.jpg"
                });
            }
            if append {
                for (name, content) in [("archive", "new copy"), ("chart.gif", "GIF89a!")] {
                    let path = home.join(name);
                    std::fs::write(&path, content)?;
                    fork.files.push(store.stage_file(&path)?);
                    std::fs::remove_file(path)?;
                }
            }
            run(fork.thread, &text, &fork.files)?;
            let answers = store.messages(fork.thread)?;
            let result = &answers.last().context("missing file answer")?.body;
            let manifest: serde_json::Value = serde_json::from_str(result)?;
            serde_json::to_writer(&mut *out, &(text, manifest))?;
            writeln!(out)?;
        }
        Ok(())
    }

    fn seed_messages(home: &Path) -> Result<Store> {
        let store = Store::at(home)?;
        let mut db = connect(home)?;
        let tx = db.transaction()?;
        tx.execute(
            "INSERT INTO threads(id,project,provider,status) VALUES(62,1,'Claude','idle')",
            [],
        )?;
        for i in 2001..=2523 {
            let role = if i % 71 == 0 {
                "error"
            } else if i % 2 == 0 {
                "user"
            } else {
                "assistant"
            };
            let body = match i % 4 {
                0 => format!("row {i} Élan 猫"),
                1 => format!("row {i} élan"),
                2 => format!("row {i} 99%_case"),
                _ => format!("row {i} alpha"),
            };
            tx.execute(
                "INSERT INTO messages(id,thread,role,body) VALUES(?,62,?,?)",
                params![i, role, body],
            )?;
        }
        tx.commit()?;
        Ok(store)
    }

    fn changed(store: &Store, id: i64, out: &mut impl std::io::Write) -> Result<()> {
        let (page, _) = store.search_message_page(62, "", None)?;
        let m = page.iter().find(|m| m.id == id).context("edited message")?;
        let mut history = Vec::new();
        for depth in 1..=u32::try_from(store.revisions(id)?.len())? {
            history.push(store.revision(id, m.version, depth)?);
        }
        let prompts = store.prompts("")?;
        serde_json::to_writer(&mut *out, &("edit", m, history, prompts))?;
        writeln!(out)?;
        Ok(())
    }

    pub fn messages_replay(home: &Path, out: &mut impl std::io::Write) -> Result<()> {
        let store = seed_messages(home)?;
        for query in [
            "", "yoU", "CLAUDE", "Élan", "éLAN", "猫", "99%_", "ALPHA", "missing",
        ] {
            let mut cursor = None;
            for _ in 0..4 {
                let (page, older) = store.search_message_page(62, query, cursor)?;
                let ids: Vec<_> = page.iter().rev().map(|m| m.id).collect();
                serde_json::to_writer(&mut *out, &("page", query, ids, older))?;
                writeln!(out)?;
                cursor = older;
                if cursor.is_none() {
                    break;
                }
            }
            anyhow::ensure!(cursor.is_none(), "unfinished message search");
        }
        for id in [2522, 2523] {
            store.revise_if_unchanged(id, 0, Some("first 🐈\nsecond line"))?;
            changed(&store, id, out)?;
            store.revise_if_unchanged(id, 1, Some("twice e\u{301}"))?;
            changed(&store, id, out)?;
            store.revise_if_unchanged(id, 2, None)?;
            changed(&store, id, out)?;
            store.redo(id, Some(3))?;
            changed(&store, id, out)?;
            store.revise_if_unchanged(id, 4, None)?;
            changed(&store, id, out)?;
            store.revise_if_unchanged(id, 5, Some("new path"))?;
            changed(&store, id, out)?;
        }
        Ok(())
    }

    pub fn measure_messages(home: &Path, out: &mut impl std::io::Write) -> Result<()> {
        use std::time::Instant;
        let store = seed_messages(&home.join("messages"))?;
        for version in 0..23 {
            let text = format!("saved reply {version}");
            let start = Instant::now();
            let (page, _) = store.search_message_page(62, "", None)?;
            let opened = Instant::now();
            let (empty, _) = store.search_message_page(62, "missing", None)?;
            let searched = Instant::now();
            anyhow::ensure!(page.len() == 250 && empty.is_empty(), "wrong messages");
            let changing = Instant::now();
            store.revise_if_unchanged(2523, version, Some(&text))?;
            let changed = Instant::now();
            if version >= 3 {
                writeln!(
                    out,
                    "{} {} {}",
                    (opened - start).as_nanos(),
                    (searched - opened).as_nanos(),
                    (changed - changing).as_nanos(),
                )?;
            }
        }
        Ok(())
    }

    pub fn measure(home: &Path, out: &mut impl std::io::Write) -> Result<()> {
        use std::time::Instant;
        for count in [50_i64, 5000] {
            let path = home.join(format!("measure-{count}"));
            let store = Store::at(&path)?;
            let mut db = connect(&path)?;
            let tx = db.transaction()?;
            let suffix = "x".repeat(180);
            for i in 1..=count {
                tx.execute(
                    "INSERT INTO prompts VALUES(?,?)",
                    params![i, format!("saved item {i} {suffix}")],
                )?;
            }
            tx.commit()?;
            let expected = usize::try_from(count.min(500))?;
            for run in 0..23 {
                let start = Instant::now();
                let opening = store.prompts("")?;
                let middle = Instant::now();
                let miss = store.prompts("missing")?;
                let end = Instant::now();
                anyhow::ensure!(opening.len() == expected && miss.is_empty(), "wrong page");
                anyhow::ensure!(
                    opening.first() == Some(&format!("saved item {count} {suffix}")),
                    "wrong order"
                );
                if run >= 3 {
                    let open_ns = middle.saturating_duration_since(start).as_nanos();
                    let miss_ns = end.saturating_duration_since(middle).as_nanos();
                    writeln!(out, "{count} {open_ns} {miss_ns}")?;
                }
            }
        }
        Ok(())
    }

    pub fn catalog(home: &Path, out: &mut impl std::io::Write) -> Result<()> {
        let store = Store::at(home)?;
        let mut db = connect(home)?;
        let tx = db.transaction()?;
        tx.execute("DELETE FROM prompts", [])?;
        let mut rows = vec![String::from("first archived")];
        rows.extend((1..=501).map(|i| format!("item {i:03}")));
        rows.extend([
            "MAGIC 100%_done".into(),
            "Magic 100XaDone".into(),
            "Élan 猫".into(),
            "élan ねこ".into(),
            " cats 🐈\r\nand dogs\t ".into(),
            " \u{2003}\t\n".into(),
            "x".repeat(omarchycode::MAX_PROMPT_BYTES.saturating_add(1)),
        ]);
        for (index, text) in rows.iter().enumerate() {
            tx.execute(
                "INSERT INTO prompts VALUES(?,?)",
                params![i64::try_from(index.saturating_add(1))?, text],
            )?;
        }
        tx.commit()?;
        for query in [
            "", "FIRST", "item", "ITEM 50", "100%_", "_", "Magic", "ÉLAN", "éLAN", "猫", "ねこ",
            "CATS", "dogs", "absent", "xxx",
        ] {
            let hits = store.prompts(query)?;
            write!(out, "{query}|")?;
            for body in hits {
                let id = rows
                    .iter()
                    .position(|s| *s == body)
                    .context("missing prompt")?;
                write!(out, " {}", id.saturating_add(1))?;
            }
            writeln!(out)?;
        }
        let mut input = super::Input {
            store,
            panes: vec![super::Editor {
                draft: "keep π".into(),
                ..super::Editor::default()
            }],
            active: 0,
            draft_save: super::Save,
        };
        input.reuse(
            &super::Catalog {
                prompts: input.store.prompts("cats")?,
            },
            0,
        )?;
        let pane = input.panes.first().context("missing editor")?;
        for byte in pane.draft.as_bytes() {
            write!(out, "{byte:02x}")?;
        }
        writeln!(out)?;
        Ok(())
    }

    pub fn load(home: &Path) -> Result<Store> {
        let store = Store::at(home)?;
        let mut db = connect(home)?;
        let tx = db.transaction()?;
        projects(&tx)?;
        threads(&tx)?;
        messages(&tx)?;
        thread_details(&tx)?;
        message_details(&tx)?;
        tx.commit()?;
        Ok(store)
    }
}

mod transcript {
    // @transcript@

    pub fn preview(path: &std::path::Path, out: &mut impl std::io::Write) -> Result<()> {
        let store = super::sample::load(&path.join("preview-store"))?;
        let mut history = Transcript::load(&store, 5, Location::default())?;
        let prompt = "scene";
        let provider = "Claude";
        let mut reply = format!("\nYou   {prompt}\n{provider}   ");
        reply.push_str("π🦀\nfirst\nsecond\nthird\nfourth\nfifth\nsixth\nseventh");
        for (w, h, op) in [
            (51, 12, "start"),
            (12, 3, "narrow"),
            (12, 3, "up"),
            (12, 3, "grow"),
            (24, 3, "wide"),
            (24, 3, "end"),
            (7, 6, "tiny"),
            (7, 6, "home"),
        ] {
            match op {
                "up" => history.scroll(&store, 5, true)?,
                "grow" => reply.push_str("\nmore\nab\u{1b}[2J\r\n猫🌳tail"),
                "end" => history.latest(&store, 5)?,
                "home" => history.home(),
                _ => {}
            }
            writeln!(out, "@ {w} {h} {op}")?;
            for line in history.lines(&reply, w, h)? {
                writeln!(out, "|{line}|")?;
            }
        }
        Ok(())
    }

    pub fn capture(path: &std::path::Path, out: &mut impl std::io::Write) -> Result<()> {
        let store = super::sample::load(&path.join("scratch"))?;
        let mut history = Transcript::load(&store, 2, Location::default())?;
        for (w, h, op) in [
            (40, 12, "tail"),
            (40, 12, "up"),
            (19, 11, "resize"),
            (20, 7, "up"),
            (36, 11, "down"),
            (40, 12, "home"),
            (8, 13, "resize"),
            (8, 13, "down"),
            (101, 21, "end"),
            (99, 12, "up"),
            (22, 10, "resize"),
        ] {
            history.lines("", w, h)?;
            match op {
                "up" | "down" => history.scroll(&store, 2, op == "up")?,
                "home" => history.home(),
                "end" => history.latest(&store, 2)?,
                _ => (),
            }
            writeln!(out, "@ {w} {h} {op}")?;
            for line in history.lines("", w, h)? {
                writeln!(out, "|{line}|")?;
            }
        }
        Ok(())
    }
}

fn widths(out: &mut impl Write) -> Result<()> {
    let mut runs = 0_u32;
    let mut last = None;
    for c in (0..=0x10ffff).filter_map(char::from_u32) {
        let size = c.width().unwrap_or_default();
        if last != Some(size) {
            if runs.is_multiple_of(256) {
                if runs > 0 {
                    writeln!(out, "}}")?;
                }
                writeln!(out, "table width{} {{\n  first size", runs / 256)?;
            }
            runs = runs.saturating_add(1);
            writeln!(out, "  {} {size}", u32::from(c))?;
            last = Some(size);
        }
    }
    ensure!((1025..=1280).contains(&runs), "review width tables");
    writeln!(out, "}}")?;
    Ok(())
}

fn activity(out: &mut impl Write) -> Result<()> {
    use omarchycode::{Output, Tool, ToolState};
    for (name, state) in [
        ("Read", ToolState::Running),
        ("猫", ToolState::Running),
        ("猫", ToolState::Failed),
        ("Read", ToolState::Completed),
        ("Edit", ToolState::Declined),
        ("Check", ToolState::Interrupted),
    ] {
        let tool = Tool::new(name, state).describe("not part of the transcript");
        out.write_all(Output::Tool(&tool).display().as_bytes())?;
    }
    Ok(())
}

fn main() -> Result<()> {
    let directory = std::env::args().nth(1).context("missing fixture path")?;
    let root = Path::new(&directory);
    if std::env::args().nth(2).as_deref() == Some("--measure-forks") {
        return sample::measure_forks(root, &mut File::create(root.join("fork-times"))?);
    }
    if std::env::args().nth(2).as_deref() == Some("--measure-messages") {
        return sample::measure_messages(root, &mut File::create(root.join("message-times"))?);
    }
    if std::env::args().nth(2).as_deref() == Some("--measure-catalog") {
        return sample::measure(root, &mut File::create(root.join("times"))?);
    }
    let mut width = BufWriter::new(File::create(root.join("width.kn"))?);
    widths(&mut width)?;
    width.flush()?;
    geometry(&mut File::create(root.join("geometry.out"))?)?;
    compose(
        root.parent().context("fixture root")?,
        &mut File::create(root.join("editor.out"))?,
    )?;
    activity(&mut File::create(root.join("activity.out"))?)?;
    sample::retry_files(
        &root.parent().context("fixture root")?.join("file-store"),
        &mut File::create(root.join("files.out"))?,
        &mut File::create(root.join("direct.out"))?,
        &mut File::create(root.join("queued-files.out"))?,
    )?;
    sample::fork_replay(
        root.parent().context("fixture root")?,
        &mut File::create(root.join("fork.out"))?,
    )?;
    sample::messages_replay(
        &root
            .parent()
            .context("fixture root")?
            .join("revision-store"),
        &mut File::create(root.join("revision.out"))?,
    )?;
    sample::catalog(
        &root.parent().context("fixture root")?.join("catalog-store"),
        &mut File::create(root.join("catalog.out"))?,
    )?;
    transcript::preview(
        root.parent().context("fixture root")?,
        &mut File::create(root.join("preview.out"))?,
    )?;
    transcript::capture(
        root.parent().context("fixture root")?,
        &mut File::create(root.join("history.out"))?,
    )
}
