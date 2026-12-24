//! What a thread looks like in the sidebar: a card in its project's color.
//! The project and the time stand on the first line, the title on the second.
//! The last says where it is, by device and branch, and what it is linked to.
//! A thread without a project shows a chat mark and no label.
use super::Input;
use crate::{
    Action, Studio,
    controls::{CAPTION, Icon, LABEL, button, small},
    identity::tone,
    layout::Pane,
};
use rune::{Color, El, col, el, row, text};

/// Space between two cards.
pub const GAP: f32 = 6.;
const EDGE: f32 = 9.;
const LINE: f32 = 18.;
const TITLE_LINE: f32 = 20.;
const SPACE: f32 = 3.;

/// How much of a thread its row tells.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    /// One line.
    Slim,
    /// Under its project's heading, which already names it.
    Folder,
    /// On its own, so it names its project.
    Card,
}

/// The parts of one card.
pub struct Face<'a> {
    /// The project's icon and name. Without one the thread is a plain chat.
    pub project: Option<(El, String)>,
    /// The branch its folder has checked out.
    pub branch: Option<&'a str>,
    pub title: El,
    /// Its state or its time.
    pub slot: El,
    pub provider: El,
    /// What was typed there and not sent.
    pub draft: Option<String>,
    pub device: El,
    /// Links and counts.
    pub marks: Vec<El>,
}

fn cut(words: impl Into<String>, color: Color) -> El {
    text(words.into())
        .font(CAPTION)
        .color(color)
        .truncate()
        .min_w(0.)
        .shrink()
}

fn line(height: f32) -> El {
    row().h(height).center_y().gap(8.)
}

/// The first line of something typed, for one row.
fn first_line(pane: &Pane) -> String {
    let lines = pane.draft.text.lines().map(str::trim);
    let words: String = lines
        .filter(|l| !l.is_empty())
        .take(1)
        .flat_map(|l| l.chars().take(200))
        .collect();
    match (words.is_empty(), pane.queue.len()) {
        (false, _) => words,
        (true, 0) => "Attachments".into(),
        (true, n) => format!("{n} queued"),
    }
}

impl Studio {
    /// A project that stands for no project, as a chat's place does.
    pub fn loose(&self, project: i64) -> bool {
        self.data.loose.contains(&project)
    }

    /// The color of a project's card, or none for a chat.
    pub(super) fn card_tone(&self, project: i64) -> Option<Color> {
        (!self.loose(project)).then(|| tone(self.project_name(project), self.data.colors))
    }

    /// The card itself, in its project's color and stronger when open.
    pub(super) fn card(&self, card: El, tone: Option<Color>, open: bool) -> El {
        let c = self.data.colors;
        let (fill, edge) = match (tone, open) {
            (Some(tone), true) => (tone.alpha(0.16), tone.alpha(0.55)),
            (Some(tone), false) => (tone.alpha(0.06), tone.alpha(0.16)),
            (None, true) => (c.text.alpha(0.1), c.text.alpha(0.3)),
            (None, false) => (c.text.alpha(0.035), c.text.alpha(0.09)),
        };
        card.radius(f32::from(self.options.shown().row_corner))
            .fill(fill)
            .border(1., edge)
            .hover(tone.unwrap_or(c.text).alpha(0.12))
    }

    /// Lays a card out in `frame`, as tall as what it says.
    pub(super) fn card_face(&self, frame: El, shape: Shape, face: Face<'_>) -> El {
        let c = self.data.colors;
        let named = shape != Shape::Folder;
        let mark = match &face.project {
            Some(_) => None,
            None => Some(Icon::Chat.draw(14., c.muted)),
        };
        if shape == Shape::Slim {
            let mark = face.project.map(|(mark, _)| mark).or(mark);
            return frame
                .h(34.)
                .children(mark)
                .child(face.title)
                .child(face.provider)
                .child(face.slot);
        }
        let mut branch = face.branch;
        let mut slot = Some(face.slot);
        let mut lines = Vec::new();
        match face.project.filter(|_| named) {
            Some((mark, name)) => {
                let ink = tone(&name, c);
                let head = line(LINE)
                    .child(mark)
                    .child(cut(name, ink))
                    .children(branch.take().map(|b| self.branch_words(b)))
                    .child(el().grow(1.))
                    .children(slot.take());
                lines.extend([head, line(TITLE_LINE).child(face.title)]);
            }
            None => lines.push(line(TITLE_LINE).children(mark).child(face.title)),
        }
        lines.extend(face.draft.map(|words| self.draft_words(words)));
        if let Some(slot) = slot.take() {
            let first = lines.remove(0);
            lines.insert(0, first.child(slot));
        }
        lines.push(
            line(LINE)
                .child(face.device)
                .children(branch.map(|b| self.branch_words(b)))
                .child(el().grow(1.))
                .children(face.marks)
                .child(face.provider),
        );
        let height = lines
            .iter()
            .fold(2. * EDGE - SPACE, |h, _| h + LINE + SPACE);
        frame
            .h(height + TITLE_LINE - LINE)
            .child(col().grow(1.).shrink().min_w(0.).gap(SPACE).children(lines))
    }

