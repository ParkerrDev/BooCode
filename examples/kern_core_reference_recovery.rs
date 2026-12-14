//! Private composer checkpoints using the product `Session` and `DraftSave`.
//! Only the disposable Rust store uses the legacy session serializer.
use anyhow::{Context, Result, ensure};
use omarchycode::{Client, Session, Store, Target};
use serde::{Deserialize, Serialize};
use std::{fmt::Write, fs, path::Path};

mod timer {
    include!("../src/session/drafts.rs");

    pub fn freeze(dir: &std::path::Path) -> anyhow::Result<()> {
        use anyhow::Context;
        use std::fmt::Write;
        let mut save = DraftSave::default();
        let mut input = String::new();
        let mut output = String::new();
        let mut start = Instant::now();
        let mut events = vec![(0, 0), (1, 0), (0, 399), (0, 400), (2, 401)];
        events.extend((1_u64..=20).map(|i| (1, i.saturating_mul(100))));
        events.extend([
            (0, 2099),
            (0, 2100),
            (3, 0),
            (0, 4999),
            (0, 5000),
            (1, 50),
            (0, 449),
            (0, 450),
            (2, 451),
            (3, 0),
            (2, 5),
            (0, 5001),
        ]);
        for (action, ms) in events {
            if action == 3 {
                save.failed();
                let Some(Pending::Retry(at)) = save.0.get() else {
                    anyhow::bail!("retry was not scheduled");
                };
                start = at;
            }
            let now = start
                .checked_add(Duration::from_millis(ms))
                .context("clock")?;
            match action {
                1 => save.record(now),
                2 => save.saved(),
                _ => (),
            }
            writeln!(input, "{action} {ms}")?;
            match save.remaining(now) {
                None => writeln!(output, "-1")?,
                Some(delay) => writeln!(output, "{}", delay.as_millis())?,
            }
        }
        // Exercise the public clock entry points as well.
        save.edited();
        anyhow::ensure!(save.wait().is_some(), "no deadline");
        std::fs::write(dir.join("timer.in"), input)?;
        std::fs::write(dir.join("timer.out"), output)?;
        Ok(())
    }
}

// SavedPane restores the caret at the end. Optional explicit byte offsets
// extend the private payload for the native editor's directed selection.
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
struct Editor {
    target: Target,
    pane: u8,
    draft: String,
    selection: Option<(usize, usize)>,
}

impl Editor {
    fn key(&self) -> String {
        format!(
            "{} {} {} {}",
            self.target.project,
            self.target.thread.unwrap_or_default(),
            self.target.parent.unwrap_or_default(),
            self.pane
        )
    }

    fn matches(&self, other: &Self) -> bool {
        self.target == other.target && (self.target.thread.is_some() || self.pane == other.pane)
    }

    fn row(&self, request: bool) -> Result<String> {
        let n = self.draft.len();
        let offsets = match self.selection {
            Some((a, b)) => {
                ensure!(self.draft.is_char_boundary(a) && self.draft.is_char_boundary(b));
                format!("{a} {b}")
            }
            None if request => "-1 -1".into(),
            None => format!("{n} {n}"),
        };
        Ok(format!("{} {offsets} {n}\n{}", self.key(), self.draft))
    }
}

fn editor(project: i64, thread: i64, pane: u8, text: &str) -> Editor {
    Editor {
        target: Target {
            project,
            thread: (thread != 0).then_some(thread),
            parent: None,
        },
        pane,
        draft: text.into(),
        selection: None,
    }
}

#[derive(Default, Serialize, Deserialize, PartialEq, Eq)]
struct Saved {
    revision: u64,
    editors: Vec<Editor>,
}

struct Window {
    session: Session,
    input: String,
    output: String,
}

impl Window {
    fn open(store: &Store, client: Client, slot: u8) -> Result<Self> {
        let session = Session::reserve(store, client)?;
        ensure!(session.primary == (slot == 1));
        let saved = session.load::<Saved>()?.unwrap_or_default();
        let mut window = Self {
            session,
            input: String::new(),
            output: format!("ready {slot} {} {}\n", saved.revision, saved.editors.len()),
        };
        window.read()?;
        Ok(window)
    }

    fn read(&mut self) -> Result<()> {
        let saved = self.session.load::<Saved>()?.unwrap_or_default();
        self.input.push_str("list\n");
        writeln!(
            self.output,
            "rows {} {}",
            saved.revision,
            saved.editors.len()
        )?;
        for row in saved.editors {
            self.output.push_str(&row.row(false)?);
        }
        Ok(())
    }

