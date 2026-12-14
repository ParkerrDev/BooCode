//! Run the actual write operations. Keep the temporary SQLite images out of the fixtures.
use super::workspace::Workspace;
use anyhow::{Context, Result, ensure};
use omarchycode::{BranchStart, RewindPoint, Store};
use std::{fs, io::Write, path::Path, process::Command};

#[derive(Clone, Copy)]
enum Call<'a> {
    Fork(i64, Option<i64>, Option<&'a str>, bool),
    Snapshot(i64, Option<i64>),
    Rewind(i64, &'a str),
    Checked(&'a RewindPoint, bool),
}

impl Call<'_> {
    fn request(self) -> Result<Vec<u8>> {
        let (header, text) = match self {
            Self::Fork(id, version, body, resend) => (
                [
                    i64::from(resend),
                    id,
                    version.unwrap_or_default(),
                    0,
                    i64::from(version.is_some()),
                ],
                body,
            ),
            Self::Snapshot(id, second) => (
                [
                    2,
                    id,
                    0,
                    second.unwrap_or_default(),
                    i64::from(second.is_some()),
                ],
                None,
            ),
            Self::Rewind(id, turn) => ([3, id, 0, 0, 1], Some(turn)),
            Self::Checked(p, stop) => (
                [4, p.thread, p.revision, p.prompt, i64::from(stop)],
                Some(p.turn.as_str()),
            ),
        };
        let mut bytes: Vec<u8> = header.into_iter().flat_map(i64::to_le_bytes).collect();
        if let Some(value) = text {
            field(&mut bytes, value.as_bytes())?;
        }
        Ok(bytes)
    }

    fn run(self, store: &Store) -> omarchycode::Result<BranchStart> {
        let thread = match self {
            Self::Fork(id, version, body, resend) => {
                return store.branch(id, version, body, resend);
            }
            Self::Snapshot(id, second) => return store.snapshot_branch(id, second),
            Self::Rewind(id, turn) => store.rewind(id, turn)?,
            Self::Checked(point, stop) => store.rewind_checked(point, stop)?,
        };
        Ok(BranchStart {
            thread: thread.id,
            prompt: None,
            files: Vec::new(),
        })
    }
}

fn field(mut out: impl Write, data: &[u8]) -> Result<()> {
    out.write_all(&u32::try_from(data.len())?.to_le_bytes())?;
    out.write_all(data)?;
    Ok(())
}

fn result(start: BranchStart) -> Result<Vec<u8>> {
    let mut out = start.thread.to_le_bytes().to_vec();
    field(
        &mut out,
        start.prompt.as_deref().unwrap_or_default().as_bytes(),
    )?;
    out.extend(u32::try_from(start.files.len())?.to_le_bytes());
    for file in start.files {
        let wire = serde_json::to_value(&file)?;
        let token = wire
            .get("token")
            .and_then(|v| v.as_str())
            .context("missing file token")?;
        for value in [token, &file.name, &file.mime] {
            field(&mut out, value.as_bytes())?;
        }
        out.extend(file.bytes.to_le_bytes());
    }
    Ok(out)
}

struct Trace {
    workspace: Workspace,
    images: tempfile::TempDir,
    calls: fs::File,
    results: fs::File,
    step: u32,
}

impl Trace {
    fn checkpoint(&mut self) -> Result<()> {
        let db = &self.workspace.db;
        let busy: i64 = db.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| r.get(0))?;
        ensure!(busy == 0, "busy checkpoint");
        let path = self.images.path().join(format!("{:04}.db", self.step));
        fs::copy(self.workspace.store.directory().join("state.db"), path)?;
        self.step = self.step.checked_add(1).context("too many calls")?;
        Ok(())
    }

    fn call(&mut self, call: Call<'_>, ok: bool) -> Result<i64> {
        field(&mut self.calls, &call.request()?)?;
        let db = &self.workspace.db;
        let version = || db.query_row("PRAGMA data_version", [], |r| r.get::<_, i64>(0));
        let before = version()?;
        match call.run(&self.workspace.store) {
            Ok(start) => {
                ensure!(ok, "unexpected success for thread {}", start.thread);
                let id = start.thread;
                field(&mut self.results, &result(start)?)?;
                self.checkpoint()?;
                Ok(id)
            }
            Err(error) => {
                ensure!(!ok, "unexpected rejection: {error}");
                ensure!(before == version()?, "rejected operation wrote to store");
                let mut out = 0_i64.to_le_bytes().to_vec();
                out.extend(error.to_string().as_bytes());
                field(&mut self.results, &out)?;
                Ok(0)
            }
        }
    }

    fn forks(&mut self) -> Result<()> {
        use Call::Fork;
        let branch = self.call(Fork(27, Some(1), Some("new reply"), false), true)?;
        let last = self.workspace.db.query_row(
            "SELECT max(id) FROM messages WHERE thread=?",
            [branch],
            |r| r.get(0),
        )?;
        self.call(Fork(last, Some(0), None, false), false)?;
        self.call(Fork(last, Some(1), None, false), true)?;
        self.call(Fork(last, None, Some("new reply"), true), true)?;
        let title = format!("\u{2003}{}\r\nbody", "文😀".repeat(41));
        for call in [
            Fork(2, Some(3), Some(&title), false),
            Fork(2, None, Some("one  \r\nmore"), false),
            Fork(2, None, Some("edited"), false),
            Fork(14, None, Some("failure"), false),
            Fork(21, None, Some("edited"), false),
            Fork(21, None, Some("modified"), true),
            Fork(27, None, None, true),
            Fork(2, None, None, true),
            Fork(19, None, None, false),
            Fork(21, None, Some("/githubx"), true),
            Fork(7, None, None, false),
            Fork(12, None, None, true),
            Fork(4_294_967_333, None, None, false),
        ] {
            self.call(call, true)?;
        }
        for call in [
            Fork(2, Some(2), None, false),
            Fork(2, Some(-1), None, false),
            Fork(27, Some(0), None, true),
            Fork(19, Some(3), Some("busy"), false),
            Fork(19, None, None, true),
            Fork(5, None, None, true),
            Fork(5, None, Some("changed"), true),
            Fork(27, None, Some("changed"), true),
            Fork(23, None, None, true),
            Fork(2, None, Some(" \u{85}/brain\u{3000}go"), true),
            Fork(2, None, Some(""), false),
            Fork(21, None, Some("\0"), true),
            Fork(7, None, Some("\u{2002}"), false),
            Fork(34, None, None, true),
            Fork(999, None, None, false),
        ] {
            self.call(call, false)?;
        }
        Ok(())
    }

    fn snapshots(&mut self) -> Result<()> {
        use Call::Snapshot;
        for call in [
            Snapshot(1, None),
            Snapshot(1, Some(2)),
            Snapshot(2, Some(1)),
            Snapshot(1, Some(5)),
            Snapshot(5, None),
            Snapshot(6, Some(7)),
        ] {
            self.call(call, true)?;
        }
        for call in [
            Snapshot(4, None),
            Snapshot(999, None),
            Snapshot(1, Some(4)),
            Snapshot(1, Some(1)),
            Snapshot(1, Some(3)),
            Snapshot(1, Some(9)),
            Snapshot(1, Some(6)),
            Snapshot(6, Some(2)),
            Snapshot(1, Some(999)),
            Snapshot(1, Some(0)),
        ] {
            self.call(call, false)?;
        }
        Ok(())
    }

    fn rewinds(&mut self) -> Result<()> {
        use Call::{Checked, Rewind};
        let (point, _) = self
            .workspace
            .store
            .rewind_preview(1)?
            .context("missing turn")?;
        let (live, _) = self
            .workspace
            .store
            .rewind_preview(5)?
            .context("missing live turn")?;
        for stale in [
            RewindPoint {
                revision: 0,
                ..point.clone()
            },
            RewindPoint {
                prompt: 2,
                ..point.clone()
            },
            RewindPoint {
                thread: 5,
                ..point.clone()
            },
            RewindPoint {
                turn: "prior".into(),
                ..point.clone()
            },
        ] {
            self.call(Checked(&stale, true), false)?;
        }
        for call in [
            Rewind(1, "prior"),
            Rewind(2, "trailing"),
            Rewind(3, "absent"),
            Rewind(7, "old"),
            Checked(&live, false),
        ] {
            self.call(call, false)?;
        }
        self.call(Checked(&point, false), true)?;
        self.call(Rewind(1, "finished"), true)?;
        self.call(Rewind(4_294_967_320, "child"), true)?;
        self.call(Checked(&live, true), true)?;
        self.call(Rewind(5, "live"), false)?;
        Ok(())
    }
}

