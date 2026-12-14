//! Run the actual write operations. Keep the temporary SQLite images out of the fixtures.
use super::workspace::Workspace;
use anyhow::{Context, Result, ensure};
use omarchycode::{BranchStart, RewindPoint, Store};
use std::{fs, io::Write, path::Path, process::Command};

const SEED: &str = r#"
INSERT INTO threads(id,project,title,provider,status,source) VALUES
 (1,1,'First','Example','idle','import:one'),
 (2,1,'Second','Other','idle',NULL),
 (3,2,'Elsewhere','Example','idle',NULL),
 (4,1,'Empty','Example','idle',NULL),
 (5,1,'Live','Example','running',NULL),
 (6,1,'Commands','Example','idle',NULL),
 (7,1,'Outdated','Other','running',NULL),
 (8,1,'Files','Example','idle',NULL),
 (9,1,'Separate','Example','idle',NULL);
INSERT INTO thread_models VALUES(1,'first model'),(2,'ignored'),(5,'a model');
INSERT INTO thread_effort VALUES(1,'high');
INSERT INTO thread_speed VALUES(1,'fast');
INSERT INTO thread_folders VALUES(1,'trees/a'),(2,'trees/a'),(3,'trees/a'),
 (4,'trees/a'),(5,'trees/a'),(9,'trees/b');

INSERT INTO messages VALUES
 (2,1,'user','original','import:x'), (5,2,'assistant','orphan',NULL),
 (7,1,'assistant','answer A',NULL), (9,2,'user','second prompt',NULL),
 (12,3,'user','wrong project',NULL), (14,1,'error','connection',NULL),
 (17,2,'assistant','answer B',NULL), (19,5,'user','live prompt',NULL),
 (21,1,'user','follow up',NULL), (23,6,'user','/github status',NULL),
 (27,1,'assistant','last answer','import:y'), (30,7,'user','stale',NULL),
 (34,8,'user','many files',NULL), (40,9,'user','other folder',NULL);
INSERT INTO provider_transfers VALUES(2,'A','B'),(9,'D','E'),(21,'B','C');
INSERT INTO transfer_details VALUES(2,'a model',3,2048,1),(9,NULL,0,NULL,0);
INSERT INTO prompt_models VALUES(2,'B','b model','low'),(9,'E',NULL,NULL),(21,'C','extra',NULL);
INSERT INTO message_citations VALUES
 (21,'[{"thread":1,"message":7,"version":0,"span":{"start":0,"end":6},"text":"answer","comment":"why?"}]'),
 (9,'[{"thread":2,"message":5,"version":0,"span":{"start":0,"end":6},"text":"orphan","comment":"詳しく"}]');
INSERT INTO attachments VALUES
 (2,21,'tasto:ffffffffffffffffffffffffffffffff','z','image/png',4,x'ff00f0ab'),
 (3,9,'remote:9','second','text/plain',1,x'0a'),
 (5,2,'tasto:11111111111111111111111111111111','first','image/jpeg',2,x'ffff'),
 (7,21,'tasto:22222222222222222222222222222222','empty','text/plain',0,x''),
 (8,21,'tasto:00000000000000000000000000000000','missing','image/png',1,NULL),
 (9,21,'Tasto:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa','case','image/png',1,x'01'),
 (10,21,'tasto:short','short','text/plain',1,x'02'),
 (14,21,'tasto:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa界','note ☀','text/plain',1,x'03'),
 (15,27,'remote:27','last','text/plain',1234,NULL);
WITH RECURSIVE ids(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM ids WHERE i<101)
 INSERT INTO attachments(message,source,name,mime,bytes,content)
 SELECT 34,printf('tasto:%032d',i),'many','text/plain',1,x'01' FROM ids;
INSERT INTO reply_turns(turn,thread,prompt,reply) VALUES
 ('prior',1,2,7),('finished',1,21,27),('live',5,19,NULL),
 ('old',7,30,NULL),('trailing',2,9,NULL);
INSERT INTO live_turns VALUES(5,'live',1,0),(7,'new',1,0);
INSERT INTO attachments(message,source,name,mime,bytes,content)
 SELECT 12,source,name,mime,bytes,content FROM attachments WHERE message=34 ORDER BY id LIMIT 100;
"#;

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

// The native CLI prints Kern table bodies. Compare against Rust reads made
// through fresh connections after the write transaction has returned.
fn views(store: &Store, id: i64, output: &mut fs::File) -> Result<()> {
    use std::fmt::Write as _;
    let mut threads =
        String::from("id project parent title provider status model folder effort fast pull\n");
    let optional = |s: Option<&str>| -> Result<String> {
        Ok(match s {
            Some(value) => serde_json::to_string(value)?,
            None => "~".into(),
        })
    };
    for t in store.snapshot()?.threads {
        let parent = t.parent.map_or_else(|| "~".to_owned(), |v| v.to_string());
        writeln!(
            threads,
            "{} {} {parent} {} {} {} {} {} {} {} {}",
            t.id,
            t.project,
            serde_json::to_string(&t.title)?,
            serde_json::to_string(&t.provider)?,
            serde_json::to_string(&t.status)?,
            optional(t.model.as_deref())?,
            optional(t.folder.as_deref())?,
            optional(t.effort.as_deref())?,
            u8::from(t.fast),
            optional(t.pull.as_deref())?
        )?;
    }
    field(&mut *output, threads.as_bytes())?;
    let mut messages = String::from("id role body edited can_redo version organization\n");
    for m in store.messages(id)? {
        writeln!(
            messages,
            "{} {} {} {} {} {} {}",
            m.id,
            serde_json::to_string(&m.role)?,
            serde_json::to_string(&m.body)?,
            u8::from(m.edited),
            u8::from(m.can_redo),
            m.version,
            u8::from(m.organization)
        )?;
    }
    field(output, messages.as_bytes())
}

struct Trace {
    workspace: Workspace,
    images: tempfile::TempDir,
    calls: fs::File,
    results: fs::File,
    views: fs::File,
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
                views(&self.workspace.store, id, &mut self.views)?;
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

    // Identical requests have a deterministic serial history even when
    // several CLI processes compete. The first four can also be compacted.
    fn writers(&mut self) -> Result<()> {
        use Call::{Fork, Snapshot};
        for call in [
            Snapshot(6, None),
            Snapshot(6, None),
            Fork(23, Some(0), Some("edited local prompt"), false),
            Fork(23, Some(0), Some("ordinary prompt"), true),
            Snapshot(1, Some(2)),
            Snapshot(1, Some(2)),
        ] {
            self.call(call, true)?;
        }
        Ok(())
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
        self.call(Checked(&live, true), false)?;
        self.call(Rewind(5, "live"), false)?;
        Ok(())
    }
}

pub fn freeze(dir: &Path) -> Result<()> {
    let out = dir.join("branches");
    fs::create_dir_all(&out)?;
    let workspace = Workspace::new()?;
    workspace.db.execute_batch(SEED)?;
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
        views: fs::File::create(out.join("views.out"))?,
    };
    trace.checkpoint()?;
    trace.writers()?;
    trace.forks()?;
    trace.snapshots()?;
    trace.rewinds()?;
    let root = env!("CARGO_MANIFEST_DIR");
    let status = Command::new("bash")
        .args([
            "-euc",
            r#"source "$1/kern/env.sh"; exec python3 -B "$1/kern/core/freeze_branches.py" "$2" "$3""#,
            "freeze",
            root,
        ])
        .arg(trace.images.path())
        .arg(&out)
        .status()?;
    ensure!(status.success(), "branch checkpoint conversion failed");
    Ok(())
}
