//! Comments, review conversations and the timeline.
use super::{
    Input, Open, Press, act,
    marks::{COMMIT, SORT, draw, review},
    parts::{Area, MONO, STRONG, ago, filled, ghost, outline, quiet, square},
    summary::fix,
};
use crate::{
    Studio,
    controls::{LABEL, button, scroll},
    theme::Colors,
};
use omarchycode::github::forge::{Ask, Commit, Kind, Note, NoteKind, Remark, Report};
use rune::{El, col, el, row, text};

fn card(c: Colors) -> El {
    col()
        .w_full()
        .radius(c.round(8.))
        .border(1., c.text.alpha(0.1))
}

/// When something was written. Pressing it opens it on GitHub.
fn when(key: String, at: i64, url: &str, c: Colors) -> El {
    if url.is_empty() {
        return quiet(ago(at), c);
    }
    button(key, "Open on GitHub", c, act(Input::Browse(url.to_owned())))
        .h(20.)
        .px(3.)
        .help("Open on GitHub")
        .child(quiet(ago(at), c))
}

impl Studio {
    fn byline(&self, note: &Note) -> El {
        let c = self.data.colors;
        let login = note.author.as_ref().map_or("ghost", |a| a.login.as_str());
        let mut line = row()
            .gap(6.)
            .center_y()
            .child(self.face(note.author.as_ref(), 16.))
            .child(
                text(login.to_owned())
                    .font(STRONG)
                    .color(c.text)
                    .shrink()
                    .truncate(),
            );
        if note.kind != NoteKind::Comment {
            let (mark, tone, words) = review(note.kind);
            line = line
                .child(draw(mark, 12., tone.color(c)))
                .child(quiet(words.to_lowercase(), c));
        }
        line.child(when(format!("forge-at-{}", note.id), note.at, &note.url, c))
    }

    /// One comment or review with words, in a bordered card.
    pub(super) fn note_card(&self, note: &Note, at: usize, report: &Report) -> El {
        let c = self.data.colors;
        let mut head = self.byline(note).child(el().grow(1.));
        if report.item.kind == Kind::Pull && report.open() {
            head = head.child(fix(format!("forge-fix-note-{at}"), Ask::Note(at), c));
        }
        let body = if note.hidden {
            quiet("Hidden on GitHub.", c)
        } else {
            self.writing(&note.body)
        };
        card(c).padding(12.).gap(8.).child(head).child(body)
    }

    /// A conversation on one line of the diff.
    pub(super) fn remark_card(&self, open: &Open, remark: &Remark, at: usize) -> El {
        let c = self.data.colors;
        let place = remark.line.map_or(remark.path.clone(), |line| {
            format!("{}:{line}", remark.path)
        });
        let mut head = row()
            .px(12.)
            .h(34.)
            .gap(6.)
            .center_y()
            .fill(c.text.alpha(0.03))
            .child(
                text(place.clone())
                    .font(MONO)
                    .color(c.muted)
                    .grow(1.)
                    .shrink()
                    .min_w(0.)
                    .truncate()
                    .help(place),
            );
        if remark.outdated {
            head = head.child(quiet("Outdated", c));
        }
        if remark.resolved {
            head = head.child(quiet("Resolved", c));
        } else {
            head = head.child(fix(format!("forge-fix-{at}"), Ask::Remark(at), c));
        }
        let mut body = col().padding(12.).gap(12.);
        for note in remark.notes.iter().take(60) {
            body = body.child(
                col()
                    .gap(6.)
                    .child(self.byline(note))
                    .child(self.writing(&note.body)),
            );
        }
        card(c)
            .child(head)
            .child(body.child(self.answer_view(open, remark)))
    }

