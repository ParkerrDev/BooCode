use crate::{
    Page, State,
    net::{Delivery, Reply},
    queue_file::Archive,
    upload::{self, Part},
};
use anyhow::{Context, Result, ensure};
use rune::{FileDialogOptions, FileHandle, PhotoPickerOptions, PhotoRepresentation, Tx};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{Read, Write},
    num::NonZeroUsize,
    path::{Path, PathBuf},
};
use tempfile::{NamedTempFile, TempDir};

const TOTAL: u64 = 256 * 1024 * 1024;

#[derive(Default)]
pub(super) struct Files {
    pub originals: bool,
    pub drafts: BTreeMap<i64, Vec<Part>>,
    session: Option<TempDir>,
}

#[derive(Clone, Eq, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum Pending {
    Text(String),
    Attached { body: String, files: Vec<Part> },
}

impl From<String> for Pending {
    fn from(text: String) -> Self {
        Self::Text(text)
    }
}

impl Pending {
    pub(super) fn replace_text(&mut self, new: String) -> String {
        match self {
            Self::Text(text) | Self::Attached { body: text, .. } => std::mem::replace(text, new),
        }
    }
    pub fn text(&self) -> &str {
        match self {
            Self::Text(text) | Self::Attached { body: text, .. } => text,
        }
    }
    pub fn parts(&self) -> &[Part] {
        match self {
            Self::Text(_) => &[],
            Self::Attached { files, .. } => files,
        }
    }
    pub fn valid(&self) -> bool {
        match self {
            Self::Text(_) => true,
            Self::Attached { files, .. } => upload::valid(files),
        }
    }
    pub fn preview(&self, limit: usize) -> String {
        let text: String = self.text().chars().take(limit).collect();
        match self.parts() {
            [] => text,
            [one] => format!("{} · {text}", one.name),
            many => format!("{} files · {text}", many.len()),
        }
    }
}

pub struct Dispatch {
    pub id: i64,
    pub item: Pending,
    pub target: Delivery,
    pub queued: bool,
    pub dir: PathBuf,
}

fn save_file(handle: &FileHandle, root: &Path, budget: u64) -> Result<Part> {
    ensure!(
        handle.size().is_none_or(|size| size <= budget),
        "Attachments exceed the available space."
    );
    let mut data = Vec::new();
    handle
        .reader()?
        .take(budget.saturating_add(1))
        .read_to_end(&mut data)?;
    let bytes = u64::try_from(data.len())?;
    ensure!(
        bytes <= budget && handle.size().is_none_or(|size| size == bytes),
        "File changed or exceeds the available space."
    );
    ensure!(
        !upload::image(&data) || bytes <= upload::MAX_IMAGES,
        "Photos can be up to 10 MiB."
    );
    let digest = blake3::hash(&data).to_hex().to_string();
    let part = Part {
        name: handle.name().to_owned(),
        bytes,
        digest,
    };
    ensure!(part.valid(), "Select a file with a valid name.");
    let mut temp = NamedTempFile::new_in(root)?;
    temp.write_all(&data)?;
    temp.as_file().sync_all()?;
    temp.persist(root.join(&part.digest))?;
    Ok(part)
}

fn save((id, handles, root, mut budget): (i64, Vec<FileHandle>, PathBuf, u64)) -> Result<Reply> {
    fs::create_dir_all(&root).context("Cannot prepare copies on this phone.")?;
    let mut files = Vec::new();
    for handle in handles.into_iter().take(upload::COUNT) {
        let part = save_file(&handle, &root, budget)?;
        budget = budget.saturating_sub(part.bytes);
        files.push(part);
    }
    Ok(Reply::Picked(id, files))
}

pub fn open(root: &Path, part: &Part) -> Result<File> {
    ensure!(part.valid(), "Remove this file and attach it again.");
    let path = root.join(&part.digest);
    let info = path
        .symlink_metadata()
        .context("A copy is missing. Attach the file again.")?;
    ensure!(
        info.is_file() && info.len() == part.bytes,
        "A copy changed. Attach the file again."
    );
    Ok(File::open(path)?)
}

impl State {
    pub fn selected(&self) -> &[Part] {
        self.files
            .drafts
            .get(&self.thread)
            .map_or(&[], Vec::as_slice)
    }

    pub fn pending(&self) -> Pending {
        let body = self.draft.text.clone();
        if self.selected().is_empty() {
            Pending::Text(body)
        } else {
            Pending::Attached {
                body,
                files: self.selected().to_vec(),
            }
        }
    }

    pub fn can_attach(&self) -> bool {
        self.ws.control
            && self.ws.file_uploads
            && self.before == 0
            && self.transcript.delivery.is_some()
            && self.gateway.is_some()
    }

    fn storage(&self) -> Option<PathBuf> {
        match &self.queue_file {
            Archive::Paired(file) => Some(file.with_extension("files")),
            Archive::Session => self.files.session.as_ref().map(|dir| dir.path().to_owned()),
            Archive::Unavailable => None,
        }
    }

    fn all_parts(&self) -> impl Iterator<Item = &Part> {
        self.files.drafts.values().flatten().chain(
            self.queues
                .values()
                .flat_map(|q| q.items.iter())
                .flat_map(Pending::parts),
        )
    }

