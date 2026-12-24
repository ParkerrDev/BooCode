use super::{
    Gateway, State,
    link::Scope,
    outbox::{LIMIT, Queue, THREADS},
    recovery::{self, Entries},
    send_grace::{MAX_PROMPT_BYTES, local_prompt},
};
use anyhow::{Context, Result, ensure};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{BufReader, BufWriter, ErrorKind, Seek, Write},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

const MAX_BYTES: u64 = 24 * 1024 * 1024;
pub(super) type Queues = BTreeMap<i64, Queue>;

#[derive(Default)]
pub(super) enum Archive {
    #[default]
    Session,
    Unavailable,
    Paired(PathBuf),
}

fn path(home: &Path, workspace: &str) -> Result<PathBuf> {
    ensure!(
        home.is_absolute()
            && workspace.len() == 32
            && workspace.bytes().all(|b| b.is_ascii_hexdigit()),
        "Invalid workspace"
    );
    Ok(home
        .join("Library/Application Support/P3 Code/Queues")
        .join(format!("{workspace}.private")))
}

fn legacy_queues(file: &Path) -> Result<Queues> {
    let input = match File::open(file) {
        Ok(input) => input,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Queues::new()),
        Err(e) => return Err(e.into()),
    };
    ensure!(
        input.metadata()?.len() <= MAX_BYTES,
        "Saved queue is too large"
    );
    let queues: Queues = serde_json::from_reader(BufReader::new(input))?;
    validate(&queues)?;
    Ok(queues)
}

fn validate(queues: &Queues) -> Result<()> {
    ensure!(queues.len() <= THREADS, "Too many saved queues");
    for (&id, q) in queues.iter().take(THREADS) {
        ensure!(
            id > 0 && (1..=LIMIT).contains(&q.items.len()),
            "Invalid saved queue"
        );
        for item in q.items.iter().take(LIMIT) {
            let body = item.text();
            ensure!(
                item.valid()
                    && !body.trim().is_empty()
                    && body.len() <= MAX_PROMPT_BYTES
                    && !body.contains('\0')
                    && !local_prompt(body),
                "Invalid follow-up"
            );
        }
    }
    Ok(())
}

fn remove(file: &Path) -> Result<()> {
    match fs::remove_file(file) {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        result => Ok(result?),
    }
}

#[derive(Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Snapshot {
    drafts: Entries,
    queues: Queues,
}

fn read(file: &Path) -> Result<Snapshot> {
    let input = File::open(file)?;
    let info = input.metadata()?;
    let limit = MAX_BYTES
        .saturating_add(recovery::FILE_LIMIT)
        .saturating_add(64);
    ensure!(
        info.is_file() && info.len() <= limit,
        "Invalid saved workspace"
    );
    let state: Snapshot = serde_json::from_reader(BufReader::new(input))?;
    validate(&state.queues)?;
    recovery::validate(&state.drafts)?;
    Ok(state)
}

