use super::{message, project};
use crate::{Error, Profile, Result, Store, check};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use serde_json::Value;
use std::{
    fs::{self, File},
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    T3,
    Codex,
    Claude,
    OpenCode,
}

#[derive(Default)]
pub struct Imported {
    pub added: usize,
    pub skipped: usize,
}

impl Source {
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::T3 => "T3 Code",
            Self::Codex => "Codex",
            Self::Claude => "Claude",
            Self::OpenCode => "OpenCode",
        }
    }

    fn location(self, home: &Path) -> PathBuf {
        home.join(match self {
            Self::T3 => ".t3/userdata/statev2.sqlite",
            Self::Codex => ".codex/sessions",
            Self::Claude => ".claude/projects",
            Self::OpenCode => ".local/share/opencode/opencode.db",
        })
    }

    #[must_use]
    pub fn detected(self, home: &Path) -> bool {
        let path = self.location(home);
        path.symlink_metadata().is_ok_and(|m| match self {
            Self::Codex | Self::Claude => m.is_dir(),
            _ => m.is_file(),
        })
    }
}

#[derive(Default)]
struct Selection {
    model: String,
    effort: String,
}

impl Selection {
    fn capture(&mut self, model: &str, effort: &str) {
        if crate::model::valid_model_id(model) && model != "unknown" {
            model.clone_into(&mut self.model);
            effort.clone_into(&mut self.effort);
        }
    }

    fn apply(&self, db: &Connection, thread: i64, profile: Option<&Profile>) -> Result<()> {
        let Some(p) = profile.filter(|p| p.accepts_model(&self.model)) else {
            return Ok(());
        };
        db.execute(
            "INSERT INTO thread_models(thread,model) VALUES(?,?)",
            params![thread, self.model],
        )?;
        if p.clone().apply_effort(&self.effort).is_ok() {
            db.execute(
                "INSERT INTO thread_effort(thread,level) VALUES(?,?)",
                params![thread, self.effort],
            )?;
        }
        Ok(())
    }
}

struct Chat {
    selection: Selection,
    source: Source,
    id: String,
    root: String,
    title: String,
    entries: Vec<(String, String, String)>,
}

impl Chat {
    fn project(&self, db: &Connection, key: &str) -> Result<i64> {
        let root = Path::new(&self.root);
        check(
            root.is_absolute() && !self.root.contains('\0'),
            "Missing working directory",
        )?;
        if let Some(kept) = crate::scratch::kept(db, &self.root, key)? {
            return Ok(kept);
        }
        let project_id: Option<i64> = db
            .query_row(
                "SELECT p.id FROM projects p LEFT JOIN import_roots i ON i.project=p.id
                 LEFT JOIN threads t ON t.project=p.id AND t.source=?1
                 WHERE (t.id IS NOT NULL AND coalesce(i.path,json_extract(p.roots,'$[0]'))=?2)
                    OR (i.path IS NULL AND json_extract(p.roots,'$[0]')=?2)
                 ORDER BY t.id IS NULL,p.id LIMIT 1",
                params![key, self.root],
                |r| r.get(0),
            )
            .optional()?;
        let project_id = if let Some(id) = project_id {
            id
        } else {
            let name = root
                .file_name()
                .and_then(|p| p.to_str())
                .unwrap_or("Workspace");
            project(db, &format!("native-root:{}", self.root), name, &self.root)?
        };
        Ok(project_id)
    }

    fn save(&self, db: &Connection, profile: Option<&Profile>) -> Result<usize> {
        let key = format!("native:{}:{}", self.source.label(), self.id);
        check(
            !self.id.is_empty() && key.len() <= 1024,
            "Invalid conversation ID",
        )?;
        let project_id = self.project(db, &key)?;
        let name = if self.title.trim().is_empty() {
            self.entries
                .iter()
                .find(|(_, r, _)| r == "user")
                .map_or("Conversation", |(_, _, s)| s.as_str())
        } else {
            self.title.as_str()
        };
        let title: String = name
            .split_whitespace()
            .take(12)
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(84)
            .collect();
        let fresh = db.execute(
            concat!(
                "INSERT INTO threads(id,source,project,title,provider) VALUES(",
                crate::threads::next_thread!(),
                ",?,?,?,?) ON CONFLICT(source) DO NOTHING"
            ),
            params![key, project_id, title, self.source.label()],
        )?;
        let thread=db.query_row("SELECT id FROM threads WHERE source=? AND project=? AND provider=? AND status!='running'",
            params![key,project_id,self.source.label()],|r|r.get(0))?;
        if fresh != 0 {
            self.selection.apply(db, thread, profile)?;
        }
        let mut added = 0usize;
        for (id, role, text) in &self.entries {
            let (_, new) = message(db, thread, &format!("{key}/{id}"), role, text)?;
            added = added.saturating_add(usize::from(new));
            if new && role == "user" && crate::store::validate(text).is_ok() {
                db.execute("INSERT OR IGNORE INTO prompts(body) VALUES(?)", [text])?;
            }
        }
        Ok(added)
    }

