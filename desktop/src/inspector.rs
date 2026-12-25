use crate::{
    Action, Panel, Studio,
    controls::{CAPTION, Icon, LABEL, named, small},
};
use rune::{El, col, row, text};

impl Studio {
    pub fn update_review(&mut self, id: i64, folder: Option<String>, value: String) {
        self.pending.review = None;
        if id == self.active.target.project && folder.as_deref() == self.folder() {
            self.reviewed = Some((id, folder));
            self.review = Some(value);
        } else if self.panel == Some(Panel::Changes) || self.reviewing() {
            self.inspect();
        }
    }

    pub fn review_matches(&self) -> bool {
        self.reviewed.as_ref().is_some_and(|(project, folder)| {
            self.active.target.project == *project && self.folder() == folder.as_deref()
        })
    }

    /// The side panel shows what changed.
    pub fn reviewing(&self) -> bool {
        self.top.details || self.side_tab() == Some(crate::side::Tab::Changes)
    }

    pub fn inspector_view(&self, frame: crate::frame::Frame) -> El {
        let c = self.data.colors;
        let refresh = small(
            "inspect-side",
            "Refresh changes",
            Icon::Refresh,
            c,
            Action::Inspect,
        );
        let sheet = self.framed("").child(self.change_summary()).child(named(
            "inspector-diff",
            "Review changes",
            Icon::Git,
            c,
            Action::Show(Panel::Changes),
        ));
        self.side_frame("workspace-info", frame, Some(refresh), sheet)
    }

    /// How many files differ from the last commit, once that is known.
    pub fn changed_files(&self) -> Option<usize> {
        let (_, files) = self.last_look()?;
        Some(files.count())
    }

    /// The branch and the changed files of the last look at the folder.
    fn last_look(&self) -> Option<(&str, impl Iterator<Item = &str>)> {
        let value = self.review.as_deref().filter(|_| self.review_matches())?;
        let root = self.working_folder()?;
        let mut lines = value
            .lines()
            .take(4096)
            .skip_while(move |line| *line != root)
            .skip(1);
        let branch = lines.next()?.strip_prefix("## ")?;
        let files = lines
            .take(2000)
            .take_while(|l| !l.is_empty() && !matches!(*l, "Working tree" | "Staged"));
        Some((branch, files))
    }

    fn change_summary(&self) -> El {
        let c = self.data.colors;
        let mut list = col().padding(9.).gap(9.);
        if self.review.is_none() || !self.review_matches() {
            return list.child(text("Reading changes…").font(LABEL).color(c.muted));
        }
        if self.working_folder().is_none() {
            return list.child(
                text("Choose a folder to see its branch.")
                    .font(LABEL)
                    .color(c.muted)
                    .wrap(),
            );
        }
        let Some((branch, files)) = self.last_look() else {
            return list.child(text("Git status unavailable").font(LABEL).color(c.muted));
        };
        list = list.child(text(branch).font(LABEL).color(c.text).truncate());
        let mut count = 0usize;
        for line in files {
            count = count.saturating_add(1);
            if count <= 12
                && let Some((kind, file)) = line.split_at_checked(3)
            {
                list = list.child(
                    row()
                        .gap(7.)
                        .center_y()
                        .child(text(kind.trim()).font(CAPTION.mono()).color(c.signal))
                        .child(
                            text(file)
                                .font(CAPTION)
                                .color(c.muted)
                                .min_w(0.)
                                .shrink()
                                .truncate(),
                        ),
                );
            }
        }
        if count == 0 {
            list = list.child(text("Working tree clean").font(CAPTION).color(c.muted));
        }
        if count > 12 {
            list = list.child(text("More files in Changes").font(CAPTION).color(c.muted));
        }
        list
    }
}