// A single rename moves a message between the queue and composer, including its file references.
pub(super) fn save(file: &Path, queues: &Queues, drafts: &Entries) -> Result<()> {
    ensure!(queues.len() <= THREADS, "Too many queues");
    let pending: BTreeMap<_, _> = queues
        .iter()
        .take(THREADS)
        .filter(|(_, q)| !q.items.is_empty())
        .collect();
    if pending.is_empty() && drafts.is_empty() {
        return remove(file);
    }
    let dir = file.parent().context("Missing phone storage")?;
    fs::create_dir_all(dir)?;
    let temp = tempfile::NamedTempFile::new_in(dir)?;
    temp.as_file()
        .set_permissions(fs::Permissions::from_mode(0o600))?;
    {
        let mut writer = BufWriter::new(temp.as_file());
        writer.write_all(br#"{"drafts":"#)?;
        let start = writer.stream_position()?;
        serde_json::to_writer(&mut writer, drafts)?;
        ensure!(
            writer.stream_position()?.saturating_sub(start) <= recovery::FILE_LIMIT,
            "Recovery full"
        );
        writer.write_all(br#","queues":"#)?;
        let start = writer.stream_position()?;
        serde_json::to_writer(&mut writer, &pending)?;
        ensure!(
            writer.stream_position()?.saturating_sub(start) <= MAX_BYTES,
            "Queue too large"
        );
        writer.write_all(b"}")?;
        writer.flush()?;
    }
    temp.as_file().sync_all()?;
    temp.persist(file)?;
    Ok(())
}

fn open(file: &Path) -> Result<Snapshot> {
    if file
        .extension()
        .is_none_or(|extension| extension != "private")
    {
        return if file.try_exists()? {
            read(file)
        } else {
            Ok(Snapshot::default())
        };
    }
    let queue = file.with_extension("json");
    let drafts = file.with_extension("drafts");
    let saved = if file.try_exists()? {
        read(file)?
    } else {
        let items = legacy_queues(&queue)?;
        let entries = recovery::read_legacy(&drafts)?;
        if items.is_empty() && entries.is_empty() {
            return Ok(Snapshot::default());
        }
        save(file, &items, &entries)?;
        read(file)?
    };
    // A restart can leave both generations present. Never erase a different copy.
    ensure!(
        !queue.try_exists()? || saved.queues == legacy_queues(&queue)?,
        "Conflicting queues"
    );
    ensure!(
        !drafts.try_exists()? || saved.drafts == recovery::read_legacy(&drafts)?,
        "Conflicting drafts"
    );
    remove(&queue)?;
    remove(&drafts)?;
    Ok(saved)
}

impl State {
    pub(super) fn restore_queues(&mut self) {
        if !cfg!(target_os = "ios")
            || !self.ws.control
            || !matches!(self.queue_file, Archive::Session)
        {
            return;
        }
        let (scope, workspace) = match &self.gateway {
            Some(Gateway::Paired(link)) => (link.scope, &link.workspace),
            Some(Gateway::Fleet(fleet)) if fleet.controls() => (Scope::Control, &fleet.archive),
            _ => return,
        };
        if scope != Scope::Control {
            return;
        }
        match std::env::var_os("HOME")
            .context("No app directory")
            .and_then(|home| path(Path::new(&home), workspace))
        {
            Ok(file) => self.restore_private(file),
            Err(_) => self.storage_unavailable(),
        }
    }

    pub(super) fn restore_private(&mut self, file: PathBuf) {
        if !self.ws.control || !matches!(self.queue_file, Archive::Session) {
            return;
        }
        match open(&file) {
            Ok(saved) => {
                self.queue_file = Archive::Paired(file);
                self.queues = saved.queues;
                self.restore_entries(saved.drafts);
                self.collect_files();
            }
            Err(_) => self.storage_unavailable(),
        }
    }

    fn storage_unavailable(&mut self) {
        self.queue_file = Archive::Unavailable;
        self.recovery.failed = true;
        self.error = "Could not read private drafts. Save a copy before leaving.".into();
    }

    pub(super) fn checkpoint(&mut self) -> bool {
        match &self.queue_file {
            Archive::Session => return true,
            Archive::Paired(file) if save(file, &self.queues, &self.recovery.entries).is_ok() => {
                return true;
            }
            Archive::Paired(_) | Archive::Unavailable => (),
        }
        self.pause_queue();
        self.error = "Could not save follow-ups. Check storage and refresh before retrying.".into();
        false
    }

    pub(super) fn discard_queues(&mut self) -> bool {
        let cleared = match &self.queue_file {
            Archive::Paired(file) => remove(file).is_ok(),
            Archive::Session => true,
            Archive::Unavailable => false,
        };
        self.recovery = recovery::Recovery::default();
        self.queues.clear();
        if cleared {
            self.discard_files();
        } else {
            self.files = crate::files::Files::default();
        }
        self.queue_file = Archive::Session;
        cleared
    }
}

#[cfg(test)]
pub(super) fn load(file: &Path) -> Result<Queues> {
    Ok(open(file)?.queues)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::Delivery;
    use std::os::unix::fs::PermissionsExt;

    fn queued() -> Result<Queues> {
        let target = Delivery {
            route: [7; 32],
            after: Some([2; 32]),
        };
        let data = serde_json::json!({"4": {"items": ["one", "  two\n"], "target": target}});
        Ok(serde_json::from_value(data)?)
    }

    #[test]
    fn archive_restores_paused_in_its_own_workspace_and_clears_on_disconnect() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let file = path(dir.path(), &"1".repeat(32))?;
        let other = path(dir.path(), &"2".repeat(32))?;
        let mut state = State::initial();
        state.queue_file = Archive::Paired(file.clone());
        state.queues = queued()?;
        state.queues.get_mut(&4).context("item")?.running = true;
        assert!(state.checkpoint());
        assert_eq!(fs::metadata(&file)?.permissions().mode() & 0o777, 0o600);
        assert!(!fs::read_to_string(&file)?.contains("running"));
        let loaded = load(&file)?;
        let restored = loaded.get(&4).context("restored queue")?;
        assert!(!restored.running);
        assert_eq!(
            restored
                .items
                .iter()
                .map(crate::files::Pending::text)
                .collect::<Vec<_>>(),
            ["one", "  two\n"]
        );
        assert!(load(&other)?.is_empty());
        state.disconnect();
        assert!(!file.exists());
        Ok(())
    }

    #[test]
    fn import_keeps_both_halves_and_resumes_after_interrupted_cleanup() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let file = path(dir.path(), &"a".repeat(32))?;
        fs::create_dir_all(file.parent().context("folder")?)?;
        let drafts = file.with_extension("drafts");
        let queues = file.with_extension("json");
        let previous = r#"{"4":{"project":5,"draft":"keep me","edit":null}}"#;
        fs::write(&drafts, previous)?;
        fs::write(&queues, serde_json::to_vec(&queued()?)?)?;
        let state = open(&file)?;
        assert_eq!(state.drafts.len(), 1);
        assert!(state.queues == queued()?);
        assert!(!drafts.exists() && !queues.exists());
        fs::write(&drafts, previous)?;
        let restored = open(&file)?;
        assert!(state.drafts == restored.drafts && state.queues == restored.queues);
        assert!(!drafts.exists());
        fs::write(&drafts, previous.replace("keep me", "another edit"))?;
        let copy = fs::read(&file)?;
        assert!(open(&file).is_err());
        assert_eq!(fs::read(file)?, copy);
        assert!(fs::read_to_string(drafts)?.contains("another edit"));
        Ok(())
    }

    #[test]
    fn one_unreadable_legacy_file_preserves_both_originals() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let file = path(dir.path(), &"b".repeat(32))?;
        fs::create_dir_all(file.parent().context("folder")?)?;
        let drafts = file.with_extension("drafts");
        let queues = file.with_extension("json");
        let rows = serde_json::to_vec(&queued()?)?;
        fs::write(&queues, &rows)?;
        fs::write(&drafts, "{")?;
        assert!(open(&file).is_err());
        assert!(!file.exists());
        assert_eq!(fs::read(queues)?, rows);
        assert_eq!(fs::read_to_string(drafts)?, "{");
        Ok(())
    }

    #[test]
    fn invalid_archives_and_local_commands_are_never_restored() -> Result<()> {
        let dir = tempfile::tempdir()?;
        assert!(path(dir.path(), "../untrusted").is_err());
        let file = dir.path().join("drafts.json");
        let mut queues = queued()?;
        queues
            .get_mut(&4)
            .context("queue")?
            .items
            .push_back("/brain status".to_owned().into());
        save(&file, &queues, &Entries::new())?;
        assert!(load(&file).is_err());
        fs::write(&file, "[")?;
        assert!(load(&file).is_err());
        Ok(())
    }
}
