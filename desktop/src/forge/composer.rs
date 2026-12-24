//! The button at the corner of a pull request and the card it opens: a
//! comment, or a review with its verdict and line comments.
use super::{
    Input, Open, Press, act,
    detail::sure,
    marks::{TALK, Tone, draw},
    parts::{Area, STRONG, filled, quiet, segments, square},
};
use crate::{
    Studio,
    controls::{CAPTION, Icon, button, small},
    theme::Colors,
};
use omarchycode::github::{Verdict, forge::Report};
use rune::{Align, El, Side, col, el, row, text};

fn waiting_words(count: usize) -> String {
    match count {
        0 => String::new(),
        1 => "1 line comment waits in this review.".into(),
        n => format!("{n} line comments wait in this review."),
    }
}

impl Studio {
    pub(super) fn composer_button(&self, open: &Open, report: &Report) -> El {
        let c = self.data.colors;
        let count = open.drafts.len();
        let label = if count > 0 {
            "Review pull request"
        } else {
            "Comment on pull request"
        };
        let mut corner = c.frost(
            button(
                "forge-composer",
                label,
                c,
                act(Input::Composer(!open.composer)),
            )
            .w(36.)
            .h(36.)
            .px(0.)
            .center()
            .help(label),
        );
        corner = corner
            .radius(c.round(10.))
            .border(1., c.edge)
            .child(draw(&TALK, 16., c.text));
        if count > 0 {
            corner = corner.child(
                row()
                    .pin(None, Some(-5.), Some(-5.), None)
                    .h(16.)
                    .min_w(16.)
                    .px(4.)
                    .center()
                    .radius(8.)
                    .fill(c.accent)
                    .child(text(count.to_string()).font(CAPTION).color(c.ink())),
            );
        }
        let mut place = row().pin(None, None, Some(16.), Some(16.)).child(corner);
        if open.composer {
            place = place.child(self.composer_card(open, report));
        }
        place
    }

    fn composer_card(&self, open: &Open, report: &Report) -> El {
        let c = self.data.colors;
        let review = if open.drafts.is_empty() {
            "Review".to_owned()
        } else {
            format!("Review ({})", open.drafts.len())
        };
        let head = row()
            .center_y()
            .child(segments(
                "forge-mode",
                &[
                    ("Comment", !open.reviewing, Input::Reviewing(false)),
                    (&review, open.reviewing, Input::Reviewing(true)),
                ],
                c,
            ))
            .child(el().grow(1.))
            .child(small(
                "forge-close-composer",
                "Close composer",
                Icon::X,
                c,
                act(Input::Composer(false)),
            ));
        let body = if open.reviewing {
            self.review_form(open, report)
        } else {
            self.comment_form(open, report)
        };
        let card = c
            .popover(
                col()
                    .key("forge-composer-card")
                    .w(420.)
                    .padding(12.)
                    .gap(10.),
            )
            .child(head)
            .child(body)
            .children(
                open.refused
                    .as_ref()
                    .map(|words| text(words.clone()).font(CAPTION).color(c.error).wrap()),
            );
        self.follow_anchor(card, "forge-composer", (Side::Top, Align::End, 8.))
    }

    fn comment_form(&self, open: &Open, report: &Report) -> El {
        let c = self.data.colors;
        let empty = open.comment.text.trim().is_empty();
        let mut tools = row().gap(6.).justify_end();
        let access = report.access;
        if report.open() && access.close {
            tools = tools.child(
                sure(
                    "forge-comment-close",
                    "Close with comment",
                    Press::CommentToggle,
                    open,
                    c,
                )
                .disabled(empty || open.busy.is_some()),
            );
        } else if access.reopen && report.merged.is_none() {
            let words = "Reopen with comment";
            tools = tools.child(
                sure("forge-comment-close", words, Press::CommentToggle, open, c)
                    .disabled(empty || open.busy.is_some()),
            );
        }
        let words = if open.busy == Some(Press::Comment) {
            "Posting…"
        } else {
            "Comment"
        };
        let send = Input::Press(Press::Comment);
        col()
            .gap(10.)
            .child(self.area(
                Area {
                    key: "forge-comment",
                    edit: &open.comment,
                    hint: "Leave a comment",
                    lines: 4,
                    held: |o| &mut o.comment,
                },
                send.clone(),
            ))
            .child(tools.child(
                filled("forge-send-comment", words, c, send).disabled(empty || open.busy.is_some()),
            ))
    }

    fn review_form(&self, open: &Open, report: &Report) -> El {
        let c = self.data.colors;
        let verdict = open.chosen_verdict();
        let hint = match verdict {
            Verdict::Approve => "Summarize your review (optional)",
            Verdict::RequestChanges | Verdict::Comment => {
                "Summarize your review or add line comments"
            }
        };
        let silent = open.summary.text.trim().is_empty()
            && open.drafts.is_empty()
            && verdict != Verdict::Approve;
        let words = if open.busy == Some(Press::Submit) {
            "Submitting…"
        } else {
            "Submit review"
        };
        let send = Input::Press(Press::Submit);
        let mut form = col().gap(10.).child(self.area(
            Area {
                key: "forge-summary",
                edit: &open.summary,
                hint,
                lines: 4,
                held: |o| &mut o.summary,
            },
            send.clone(),
        ));
        if !open.drafts.is_empty() {
            form = form.child(
                row()
                    .gap(6.)
                    .center_y()
                    .child(draw(&TALK, 12., Tone::Wait.color(c)))
                    .child(quiet(waiting_words(open.drafts.len()), c).grow(1.))
                    .child(square(
                        "forge-undrafts",
                        "Discard pending line comments",
                        &super::marks::FAIL,
                        c,
                        Input::ClearDrafts,
                    )),
            );
        }
        form.child(
            verdicts(open, report, c).child(el().grow(1.)).child(
                filled("forge-submit", words, c, send).disabled(silent || open.busy.is_some()),
            ),
        )
        .children((report.access.author).then(|| {
            text("You opened this pull request, so your review is a comment.")
                .font(STRONG)
                .color(c.muted)
                .wrap()
        }))
    }
}

/// The verdicts this person can give. Authors can only comment.
fn verdicts(open: &Open, report: &Report, c: Colors) -> El {
    let verdict = open.chosen_verdict();
    let choices: Vec<_> = [
        ("Comment", Verdict::Comment),
        ("Approve", Verdict::Approve),
        ("Request changes", Verdict::RequestChanges),
    ]
    .into_iter()
    .take(if report.access.author { 1 } else { 3 })
    .map(|(words, held)| (words, verdict == held, Input::Verdict(held)))
    .collect();
    row()
        .gap(6.)
        .center_y()
        .child(segments("forge-verdict", &choices, c))
}
