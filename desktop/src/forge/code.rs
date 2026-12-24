//! The Code tab: each file's patch, and comments on its lines. A comment
//! waits in the review until that is submitted.
use super::{
    Input, Open, Spot, act,
    marks::{TALK, Tone, draw},
    parts::{Area, MONO, STRONG, blank, changed, filled, outline, quiet, square},
};
use crate::{
    Studio,
    controls::{button, scroll, turning},
    theme::Colors,
};
use omarchycode::github::forge::{Draft, File, Line, Mark, Remark, Report};
use rune::{El, TextStyle, col, row, text};

/// Lines of all files that open by themselves, and the most one file shows.
const OPENED: usize = 900;
const SHOWN: usize = 1_200;
const PATCH: TextStyle = TextStyle::new(12., 400.).mono().lh(20.);

/// The side and number a comment on this line goes to.
fn target(line: &Line) -> Option<(u64, bool)> {
    match line.mark {
        Mark::Removed => line.old.map(|n| (n, true)),
        Mark::Added | Mark::Same => line.new.map(|n| (n, false)),
        Mark::Hunk => None,
    }
}

fn number(value: Option<u64>, c: Colors) -> El {
    row().w(40.).h(20.).justify_end().child(
        text(value.map_or_default(|n| n.to_string()))
            .font(PATCH)
            .color(c.muted.alpha(0.7)),
    )
}

impl Studio {
    pub(super) fn code_tab(&self, open: &Open, report: &Report) -> El {
        let c = self.data.colors;
        let files = match &open.files {
            Some(Ok(files)) => files,
            Some(Err(error)) => {
                let again = outline("forge-files-retry", "Retry", c, Input::Tab(open.tab));
                return blank(
                    "Could not load the changes",
                    &error.to_string(),
                    Some(again),
                    c,
                );
            }
            None => return blank("Loading changes…", "", None, c),
        };
        if files.is_empty() {
            return blank("No changed files", "", None, c);
        }
        let mut list = scroll("forge-code-tab").px(12.).pt(10.).pb(72.).gap(10.);
        let mut total = 0_usize;
        for (at, file) in files.iter().enumerate() {
            total = total.saturating_add(file.lines.len());
            let shown = (total <= OPENED) != open.folded.contains(&at);
            list = list.child(self.file_view(open, file, at, shown));
        }
        let missing = report
            .item
            .files
            .saturating_sub(u64::try_from(files.len()).unwrap_or(u64::MAX));
        if missing > 0 {
            let words = format!("{missing} more files are only on GitHub.");
            list = list.child(quiet(words, c).padding(8.));
        }
        list
    }

    fn file_view(&self, open: &Open, file: &File, at: usize, shown: bool) -> El {
        let c = self.data.colors;
        let name = file
            .before
            .as_ref()
            .filter(|b| **b != file.path)
            .map_or_else(
                || file.path.clone(),
                |before| format!("{before} → {}", file.path),
            );
        let head = button(
            format!("forge-file-{at}"),
            name.clone(),
            c,
            act(Input::Fold(at)),
        )
        .h(34.)
        .px(10.)
        .radius(0.)
        .fill(c.text.alpha(0.03))
        .child(turning(shown, 12., c.muted))
        .child(
            text(name.clone())
                .font(MONO)
                .color(c.text)
                .grow(1.)
                .shrink()
                .min_w(0.)
                .truncate()
                .help(name),
        )
        .child(changed(file.added, file.removed, c));
        let mut card = col()
            .w_full()
            .radius(c.round(8.))
            .border(1., c.text.alpha(0.1))
            .clip_rounded(c.round(8.))
            .child(head);
        if !shown {
            return card;
        }
        if file.lines.is_empty() {
            let words = "GitHub does not show this file's changes as text.";
            return card.child(quiet(words, c).padding(12.));
        }
        for line in file.lines.iter().take(SHOWN) {
            card = card.child(self.patch_line(open, file, line));
            if let Some((n, before)) = target(line) {
                card = card.children(self.beside(open, file, n, before));
            }
        }
        let hidden = file.lines.len().saturating_sub(SHOWN);
        if hidden > 0 {
            card = card.child(quiet(format!("{hidden} more lines are on GitHub."), c).padding(12.));
        }
        card
    }