    fn line(&mut self, row: &Value, index: usize) {
        let kind = string(row, "/type");
        let (entry, id) = match self.source {
            Source::Codex if kind == "turn_context" => {
                self.selection.capture(
                    string(row, "/payload/model"),
                    string(row, "/payload/effort"),
                );
                return;
            }
            Source::Codex if kind == "session_meta" => {
                self.id = string(row, "/payload/id").into();
                self.root = string(row, "/payload/cwd").into();
                return;
            }
            Source::Codex
                if kind == "response_item" && string(row, "/payload/type") == "message" =>
            {
                (row.get("payload"), index.to_string())
            }
            Source::Claude if matches!(kind, "user" | "assistant") => {
                if kind == "assistant" {
                    self.selection.capture(string(row, "/message/model"), "");
                }
                if self.root.is_empty() {
                    self.root = string(row, "/cwd").into();
                }
                if self.id.is_empty() {
                    self.id = string(row, "/sessionId").into();
                }
                (row.get("message"), string(row, "/uuid").to_owned())
            }
            _ => return,
        };
        let Some(entry) = entry else { return };
        let role = string(entry, "/role");
        if !matches!(role, "assistant" | "user") || id.is_empty() {
            return;
        }
        let text = if let Some(parts) = entry.get("content").and_then(Value::as_array) {
            parts
                .iter()
                .filter(|p| matches!(string(p, "/type"), "text" | "input_text" | "output_text"))
                .map(|p| string(p, "/text"))
                .collect::<Vec<_>>()
                .join("\n")
        } else {
            string(entry, "/content").to_owned()
        };
        if !text.trim().is_empty() {
            self.entries.push((id, role.into(), text));
        }
    }
}

fn string<'a>(row: &'a Value, key: &str) -> &'a str {
    row.pointer(key).and_then(Value::as_str).unwrap_or_default()
}

fn jsonl(path: &Path, source: Source) -> Result<Chat> {
    let mut reader = BufReader::new(File::open(path)?);
    let mut chat = Chat {
        selection: Selection::default(),
        source,
        id: String::new(),
        root: String::new(),
        title: String::new(),
        entries: Vec::new(),
    };
    let mut line = Vec::new();
    let mut bytes = 0usize;
    for index in 0..1_000_000 {
        line.clear();
        if reader
            .by_ref()
            .take(16_777_217)
            .read_until(b'\n', &mut line)?
            == 0
        {
            return Ok(chat);
        }
        check(line.len() <= 16_777_216, "Oversized session record")?;
        if line.last() != Some(&b'\n') && serde_json::from_slice::<Value>(&line).is_err() {
            return Ok(chat);
        }
        if line.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        let before = chat.entries.len();
        chat.line(&serde_json::from_slice(&line)?, index);
        if chat.entries.len() != before {
            bytes = bytes.saturating_add(chat.entries.last().map_or(0, |v| v.2.len()));
            check(bytes <= 134_217_728, "Session text exceeds 128 MiB")?;
        }
    }
    Err(Error::Invalid("Session record limit reached".into()))
}

fn files(root: PathBuf) -> Result<Vec<PathBuf>> {
    let mut dirs = vec![(root, 0u8)];
    let mut files = Vec::new();
    let mut seen = 0usize;
    for _ in 0..=16384 {
        let Some((dir, depth)) = dirs.pop() else {
            break;
        };
        for entry in fs::read_dir(dir)?.take(16385) {
            seen = seen.saturating_add(1);
            check(seen <= 16384, "Too many session files")?;
            let e = entry?;
            let ty = e.file_type()?;
            if ty.is_dir() && depth < 3 {
                dirs.push((e.path(), depth.saturating_add(1)));
            } else if ty.is_file() && e.path().extension().is_some_and(|v| v == "jsonl") {
                files.push(e.path());
            }
        }
    }
    files.sort();
    Ok(files)
}