    fn answer_view(&self, open: &Open, remark: &Remark) -> El {
        let c = self.data.colors;
        let id = remark.id.clone();
        if open.answering.as_ref() == Some(&id) {
            let send = Input::Press(Press::Reply(id));
            return col()
                .gap(8.)
                .child(self.area(
                    Area {
                        key: "forge-short",
                        edit: &open.short,
                        hint: "Reply",
                        lines: 2,
                        held: |o| &mut o.short,
                    },
                    send.clone(),
                ))
                .child(
                    row()
                        .gap(6.)
                        .justify_end()
                        .child(outline("forge-unreply", "Cancel", c, Input::Answer(None)))
                        .child(
                            filled("forge-send-reply", "Reply", c, send)
                                .disabled(open.busy.is_some() || open.short.text.trim().is_empty()),
                        ),
                );
        }
        let mut tools = row().gap(4.).child(ghost(
            format!("forge-reply-{id}"),
            "Reply",
            c,
            Input::Answer(Some(id.clone())),
        ));
        if remark.can_resolve || remark.resolved {
            let words = if remark.resolved {
                "Unresolve"
            } else {
                "Resolve"
            };
            let press = Press::Resolve(id.clone(), !remark.resolved);
            tools = tools.child(
                ghost(format!("forge-resolve-{id}"), words, c, Input::Press(press))
                    .disabled(open.busy.is_some()),
            );
        }
        tools
    }

    pub(super) fn timeline_tab(&self, open: &Open, report: &Report) -> El {
        let c = self.data.colors;
        let mut events: Vec<(i64, El)> = report
            .notes
            .iter()
            .enumerate()
            .map(|(at, note)| (note.at, self.event(note, at, report)))
            .collect();
        for remark in &report.remarks {
            for note in remark.notes.iter().take(60) {
                events.push((note.at, self.spoken(remark, note)));
            }
        }
        events.extend(report.commits.iter().map(|x| (x.at, self.commit_line(x))));
        events.sort_by_key(|(at, _)| {
            if open.newest {
                at.saturating_neg()
            } else {
                *at
            }
        });
        let order = if open.newest {
            "Newest first"
        } else {
            "Oldest first"
        };
        let head = row()
            .h(34.)
            .center_y()
            .child(quiet(format!("{} events", events.len()), c))
            .child(el().grow(1.))
            .child(quiet(order, c))
            .child(square(
                "forge-timeline-order",
                "Change the order",
                &SORT,
                c,
                Input::Newest(!open.newest),
            ));
        let mut list = scroll("forge-timeline-tab")
            .px(16.)
            .pt(6.)
            .pb(72.)
            .gap(12.)
            .child(head);
        if events.is_empty() {
            list = list.child(quiet("Nothing has happened here yet.", c));
        }
        if report.partial {
            list = list.child(quiet("GitHub holds more than is shown here.", c));
        }
        list.children(events.into_iter().take(400).map(|(_, event)| event))
    }

    /// Approvals without words take one line, everything else its card.
    fn event(&self, note: &Note, at: usize, report: &Report) -> El {
        if note.body.trim().is_empty() {
            self.byline(note).px(4.)
        } else {
            self.note_card(note, at, report)
        }
    }

    fn spoken(&self, remark: &Remark, note: &Note) -> El {
        let c = self.data.colors;
        card(c)
            .padding(12.)
            .gap(6.)
            .child(self.byline(note))
            .child(
                text(remark.path.clone())
                    .font(MONO)
                    .color(c.muted)
                    .truncate(),
            )
            .child(self.writing(&note.body))
    }

    fn commit_line(&self, commit: &Commit) -> El {
        let c = self.data.colors;
        button(
            format!("forge-commit-{}", commit.short),
            commit.title.clone(),
            c,
            act(Input::Browse(commit.url.clone())),
        )
        .h(26.)
        .px(4.)
        .gap(7.)
        .child(draw(&COMMIT, 14., c.muted))
        .child(self.face(commit.author.as_ref(), 14.))
        .child(
            text(commit.title.clone())
                .font(LABEL)
                .color(c.text)
                .grow(1.)
                .shrink()
                .min_w(0.)
                .truncate(),
        )
        .child(text(commit.short.clone()).font(MONO).color(c.muted))
        .child(quiet(ago(commit.at), c))
    }
}