    fn patch_line(&self, open: &Open, file: &File, line: &Line) -> El {
        let c = self.data.colors;
        let words = text(line.text.replace('\t', "    ")).font(PATCH);
        if line.mark == Mark::Hunk {
            return row()
                .px(10.)
                .py(3.)
                .fill(c.text.alpha(0.04))
                .child(words.color(c.muted).shrink().truncate());
        }
        let (sign, wash) = match line.mark {
            Mark::Added => ("+", Tone::Good.color(c).alpha(0.1)),
            Mark::Removed => ("-", Tone::Bad.color(c).alpha(0.1)),
            _ => (" ", rune::Color::TRANSPARENT),
        };
        let gutter = row()
            .gap(4.)
            .child(number(line.old, c))
            .child(number(line.new, c))
            .child(
                row()
                    .w(14.)
                    .center()
                    .child(text(sign).font(PATCH).color(c.muted)),
            );
        let content = words
            .color(c.text)
            .grow(1.)
            .shrink()
            .min_w(0.)
            .wrap_anywhere()
            .selectable(true);
        let place = target(line).filter(|_| open.report.as_ref().is_some_and(Report::open));
        let gutter = match place {
            Some((n, before)) => {
                let spot = Spot {
                    path: file.path.clone(),
                    line: n,
                    before,
                };
                let side = if before { "old" } else { "new" };
                gutter
                    .key(format!("forge-line-{}-{side}-{n}", file.path))
                    .role("button")
                    .label(format!("Comment on line {n}"))
                    .hover(c.text.alpha(0.12))
                    .help("Comment on this line")
                    .on_press(move |s: &mut Self, tx: &mut rune::Tx| {
                        s.act(act(Input::Spot(Some(spot.clone()))), tx);
                    })
            }
            None => gutter,
        };
        row().w_full().fill(wash).child(gutter).child(content)
    }

    /// What belongs under one line: conversations, waiting comments, the field.
    fn beside(&self, open: &Open, file: &File, line: u64, before: bool) -> Option<El> {
        let c = self.data.colors;
        let here = |r: &Remark| r.path == file.path && r.line == Some(line) && r.before == before;
        let mut items: Vec<El> = open
            .report
            .iter()
            .flat_map(|report| &report.remarks)
            .enumerate()
            .filter(|(_, r)| here(r) && !r.resolved && !r.outdated)
            .map(|(at, r)| self.remark_card(open, r, at))
            .collect();
        for (at, draft) in open.drafts.iter().enumerate() {
            if draft.path == file.path && draft.line == line && draft.before == before {
                items.push(waiting(draft, at, c));
            }
        }
        let writing = open
            .spot
            .as_ref()
            .is_some_and(|s| s.path == file.path && s.line == line && s.before == before);
        if writing {
            items.push(self.line_field(open));
        }
        (!items.is_empty()).then(|| {
            col()
                .padding(10.)
                .gap(8.)
                .fill(c.background)
                .children(items)
        })
    }

    fn line_field(&self, open: &Open) -> El {
        let c = self.data.colors;
        col()
            .gap(8.)
            .child(self.area(
                Area {
                    key: "forge-short",
                    edit: &open.short,
                    hint: "Leave a comment",
                    lines: 2,
                    held: |o| &mut o.short,
                },
                Input::AddDraft,
            ))
            .child(
                row()
                    .gap(6.)
                    .justify_end()
                    .child(outline("forge-unspot", "Cancel", c, Input::Spot(None)))
                    .child(
                        filled("forge-add-draft", "Add to review", c, Input::AddDraft)
                            .disabled(open.short.text.trim().is_empty()),
                    ),
            )
    }
}

/// A comment that is written but not sent.
pub fn waiting(draft: &Draft, at: usize, c: Colors) -> El {
    col()
        .padding(10.)
        .gap(5.)
        .radius(c.round(8.))
        .border(1., Tone::Wait.color(c).alpha(0.45))
        .child(
            row()
                .gap(6.)
                .center_y()
                .child(draw(&TALK, 12., Tone::Wait.color(c)))
                .child(text("Pending").font(STRONG).color(c.muted))
                .child(
                    quiet(format!("{}:{}", draft.path, draft.line), c)
                        .grow(1.)
                        .shrink()
                        .min_w(0.)
                        .truncate(),
                )
                .child(square(
                    format!("forge-undraft-{at}"),
                    "Discard this comment",
                    &super::marks::FAIL,
                    c,
                    Input::DropDraft(at),
                )),
        )
        .child(
            text(draft.body.clone())
                .font(super::parts::PROSE)
                .color(c.text)
                .wrap_anywhere(),
        )
}