    fn draft_words(&self, words: String) -> El {
        let ink = super::Tone::Warning.ink(self.data.colors);
        line(LINE)
            .label(format!("Draft: {words}"))
            .child(Icon::Edit.draw(12., ink))
            .child(cut(words, ink))
            .child(el().grow(1.))
    }

    /// A worktree's branch looks like any other: a folder here would read as
    /// the folder's name. The card's help names the worktree.
    fn branch_words(&self, branch: &str) -> El {
        let c = self.data.colors;
        row()
            .key("branch")
            .center_y()
            .gap(3.)
            .min_w(0.)
            .shrink()
            .child(Icon::Git.draw(12., c.muted))
            .child(cut(branch, c.muted))
    }

    /// The unsent words waiting for a thread that is not on screen.
    pub(super) fn waiting_draft(&self, thread: i64) -> Option<String> {
        let mut parked = self.drafts.iter();
        let pane = parked.find(|p| p.target.thread == Some(thread) && p.has_draft())?;
        Some(first_line(pane))
    }

    /// Drafts of threads that do not exist yet, the last one left first.
    pub fn draft_rows(&self, mut list: El) -> El {
        for (at, pane) in self.drafts.iter().enumerate().rev() {
            if pane.target.thread.is_none() && pane.has_draft() {
                list = list.child(self.draft_card(at, pane));
            }
        }
        list
    }

    fn draft_card(&self, at: usize, pane: &Pane) -> El {
        let c = self.data.colors;
        let project = pane.target.project;
        let words = first_line(pane);
        let ink = super::Tone::Warning.ink(c);
        let face = Face {
            project: self.card_project(project),
            branch: self
                .project_root(project)
                .filter(|_| !self.loose(project))
                .and_then(|root| self.data.sidebar.places.get(&root))
                .map(|p| p.branch.as_str()),
            title: text(words.clone())
                .font(LABEL)
                .color(c.text)
                .truncate()
                .min_w(0.)
                .shrink()
                .grow(1.),
            slot: row()
                .gap(4.)
                .center_y()
                .child(Icon::Edit.draw(12., ink))
                .child(text("Draft").font(CAPTION).color(ink))
                .group_opacity(1., 0.),
            provider: self.provider_mark(&pane.provider, 13.),
            draft: None,
            device: self.own_device(),
            marks: Vec::new(),
        };
        let shape = self.shape(true);
        let open = button(
            format!("draft-{at}"),
            format!("Draft: {words}"),
            c,
            Action::Thread(Input::Draft(at)),
        )
        .hover(c.text.alpha(0.));
        let drop = small(
            format!("draft-drop-{at}"),
            "Discard draft",
            Icon::X,
            c,
            Action::Thread(Input::DropDraft(at)),
        )
        .w(24.)
        .h(26.)
        .group_opacity(0., 1.)
        .pin(None, Some(4.), Some(4.), None);
        let row = row()
            .key(format!("draft-row-{at}"))
            .hover_group()
            .child(
                self.card_face(open, shape, face)
                    .grow(1.)
                    .min_w(0.)
                    .shrink(),
            )
            .child(drop);
        self.card(row, self.card_tone(project), false)
    }

    /// A project's icon and name on a card. A chat has neither.
    pub(super) fn card_project(&self, project: i64) -> Option<(El, String)> {
        (!self.loose(project)).then(|| {
            (
                self.project_mark(project, 14.),
                self.project_name(project).to_owned(),
            )
        })
    }
}