pub fn freeze(dir: &Path) -> Result<()> {
    let out = dir.join("branches");
    fs::create_dir_all(&out)?;
    let workspace = Workspace::new()?;
    workspace.db.execute_batch(include_str!("branches.sql"))?;
    workspace.store.edit(2, "edited")?;
    workspace.store.edit(2, "undone")?;
    workspace.store.undo(2)?;
    workspace.store.edit(27, "current")?;
    workspace.db.execute(
        "UPDATE threads SET title=? WHERE id=2",
        ["本文🦀".repeat(40)],
    )?;
    // A child with frozen parent revisions and a non-user prelude.
    workspace.db.execute_batch(
        "INSERT INTO threads(id,project,parent,title,provider) VALUES(4294967320,1,1,'Child','Example');
         INSERT INTO messages VALUES (4294967331,4294967320,'assistant','preface',NULL),
          (4294967333,4294967320,'user','first local question',NULL);
         INSERT INTO reply_turns(turn,thread,prompt) VALUES('child',4294967320,4294967333);"
    )?;
    let mut trace = Trace {
        workspace,
        images: tempfile::tempdir()?,
        step: 0,
        calls: fs::File::create(out.join("calls.in"))?,
        results: fs::File::create(out.join("calls.out"))?,
    };
    trace.checkpoint()?;
    trace.forks()?;
    trace.snapshots()?;
    trace.rewinds()?;
    let root = env!("CARGO_MANIFEST_DIR");
    let status = Command::new("bash")
        .args(["-euc",r#"source "$1/kern/env.sh"; exec python3 -B "$1/kern/core/freeze_branches.py" "$2" "$3""#,"freeze",root])
        .arg(trace.images.path()).arg(&out).status()?;
    ensure!(status.success(), "branch checkpoint conversion failed");
    Ok(())
}