    fn commit(&mut self, mut saved: Saved) -> Result<()> {
        saved.revision = saved.revision.checked_add(1).context("revision overflow")?;
        self.session.save(&saved)?;
        ensure!(self.session.load::<Saved>()? == Some(saved));
        let current = self.session.load::<Saved>()?.context("missing save")?;
        writeln!(
            self.output,
            "ok {} {}",
            current.revision,
            current.editors.len()
        )?;
        self.read()
    }

    fn replace(&mut self, rows: Vec<Editor>) -> Result<()> {
        let mut saved = self.session.load::<Saved>()?.unwrap_or_default();
        writeln!(self.input, "replace {} {}", saved.revision, rows.len())?;
        for row in &rows {
            self.input.push_str(&row.row(true)?);
        }
        saved.editors = rows;
        self.commit(saved)
    }

    fn edit(&mut self, row: Editor) -> Result<()> {
        let mut saved = self.session.load::<Saved>()?.unwrap_or_default();
        if row.draft.is_empty() {
            writeln!(self.input, "clear {} {}", saved.revision, row.key())?;
            saved.editors.retain(|prior| !prior.matches(&row));
        } else {
            write!(self.input, "put {} {}", saved.revision, row.row(true)?)?;
            if let Some(old) = saved.editors.iter_mut().find(|e| e.matches(&row)) {
                *old = row;
            } else {
                saved.editors.push(row);
            }
        }
        self.commit(saved)
    }

    fn finish(self, dir: &Path, name: &str) -> Result<()> {
        fs::write(dir.join(format!("{name}.in")), self.input)?;
        fs::write(dir.join(format!("{name}.out")), self.output)?;
        Ok(())
    }
}

fn exercise(dir: &Path, a: &Store, b: &Store) -> Result<()> {
    let mut first = Window::open(a, Client::Desktop, 1)?;
    let mut second = Window::open(a, Client::Desktop, 2)?;
    let mut terminal = Window::open(a, Client::Terminal, 1)?;
    let mut remote = Window::open(b, Client::Desktop, 1)?;
    let mut original = editor(1, 12, 1, "first\n夏🦀e\u{301}\t");
    original.selection = Some((13, 6));
    let mut blank = editor(1, 0, 2, "private blank");
    let mut child = editor(1, 0, 2, "pending child");
    child.target.parent = Some(12);
    first.replace(vec![
        original.clone(),
        blank.clone(),
        child,
        editor(1, 0, 3, "other blank"),
    ])?;
    second.edit(editor(1, 12, 1, "second window"))?;
    terminal.edit(editor(1, 12, 1, "terminal\n"))?;
    remote.edit(editor(1, 12, 1, "other workspace"))?;
    first.edit(editor(2, 12, 4, "other project"))?;
    first.edit(editor(1, 4_294_967_321, 2, "👩‍💻\nline\rtext\n"))?;
    original.pane = 4;
    original.selection = Some((6, 9));
    first.edit(original)?;
    blank.draft.clear();
    first.edit(blank)?;
    let saved = first.session.load::<Saved>()?;
    ensure!(first.session.save(&"x".repeat(16 * 1024 * 1024)).is_err());
    ensure!(saved == first.session.load::<Saved>()?);
    first.finish(dir, "a1")?;
    let mut restart = Window::open(a, Client::Desktop, 1)?;
    restart.edit(editor(1, 12, 3, ""))?;
    restart.edit(editor(1, 0, 2, "\u{3000}"))?;
    restart.finish(dir, "restart")?;
    let mut again = Window::open(a, Client::Desktop, 1)?;
    again.replace(Vec::new())?;
    again.finish(dir, "reset")?;
    Window::open(a, Client::Desktop, 1)?.finish(dir, "empty")?;
    second.read()?;
    second.finish(dir, "a2")?;
    terminal.finish(dir, "terminal")?;
    remote.finish(dir, "b1")
}

fn exhaustion(dir: &Path, store: &Store) -> Result<()> {
    let mut errors = String::new();
    for client in [Client::Desktop, Client::Terminal] {
        let held = (0..16)
            .map(|_| Session::reserve(store, client))
            .collect::<omarchycode::Result<Vec<_>>>()?;
        let error = Session::reserve(store, client)
            .err()
            .context("unexpected slot")?;
        writeln!(errors, "{error}")?;
        drop(held);
    }
    fs::write(dir.join("full.out"), errors)?;
    Ok(())
}

fn main() -> Result<()> {
    let out = std::env::args_os()
        .nth(1)
        .context("provide an output directory")?;
    let dir = Path::new(&out);
    fs::create_dir_all(dir)?;
    let root = tempfile::tempdir()?;
    let a = Store::at(root.path().join("a"))?;
    let b = Store::at(root.path().join("b"))?;
    exercise(dir, &a, &b)?;
    exhaustion(dir, &a)?;
    timer::freeze(dir)
}
