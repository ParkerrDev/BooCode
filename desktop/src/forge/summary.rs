//! The Summary tab: reviewers, labels, description, checks and comments.
use super::{
    Input, Open, Part, Press, act,
    marks::{EYE, HAMMER, SORT, TAG, check, draw, review},
    parts::{Area, STRONG, filled, ghost, label, outline, quiet, square},
};
use crate::{
    Studio,
    controls::{Icon, LABEL, button, scroll, small, turning},
    theme::Colors,
};
use omarchycode::github::forge::{Ask, Check, CheckState, NoteKind, Report};
use rune::{El, col, el, row, text};

/// `Labels   chip chip`, with the name in a column of its own.
pub fn meta(mark: &'static rune::Icon, name: &str, value: El, c: Colors) -> El {
    row()
        .gap(8.)
        .child(
            row()
                .w(96.)
                .h(24.)
                .gap(6.)
                .center_y()
                .child(draw(mark, 14., c.muted))
                .child(quiet(name, c)),
        )
        .child(value.grow(1.).shrink().min_w(0.))
}

pub fn section(title: impl Into<String>, tools: Option<El>, c: Colors) -> El {
    row()
        .h(38.)
        .center_y()
        .gap(6.)
        .child(text(title.into()).font(STRONG).color(c.muted))
        .child(el().grow(1.))
        .children(tools)
}

impl Studio {
    pub(super) fn labels_view(&self, report: &Report) -> El {
        let c = self.data.colors;
        let mut chips = row().wrap().gap(4.).min_h(24.).center_y();
        if report.item.labels.is_empty() {
            chips = chips.child(quiet("None", c));
        }
        for held in report.item.labels.iter().take(60) {
            chips = chips.child(label(held, 0, c));
        }
        meta(&TAG, "Labels", chips, c)
    }

    pub(super) fn body_view(&self, open: &Open, report: &Report) -> El {
        let c = self.data.colors;
        if open.editing == Some(Part::Body) {
            return col()
                .gap(8.)
                .child(self.area(
                    Area {
                        key: "forge-edit",
                        edit: &open.edit,
                        hint: "Description",
                        lines: 6,
                        held: |o| &mut o.edit,
                    },
                    Input::Press(Press::Save),
                ))
                .child(
                    row()
                        .gap(6.)
                        .justify_end()
                        .child(outline("forge-keep-body", "Cancel", c, Input::Edit(None)))
                        .child(
                            filled("forge-save-body", "Save", c, Input::Press(Press::Save))
                                .disabled(open.busy.is_some()),
                        ),
                );
        }
        if super::parts::clean(&report.body).is_empty() {
            return text("No description provided.").font(LABEL).color(c.muted);
        }
        self.writing(&report.body)
    }

    pub(super) fn body_section(&self, open: &Open, report: &Report) -> El {
        let c = self.data.colors;
        let edit = (report.access.edit && open.editing != Some(Part::Body)).then(|| {
            small(
                "forge-edit-body",
                "Edit description",
                Icon::Edit,
                c,
                act(Input::Edit(Some(Part::Body))),
            )
        });
        col()
            .child(section("Description", edit, c))
            .child(self.body_view(open, report))
    }

    pub(super) fn summary_tab(&self, open: &Open, report: &Report) -> El {
        scroll("forge-summary-tab")
            .px(16.)
            .pt(10.)
            .pb(72.)
            .child(self.reviewers_view(report))
            .child(self.labels_view(report))
            .child(self.body_section(open, report))
            .child(self.checks_view(open, report))
            .child(self.comments_view(open, report))
    }

    fn reviewers_view(&self, report: &Report) -> El {
        let c = self.data.colors;
        let mut people = row().wrap().gap(10.).min_h(24.).center_y();
        if report.reviewers.is_empty() {
            people = people.child(quiet("None", c));
        }
        for reviewer in report.reviewers.iter().take(30) {
            let outcome = reviewer.outcome.filter(|o| *o != NoteKind::Comment);
            let (mark, tone, words) = outcome.map_or(
                (
                    &super::marks::WAITING,
                    super::marks::Tone::Wait,
                    "Awaiting review",
                ),
                review,
            );
            people = people.child(
                row()
                    .gap(5.)
                    .center_y()
                    .help(format!("{}: {words}", reviewer.person.login))
                    .child(self.face(Some(&reviewer.person), 16.))
                    .child(quiet(reviewer.person.login.clone(), c).color(c.text))
                    .child(draw(mark, 12., tone.color(c))),
            );
        }
        meta(&EYE, "Reviewers", people, c)
    }

