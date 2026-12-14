use crate::{
    Action, Change, Studio,
    controls::{BODY, CAPTION, Icon, LABEL, button},
};
use rune::{El, TextEdit, Tx, col, row, text, text_input};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Default, PartialEq)]
pub enum Source {
    #[default]
    Local,
    Create,
    Clone,
}

/// Key, title, description, icon and source, in T3 Code's order.
type SourceRow = (&'static str, &'static str, &'static str, Icon, Source);

const SOURCES: [SourceRow; 3] = [
    (
        "project-new",
        "New project",
        "Start a new Git repository from a name",
        Icon::Add,
        Source::Create,
    ),
    (
        "project-local",
        "Local folder",
        "Browse a folder on disk",
        Icon::Folder,
        Source::Local,
    ),
    (
        "project-clone",
        "Git URL",
        "Clone from a remote URL",
        Icon::Git,
        Source::Clone,
    ),
];

impl Studio {
    pub fn project_mode(&mut self, mode: Source, tx: &mut Tx) {
        if self.source == mode {
            return;
        }
        if mode == Source::Local {
            self.field.clear();
        } else if self.source == Source::Local
            && self.field.text.is_empty()
            && let Some(home) = std::env::var_os("HOME")
        {
            let parent = PathBuf::from(home);
            let dev = parent.join("Dev");
            self.field
                .replace_text(if dev.is_dir() { dev } else { parent }.to_string_lossy());
        }
        self.source = mode;
        tx.focus(
            if mode == Source::Clone {
                "project-url"
            } else {
                "name"
            },
            false,
        );
    }

    pub fn submit_project(&mut self, value: String) {
        let name = self.name.text.trim();
        if self.source == Source::Local {
            let title = if name.is_empty() {
                Path::new(&value)
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("Project")
            } else {
                name
            };
            self.write(Change::Project(title.into(), vec![value]));
        } else {
            let url =
                (self.source == Source::Clone).then(|| self.remote_url.text.trim().to_owned());
            self.write(Change::Repository(value, name.into(), url));
        }
    }

    pub fn project_fields(&self, mut list: El) -> El {
        let c = self.data.colors;
        let mut choices = col().key("project-sources").gap(2.);
        for entry in &SOURCES {
            choices = choices.child(self.source_row(entry));
        }
        list = list.child(choices);
        if self.source == Source::Clone {
            let url = text_input(&self.remote_url, BODY)
                .key("project-url")
                .single_line()
                .label("Git URL")
                .placeholder("https://github.com/owner/repository.git", c.muted)
                .color(c.text)
                .w_full()
                .on_edit(|s: &mut Self| -> &mut TextEdit { &mut s.remote_url })
                .on_submit(|s: &mut Self, _| s.submit());
            list = list.child(
                row()
                    .center_y()
                    .px(14.)
                    .h(44.)
                    .radius(8.)
                    .fill(c.rail)
                    .child(url),
            );
        }
        let name = match self.source {
            Source::Create => "Project name",
            Source::Local => "Name (optional)",
            Source::Clone => "Name (defaults to repository name)",
        };
        list.child(row().child(self.field(name, true)))
    }

    /// The folder a new project would be made in, shown before it is.
    pub fn creates_caption(&self, list: El) -> El {
        let name = self.name.text.trim();
        let parent = self.field.text.trim();
        if self.source != Source::Create || name.is_empty() || parent.is_empty() {
            return list;
        }
        let path = Path::new(parent).join(name);
        list.child(
            text(format!("Creates {}", path.to_string_lossy()))
                .key("project-creates")
                .font(CAPTION)
                .color(self.data.colors.muted)
                .truncate(),
        )
    }

    /// T3 Code's source row: icon, title, and what it does underneath.
    fn source_row(&self, &(key, label, about, icon, mode): &SourceRow) -> El {
        let c = self.data.colors;
        let chosen = self.source == mode;
        let row = button(key, label, c, Action::Source(mode))
            .h(48.)
            .gap(10.)
            .child(icon.draw(16., if chosen { c.text } else { c.muted }))
            .child(
                col()
                    .gap(1.)
                    .grow(1.)
                    .min_w(0.)
                    .child(text(label).font(LABEL).color(c.text))
                    .child(text(about).font(CAPTION).color(c.muted).truncate()),
            );
        if chosen {
            row.fill(c.tint).child(Icon::Check.draw(12., c.accent))
        } else {
            row
        }
    }
}
