use crate::{
    Action, Panel, Studio,
    controls::{CAPTION, Icon, LABEL, TITLE, button, named, scroll, small},
    worker::App,
};
use rune::{El, col, el, row, text};

impl Studio {
    pub fn toggle_inspector(&mut self) {
        self.display.inspector = !self.display.inspector;
        if self.display.inspector {
            self.display.activity.0 = false;
            self.extend.leave_side();
            self.review = None;
            self.inspect();
        }
    }

    pub fn update_review(&mut self, id: i64, folder: Option<String>, value: String) {
        self.pending.review = None;
        if id == self.active.target.project && folder.as_deref() == self.folder() {
            self.reviewed = Some((id, folder));
            self.review = Some(value);
        } else if self.panel == Some(Panel::Changes) || self.display.inspector {
            self.inspect();
        }
    }

    pub fn review_matches(&self) -> bool {
        self.reviewed.as_ref().is_some_and(|(project, folder)| {
            self.active.target.project == *project && self.folder() == folder.as_deref()
        })
    }

    pub fn inspector_view(&self, frame: crate::frame::Frame) -> El {
        let c = self.data.colors;
        let title = frame
            .band(row())
            .center_y()
            .pr(frame.trailing)
            .h(crate::frame::HEIGHT)
            .child(text("Workspace").font(TITLE).color(c.text).grow(1.))
            .child(small(
                "inspect-side",
                "Refresh changes",
                Icon::Refresh,
                c,
                Action::Inspect,
            ));
        let sheet = self.inspector_sheet();
        let sheet = sheet.child(self.change_summary()).child(named(
            "inspector-diff",
            "Review changes",
            Icon::Git,
            c,
            Action::Show(Panel::Changes),
        ));
        row().h_full().child(self.edge(true)).child(
            col()
                .w(self.splits.inspector() - 5.)
                .h_full()
                .px(8.)
                .child(title)
                .child(scroll("workspace-info").child(sheet)),
        )
    }

    fn inspector_sheet(&self) -> El {
        let c = self.data.colors;
        let folder = self.working_folder().unwrap_or("Choose a folder");
        col()
            .w(244.)
            .padding(12.)
            .gap(4.)
            .radius(c.soft(15.))
            .fill(c.rail)
            .border(1., c.line.alpha(0.65))
            .child(
                button(
                    "inspector-folder",
                    "Project folders",
                    c,
                    Action::Show(Panel::Folder),
                )
                .help(folder)
                .child(Icon::Folder.draw(16., c.muted))
                .child(
                    text(folder.rsplit('/').next().unwrap_or(folder))
                        .font(TITLE)
                        .color(c.text)
                        .min_w(0.)
                        .shrink()
                        .truncate(),
                ),
            )
            .child(named(
                "inspector-term",
                "Open terminal",
                Icon::Terminal,
                c,
                Action::Launch(App::Terminal),
            ))
            .child(named(
                "inspector-github",
                "GitHub",
                Icon::Pull,
                c,
                Action::Show(Panel::Github),
            ))
            .child(el().h(8.))
            .child(el().h(1.).fill(c.line.alpha(0.6)))
    }

    fn change_summary(&self) -> El {
        let c = self.data.colors;
        let mut list = col().padding(9.).gap(9.);
        let Some(value) = self.review.as_deref().filter(|_| self.review_matches()) else {
            return list.child(text("Reading changes…").font(LABEL).color(c.muted));
        };
        if self.working_folder().is_none() {
            return list.child(
                text("Choose a folder to see its branch.")
                    .font(LABEL)
                    .color(c.muted)
                    .wrap(),
            );
        }
        let root = self.working_folder().unwrap_or_default();
        let mut lines = value
            .lines()
            .take(4096)
            .skip_while(|line| *line != root)
            .skip(1);
        let Some(branch) = lines.next().and_then(|line| line.strip_prefix("## ")) else {
            return list.child(text("Git status unavailable").font(LABEL).color(c.muted));
        };
        list = list.child(text(branch).font(LABEL).color(c.text).truncate());
        let mut count = 0usize;
        for line in lines
            .take(2000)
            .take_while(|l| !l.is_empty() && !matches!(*l, "Working tree" | "Staged"))
        {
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
