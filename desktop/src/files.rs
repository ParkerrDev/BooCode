use crate::{
    Action, Pane, PaneAction, Studio,
    controls::{CAPTION, Icon, LABEL, small},
    worker::Change,
};
use omarchycode::{DraftFile, MAX_FILES, Store};
use rune::{El, FileDialogOptions, ScrollSpec, Tx, col, row, text};
use std::path::PathBuf;

#[derive(Clone, Copy)]
pub enum Input {
    Select,
    Remove(usize),
    Reuse(i64),
    Save(i64),
}

#[derive(Clone, Debug)]
pub enum Task {
    Select(Vec<PathBuf>),
    Remove(usize, DraftFile),
    Reuse(i64),
    Save(i64, PathBuf),
}

#[derive(Clone, Debug)]
pub enum Applied {
    Added(Vec<DraftFile>),
    Removed(usize),
    Saved,
}

impl Task {
    pub fn apply(self, store: &Store) -> omarchycode::Result<Applied> {
        match self {
            Self::Select(paths) => {
                let mut files = Vec::new();
                for path in paths.iter().take(MAX_FILES) {
                    match store.stage_file(path) {
                        Ok(file) => files.push(file),
                        Err(error) => {
                            for file in &files {
                                store.discard_file(file)?;
                            }
                            return Err(error);
                        }
                    }
                }
                Ok(Applied::Added(files))
            }
            Self::Remove(index, file) => {
                store.discard_file(&file)?;
                Ok(Applied::Removed(index))
            }
            Self::Reuse(id) => Ok(Applied::Added(vec![store.stage_attachment(id)?])),
            Self::Save(id, path) => {
                store.export_attachment(id, &path)?;
                Ok(Applied::Saved)
            }
        }
    }
}

impl Studio {
    pub fn file_action(&mut self, input: Input, tx: &mut Tx) {
        match input {
            Input::Select => {
                let (n, target) = (self.active.number, self.active.target);
                let options = FileDialogOptions {
                    title: "Attach files".into(),
                    ..FileDialogOptions::default()
                };
                tx.open_files(options, move |s: &mut Self, result, _| match result {
                    Ok(Some(files)) => {
                        if s.active.number != n
                            || s.active.target != target
                            || s.panel.is_some()
                            || s.pending.write
                            || s.pending.quit
                        {
                            s.note = Some("Conversation changed. Choose the files again.".into());
                        } else {
                            s.attach_files(files);
                        }
                    }
                    Ok(None) => (),
                    Err(error) => s.note = Some(error.to_string()),
                });
            }
            Input::Remove(index) => {
                if let Some(file) = self.active.files.get(index) {
                    self.write(Change::Files(Task::Remove(index, file.clone())));
                }
            }
            Input::Reuse(id) if self.active.files.len() < MAX_FILES => {
                self.write(Change::Files(Task::Reuse(id)));
            }
            Input::Reuse(_) => self.note = Some("Attach up to 100 files.".into()),
            Input::Save(id) => {
                let options = FileDialogOptions {
                    title: "Save a copy".into(),
                    ..FileDialogOptions::default()
                };
                tx.save_file(options, move |s: &mut Self, result, _| match result {
                    Ok(Some(path)) if !s.pending.write && !s.pending.quit => {
                        s.write(Change::Files(Task::Save(id, path)));
                    }
                    Ok(Some(_)) => {
                        s.note = Some("Another change is being saved. Try again.".into());
                    }
                    Ok(None) => (),
                    Err(error) => s.note = Some(error.to_string()),
                });
            }
        }
    }

    pub fn attach_files(&mut self, files: Vec<PathBuf>) {
        if self.active.files.len().saturating_add(files.len()) > MAX_FILES {
            self.note = Some("Attach up to 100 files.".into());
        } else if !files.is_empty() {
            self.write(Change::Files(Task::Select(files)));
        }
    }

    pub fn files_applied(&mut self, result: Applied) {
        match result {
            Applied::Added(files) => self.active.files.extend(files),
            Applied::Removed(index) if index < self.active.files.len() => {
                self.active.files.remove(index);
            }
            Applied::Removed(_) => {
                self.note = Some("Draft changed. Check the files before sending.".into());
            }
            Applied::Saved => {
                self.note = Some("Saved a copy.".into());
                return;
            }
        }
        if let Err(e) = self.save_workspace() {
            self.note = Some(e.to_string());
        }
    }

    fn file_label(&self, name: &str, size: u64) -> El {
        let c = self.data.colors;
        let size = match size {
            1 => "1 byte".into(),
            0..=1023 => format!("{size} bytes"),
            _ => format!("{} KB", size.div_ceil(1024)),
        };
        row()
            .gap(8.)
            .center_y()
            .h(32.)
            .pl(10.)
            .radius(c.soft(9.))
            .fill(c.text.alpha(0.05))
            .min_w(0.)
            .max_w(310.)
            .shrink()
            .child(Icon::Clip.draw(15., c.muted))
            .child(
                text(name.to_owned())
                    .font(LABEL)
                    .color(c.text)
                    .truncate()
                    .shrink()
                    .min_w(0.)
                    .help(name.to_owned()),
            )
            .child(text(size).font(CAPTION).color(c.muted))
    }

    pub fn draft_files(&self, pane: &Pane) -> El {
        let n = pane.number;
        let mut files = row().gap(6.).flex_wrap().w_full();
        for (i, file) in pane.files.iter().enumerate().take(MAX_FILES) {
            let action = Action::InPane(n, PaneAction::File(Input::Remove(i)));
            files = files.child(
                self.file_label(&file.name, u64::from(file.bytes)).child(
                    small(
                        format!("pane-{n}/remove-{i}"),
                        "Remove file",
                        Icon::X,
                        self.data.colors,
                        action,
                    )
                    .help(format!("Remove {}", file.name)),
                ),
            );
        }
        col()
            .key(format!("pane-{n}/files"))
            .w_full()
            .h(if pane.files.len() == 1 { 32. } else { 70. })
            .scroll(ScrollSpec::default())
            .child(files)
    }

    pub fn sent_files(&self, n: u8, message: &omarchycode::Message) -> El {
        let c = self.data.colors;
        let mut files = row().flex_wrap().gap(6.).w_full();
        if message.role == "user" {
            files = files.justify_end();
        }
        for file in message.attachments.iter().take(128) {
            let id = file.id;
            let mut label = self.file_label(&file.name, file.bytes.unsigned_abs());
            if file.available {
                label = label
                    .child(small(
                        format!("reuse-{id}"),
                        "Attach again",
                        Icon::Add,
                        c,
                        Action::InPane(n, PaneAction::File(Input::Reuse(id))),
                    ))
                    .child(small(
                        format!("save-{id}"),
                        "Save a copy",
                        Icon::SaveFile,
                        c,
                        Action::InPane(n, PaneAction::File(Input::Save(id))),
                    ));
            } else {
                label = label
                    .pr(10.)
                    .child(text("Unavailable").font(CAPTION).color(c.muted));
            }
            files = files.child(label);
        }
        files
    }
}