    pub fn collect_files(&self) {
        if !self.recovery.allow_cleanup() {
            return;
        }
        let Some(dir) = self.storage() else { return };
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        let keep: BTreeSet<_> = self
            .all_parts()
            .chain(self.recovery.parts())
            .map(|f| f.digest.as_str())
            .collect();
        for entry in entries.take(4096).flatten() {
            let name = entry.file_name();
            if let Some(name) = name.to_str()
                && !keep.contains(name)
                && ((name.len() == 64 && name.bytes().all(|c| c.is_ascii_hexdigit()))
                    || name.starts_with(".tmp"))
            {
                let _removed = fs::remove_file(entry.path());
            }
        }
    }

    pub fn discard_files(&mut self) {
        self.files.drafts.clear();
        self.collect_files();
        self.files = Files::default();
    }

    pub fn remove_file(&mut self, index: usize) {
        if self.page != Page::Files || self.busy {
            return;
        }
        if let Some(parts) = self.files.drafts.get_mut(&self.thread)
            && index < parts.len()
        {
            parts.remove(index);
            if parts.is_empty() {
                self.files.drafts.remove(&self.thread);
            }
            self.persist_private();
            self.collect_files();
        }
    }

    pub fn pick(&mut self, photos: Option<PhotoRepresentation>, tx: &mut Tx) {
        if self.page != Page::Files || !self.can_attach() || self.busy {
            return;
        }
        let id = self.thread;
        let limit = NonZeroUsize::new(upload::COUNT.saturating_sub(self.selected().len()));
        if limit.is_none() {
            self.error = "Attach up to 16 files.".into();
            return;
        }
        self.error.clear();
        if let Some(mode) = photos {
            tx.pick_photos(
                PhotoPickerOptions::new().selection_limit(limit).representation(mode),
                move |s: &mut State, r, _| {
                    if r.is_err() && mode == PhotoRepresentation::Compatible {
                        s.files.originals = true;
                        s.error = "Photos could not convert the selection. Try the originals or choose another photo.".into();
                    } else {
                        s.picked(id, r);
                    }
                },
            );
        } else {
            tx.pick_files(FileDialogOptions::new(), move |s: &mut State, r, _| {
                s.picked(id, r);
            });
        }
    }

    fn picked<E: std::fmt::Display>(
        &mut self,
        id: i64,
        result: Result<Option<Vec<FileHandle>>, E>,
    ) {
        if self.page != Page::Files || !self.can_attach() || id != self.thread || self.busy {
            return;
        }
        match result {
            Ok(None) => (),
            Err(e) => {
                let detail: String = e
                    .to_string()
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(110)
                    .collect();
                self.error = if detail.contains('/') || detail.is_empty() {
                    "Could not open that selection. Try a different file.".into()
                } else {
                    format!("Could not add files. {detail}")
                };
            }
            Ok(Some(handles)) => {
                if let Err(error) = self.snapshot(handles) {
                    self.error = error.to_string();
                }
            }
        }
    }

    fn snapshot(&mut self, handles: Vec<FileHandle>) -> Result<()> {
        ensure!(
            !handles.is_empty()
                && handles.len().saturating_add(self.selected().len()) <= upload::COUNT,
            "Attach up to 16 files."
        );
        if matches!(self.queue_file, Archive::Session) && self.files.session.is_none() {
            self.files.session = Some(tempfile::tempdir()?);
        }
        let root = self.storage().context("File storage unavailable.")?;
        let used = self
            .all_parts()
            .fold(0_u64, |sum, f| sum.saturating_add(f.bytes));
        let selected = self.selected().iter().map(|f| f.bytes).sum::<u64>();
        let budget = TOTAL
            .saturating_sub(used)
            .min(upload::MAX_BYTES.saturating_sub(selected));
        self.busy = true;
        self.worker
            .request((self.thread, handles, root, budget), save);
        Ok(())
    }

    pub fn dispatch(&self, item: Pending, queued: bool) -> Option<Dispatch> {
        self.can_attach().then_some(())?;
        Some(Dispatch {
            id: self.thread,
            item,
            queued,
            target: self.transcript.delivery?,
            dir: self.storage()?,
        })
    }
}

impl Dispatch {
    pub fn stream(&self) -> Result<reqwest::blocking::Body> {
        let files = self.item.parts();
        ensure!(upload::valid(files), "Check the selected files.");
        let header = serde_json::to_vec(&upload::Header {
            id: self.id,
            body: self.item.text().to_owned(),
            delivery: self.target,
            files: files.to_vec(),
        })?;
        ensure!(
            header.len() <= upload::HEADER,
            "Attachment metadata too large."
        );
        let mut bytes = u32::try_from(header.len())?.to_be_bytes().to_vec();
        bytes.extend_from_slice(&header);
        let mut total = u64::try_from(bytes.len())?;
        let mut reader: Box<dyn Read + Send> = Box::new(std::io::Cursor::new(bytes));
        for part in files {
            let file = open(&self.dir, part)?;
            total = total
                .checked_add(part.bytes)
                .context("Attachment size overflow")?;
            reader = Box::new(reader.chain(file.take(part.bytes)));
        }
        Ok(reqwest::blocking::Body::sized(reader, total))
    }
}
