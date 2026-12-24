//! The panel of one issue.
use super::{
    Input, Menu, Open, Press, act,
    detail::crumbs,
    marks::{draw, phase},
    parts::{Area, STRONG, ago, filled, outline, quiet},
    summary::{meta, section},
};
use crate::{
    Studio,
    controls::{Icon, LABEL, button, scroll, small},
    frame::Frame,
};
use omarchycode::github::forge::{Item, Report};
use rune::{El, col, el, row, text};

impl Studio {
    pub(super) fn issue_view(&self, open: &Open, report: &Report, frame: Frame) -> El {
        let c = self.data.colors;
        let head = col()
            .px(16.)
            .pb(4.)
            .gap(8.)
            .child(self.title_view(open, report))
            .child(self.issue_byline(report));
        let mut body = scroll("forge-issue-body")
            .px(16.)
            .pb(20.)
            .child(self.body_section(open, report))
            .child(el().h(12.))
            .child(self.labels_view(report))
            .child(self.assignees_view(report));
        if !report.linked.is_empty() {
            body = body.child(section("Linked pull requests", None, c));
            for item in report.linked.iter().take(20) {
                body = body.child(self.linked_pull(item));
            }
        }
        let shown = report
            .notes
            .iter()
            .filter(|n| !n.body.trim().is_empty())
            .count();
        let title = if shown > 0 {
            format!("Activity ({shown})")
        } else {
            "Activity".to_owned()
        };
        let mut talk = col().gap(12.).child(section(title, None, c));
        if shown == 0 {
            talk = talk.child(quiet("Nothing has happened here yet.", c));
        }
        if report.partial {
            talk = talk.child(quiet("GitHub holds more than is shown here.", c));
        }
        for (at, note) in report.notes.iter().enumerate().take(300) {
            if !note.body.trim().is_empty() {
                talk = talk.child(self.note_card(note, at, report));
            }
        }
        col()
            .grow(1.)
            .w_full()
            .min_h(0.)
            .child(self.issue_bar(open, report, frame))
            .child(head)
            .children(self.notices(open))
            .child(body.child(talk))
            .child(self.issue_composer(open))
    }

    fn issue_bar(&self, open: &Open, report: &Report, frame: Frame) -> El {
        let c = self.data.colors;
        let item = &report.item;
        let (mark, tone) = phase(item.kind, item.phase);
        let changes = if report.open() {
            report.access.close
        } else {
            report.access.reopen
        };
        let mut state = button(
            "forge-state",
            format!("Issue state, {}", item.phase.label()),
            c,
            act(Input::Menu(Menu::State)),
        )
        .h(24.)
        .px(8.)
        .gap(5.)
        .disabled(!changes || open.busy.is_some())
        .child(draw(mark, 13., tone.color(c)))
        .child(text(item.phase.label()).font(STRONG).color(c.text));
        if changes {
            state = state
                .border(1., c.edge)
                .child(Icon::Down.draw(11., c.muted));
        }
        let bar = crumbs(item, frame, c)
            .child(el().grow(1.))
            .child(state)
            .child(
                outline("forge-work", "Start thread", c, Input::StartIssue)
                    .help("Start a thread from this issue"),
            );
        bar.children(self.link_button(item))
            .child(
                small(
                    "forge-refresh-issue",
                    "Refresh issue",
                    Icon::Refresh,
                    c,
                    act(Input::Reload),
                )
                .disabled(open.loading),
            )
            .child(small(
                "forge-close-item",
                "Close panel",
                Icon::X,
                c,
                act(Input::Close),
            ))
    }

    /// Links the issue to the open thread, or takes the link back.
    fn link_button(&self, item: &Item) -> Option<El> {
        self.active.target.thread?;
        let c = self.data.colors;
        let linked = self.linked(&item.url);
        let words = if linked {
            "Unlink from this thread"
        } else {
            "Link to this thread"
        };
        let link = small(
            "forge-link",
            words,
            Icon::Link,
            c,
            act(Input::Link(!linked)),
        );
        Some(if linked {
            link.fill(c.text.alpha(0.1))
        } else {
            link
        })
    }

    fn issue_byline(&self, report: &Report) -> El {
        let c = self.data.colors;
        let item = &report.item;
        let who = item.author.as_ref().map_or("ghost", |a| a.login.as_str());
        let mut words = format!("· opened {}", ago(item.created));
        if let Some(at) = report.closed {
            words.push_str(" · closed ");
            words.push_str(&ago(at));
        }
        row()
            .gap(6.)
            .center_y()
            .child(self.face(item.author.as_ref(), 16.))
            .child(text(who.to_owned()).font(STRONG).color(c.text))
            .child(quiet(words, c).shrink().min_w(0.).truncate())
    }

    fn assignees_view(&self, report: &Report) -> El {
        let c = self.data.colors;
        let mut people = row().wrap().gap(10.).min_h(24.).center_y();
        if report.item.assignees.is_empty() {
            people = people.child(quiet("None", c));
        }
        for person in report.item.assignees.iter().take(20) {
            people = people.child(
                row()
                    .gap(5.)
                    .center_y()
                    .child(self.face(Some(person), 16.))
                    .child(quiet(person.login.clone(), c).color(c.text)),
            );
        }
        meta(&super::marks::APPROVED, "Assignees", people, c)
    }

    fn linked_pull(&self, item: &Item) -> El {
        let c = self.data.colors;
        let (mark, tone) = phase(item.kind, item.phase);
        button(
            format!("forge-linked-{}-{}", item.repo, item.number),
            item.title.clone(),
            c,
            act(Input::Open(item.kind, item.repo.clone(), item.number)),
        )
        .h(32.)
        .px(4.)
        .child(draw(mark, 14., tone.color(c)))
        .child(
            text(item.title.clone())
                .font(LABEL)
                .color(c.text)
                .grow(1.)
                .shrink()
                .min_w(0.)
                .truncate(),
        )
        .child(quiet(
            format!("#{} · {}", item.number, item.phase.label()),
            c,
        ))
    }

    fn issue_composer(&self, open: &Open) -> El {
        let c = self.data.colors;
        let send = Input::Press(Press::Comment);
        let words = if open.busy == Some(Press::Comment) {
            "Posting…"
        } else {
            "Comment"
        };
        col()
            .px(16.)
            .pt(10.)
            .pb(14.)
            .gap(8.)
            .child(self.area(
                Area {
                    key: "forge-comment",
                    edit: &open.comment,
                    hint: "Leave a comment",
                    lines: 2,
                    held: |o| &mut o.comment,
                },
                send.clone(),
            ))
            .child(
                row()
                    .gap(8.)
                    .center_y()
                    .child(el().grow(1.))
                    .child(quiet("Ctrl Enter", c))
                    .child(
                        filled("forge-send-comment", words, c, send)
                            .disabled(open.comment.text.trim().is_empty() || open.busy.is_some()),
                    ),
            )
    }
}