fn opencode(db: &Connection, id: String, root: String, title: String) -> Result<Chat> {
    let mut stmt = db.prepare_cached(
        "SELECT p.id,json_extract(m.data,'$.role'),json_extract(p.data,'$.text')
        FROM part p JOIN message m ON m.id=p.message_id AND m.session_id=p.session_id
        WHERE p.session_id=? AND json_extract(p.data,'$.type')='text'
        AND json_extract(m.data,'$.role') IN ('user','assistant')
        AND coalesce(json_extract(p.data,'$.synthetic'),0)=0
        ORDER BY m.time_created,m.id,p.time_created,p.id LIMIT 100001",
    )?;
    let mut entries = Vec::new();
    let mut bytes = 0usize;
    for row in stmt.query_map([&id], |r| {
        Ok((r.get(0)?, r.get(1)?, r.get::<_, String>(2)?))
    })? {
        let row = row?;
        bytes = bytes.saturating_add(row.2.len());
        check(
            bytes <= 134_217_728 && entries.len() < 100_000,
            "OpenCode session too large",
        )?;
        if !row.2.trim().is_empty() {
            entries.push(row);
        }
    }
    let mut selection = Selection::default();
    let last: Option<String> = db
        .query_row(
            "SELECT json_extract(data,'$.providerID') || '/' || json_extract(data,'$.modelID')
         FROM message WHERE session_id=? AND json_extract(data,'$.role')='assistant'
         AND json_type(data,'$.providerID')='text' AND json_type(data,'$.modelID')='text'
         ORDER BY time_created DESC,id DESC LIMIT 1",
            [&id],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(last) = last {
        selection.capture(&last, "");
    }
    Ok(Chat {
        selection,
        source: Source::OpenCode,
        id,
        root,
        title,
        entries,
    })
}

impl Store {
    fn import_chat(
        &self,
        chat: Result<Chat>,
        report: &mut Imported,
        profile: Option<&Profile>,
    ) -> Result<()> {
        let Ok(chat) = chat else {
            report.skipped = report.skipped.saturating_add(1);
            return Ok(());
        };
        if chat.entries.is_empty() || !Path::new(&chat.root).is_absolute() || chat.id.is_empty() {
            report.skipped = report.skipped.saturating_add(1);
            return Ok(());
        }
        let added = self.write(|db| chat.save(db, profile))?;
        report.added = report.added.saturating_add(added);
        Ok(())
    }

    /// Import completed text messages from a local provider or T3 installation.
    /// # Errors
    /// Reports missing sources, conflicting identities and persistence failures.
    pub fn import_local(&self, home: &Path, source: Source) -> Result<Imported> {
        check(
            home.is_absolute() && source.detected(home),
            "History unavailable",
        )?;
        let path = source.location(home);
        let mut report = Imported::default();
        let profiles = self.configured()?;
        let profile = profiles
            .iter()
            .find(|p| p.name == source.label() && p.command.eq_ignore_ascii_case(source.label()));
        match source {
            Source::T3 => {
                let old = self.migrate_with_preferences(&path, false, true)?;
                report.added = old.imported;
                report.skipped = old.incomplete;
            }
            Source::Codex | Source::Claude => {
                for file in files(path)? {
                    self.import_chat(jsonl(&file, source), &mut report, profile)?;
                }
            }
            Source::OpenCode => {
                let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
                db.pragma_update(None, "trusted_schema", false)?;
                let mut stmt = db.prepare(
                    "SELECT id,directory,title FROM session ORDER BY time_created,id LIMIT 4097",
                )?;
                let chats = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
                for (index, row) in chats.enumerate() {
                    check(index < 4096, "Too many OpenCode sessions")?;
                    let (id, root, title) = row?;
                    self.import_chat(opencode(&db, id, root, title), &mut report, profile)?;
                }
            }
        }
        self.gather_loose()?;
        Ok(report)
    }
}