    fn checks_view(&self, open: &Open, report: &Report) -> El {
        let c = self.data.colors;
        let line = report.checks_line();
        let head = button(
            "forge-checks",
            format!("Checks, {line}"),
            c,
            act(Input::Checks),
        )
        .h(38.)
        .px(0.)
        .gap(6.)
        .hover(rune::Color::TRANSPARENT)
        .child(turning(open.checks, 12., c.muted))
        .child(text("Checks").font(STRONG).color(c.muted))
        .child(el().grow(1.))
        .child(quiet(line, c));
        let mut block = col().child(head);
        if !open.checks {
            return block;
        }
        for (at, check) in report.checks.iter().enumerate().take(200) {
            block = block.child(self.check_row(check, at));
        }
        block
    }

    fn check_row(&self, held: &Check, at: usize) -> El {
        let c = self.data.colors;
        let (mark, tone) = check(held.state);
        let words = held
            .detail
            .clone()
            .unwrap_or_else(|| held.state.label().into());
        let mut line = row()
            .gap(8.)
            .grow(1.)
            .shrink()
            .min_w(0.)
            .center_y()
            .child(draw(mark, 13., tone.color(c)))
            .child(
                quiet(held.name.clone(), c)
                    .color(c.text)
                    .grow(1.)
                    .shrink()
                    .min_w(0.)
                    .truncate(),
            )
            .child(quiet(words, c).max_w(180.).truncate());
        if let Some(url) = &held.url {
            line = button(
                format!("forge-check-{at}"),
                format!("Open {}", held.name),
                c,
                act(Input::Browse(url.clone())),
            )
            .h(30.)
            .grow(1.)
            .shrink()
            .min_w(0.)
            .child(line);
        } else {
            line = line.h(30.).px(9.);
        }
        let mut whole = row().center_y().gap(4.).child(line);
        if held.state == CheckState::Failed {
            let fix = Input::Start(Ask::Check(at));
            whole = whole.child(ghost(format!("forge-fix-check-{at}"), "Fix", c, fix));
        }
        whole
    }

    /// Comments, reviews and conversations with when they were written.
    fn comments(&self, open: &Open, report: &Report) -> Vec<(i64, El)> {
        let notes = report
            .notes
            .iter()
            .enumerate()
            .filter(|(_, n)| !n.body.trim().is_empty());
        let mut items: Vec<(i64, El)> = notes
            .map(|(at, note)| (note.at, self.note_card(note, at, report)))
            .collect();
        for (at, remark) in report.remarks.iter().enumerate() {
            if remark.resolved && !open.settled {
                continue;
            }
            let when = remark.notes.first().map_or(0, |n| n.at);
            items.push((when, self.remark_card(open, remark, at)));
        }
        items.sort_by_key(|(at, _)| {
            if open.newest {
                at.saturating_neg()
            } else {
                *at
            }
        });
        items
    }

    fn comments_view(&self, open: &Open, report: &Report) -> El {
        let c = self.data.colors;
        let settled = report.remarks.iter().filter(|r| r.resolved).count();
        let items = self.comments(open, report);
        let count = items.len();
        let mut tools = row().gap(2.).center_y();
        if settled > 0 {
            let words = if open.settled {
                "Hide resolved"
            } else {
                "Show resolved"
            };
            tools = tools.child(ghost(
                "forge-settled",
                format!("{words} ({settled})"),
                c,
                Input::Settled,
            ));
        }
        tools = tools.child(square(
            "forge-newest",
            if open.newest {
                "Oldest first"
            } else {
                "Newest first"
            },
            &SORT,
            c,
            Input::Newest(!open.newest),
        ));
        let mut block =
            col()
                .gap(12.)
                .child(section(format!("Comments ({count})"), Some(tools), c));
        if count == 0 {
            block = block.child(quiet("No comments yet.", c));
        }
        if report.partial {
            block = block.child(quiet("GitHub holds more than is shown here.", c));
        }
        block.children(items.into_iter().take(300).map(|(_, card)| card))
    }
}

/// The button that starts a thread about one comment.
pub fn fix(key: String, ask: Ask, c: Colors) -> El {
    square(key, "Fix in a thread", &HAMMER, c, Input::Start(ask))
}
