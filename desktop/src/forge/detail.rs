//! The panel of one pull request: where it is, what it needs, its three tabs.
use super::{
    Input, Menu, Open, Part, Press, Tab, act,
    marks::{FILES, LOCK, OUTSIDE, Tone, check, draw, phase},
    menus::branch,
    parts::{MONO, STRONG, ago, blank, changed, danger, filled, outline, quiet, segments},
    press::approved,
};
use crate::{
    Studio,
    controls::{BODY, Icon, button, small},
    frame::Frame,
    theme::Colors,
};
use omarchycode::github::{
    Method,
    forge::{Ask, CheckState, Item, Kind, Phase, Report, Rollup, Trouble},
};
use rune::{El, TextStyle, col, el, row, text, text_input};

fn merge_word(method: Method) -> &'static str {
    match method {
        Method::Merge => "Merge",
        Method::Squash => "Squash and merge",
        Method::Rebase => "Rebase and merge",
    }
}

/// `label` until it is pressed, then `sure`. A second press does it.
fn asked(key: &str, (label, sure): (&str, &str), press: Press, open: &Open, c: Colors) -> El {
    let waiting = open.confirm.as_ref() == Some(&press);
    let working = open.busy.as_ref() == Some(&press);
    let input = Input::Press(press);
    let shown = if working {
        "Working…"
    } else if waiting {
        sure
    } else {
        label
    };
    filled(key, shown, c, input).disabled(open.busy.is_some())
}

impl Studio {
    pub(super) fn item_view(&self, open: &Open, kind: Kind, frame: Frame) -> El {
        let c = self.data.colors;
        let held = if open.report.is_some() {
            "read"
        } else {
            "waiting"
        };
        let mut panel = col()
            .key(format!("forge-{held}"))
            .grow(1.)
            .w_full()
            .min_h(0.);
        let Some(report) = &open.report else {
            panel = panel.child(bare_header(open, frame, c));
            return match &open.error {
                Some(error) => panel.child(self.item_trouble(error, kind)),
                None => panel.child(blank("Loading…", "", None, c)),
            };
        };
        if kind == Kind::Issue {
            return panel.child(self.issue_view(open, report, frame));
        }
        panel = panel
            .child(self.pull_bar(open, report, frame).key("forge-bar"))
            .child(self.pull_heading(open, report).key("forge-heading"))
            .children(self.notices(open))
            .child(self.tabs(open, report).key("forge-tabs"))
            .child(el().key("forge-rule").h(1.).fill(c.text.alpha(0.08)));
        let body = match open.tab {
            Tab::Summary => self.summary_tab(open, report),
            Tab::Timeline => self.timeline_tab(open, report),
            Tab::Code => self.code_tab(open, report),
        };
        panel.child(body).child(self.composer_button(open, report))
    }

    fn item_trouble(&self, error: &Trouble, kind: Kind) -> El {
        let c = self.data.colors;
        let mut tools = row().gap(8.);
        if error.needs_sign_in() {
            tools = tools.child(filled(
                "forge-item-sign-in",
                "Open settings",
                c,
                Input::SignIn,
            ));
        }
        let title = match kind {
            Kind::Pull => "Could not load this pull request",
            Kind::Issue => "Could not load this issue",
        };
        let tools = tools.child(outline("forge-item-retry", "Retry", c, Input::Reload));
        blank(title, &error.to_string(), Some(tools), c)
    }

    fn pull_bar(&self, open: &Open, report: &Report, frame: Frame) -> El {
        let c = self.data.colors;
        let mut bar = crumbs(&report.item, frame, c).child(el().grow(1.));
        bar = bar
            .children(approve(open, report, c))
            .children(primary(open, report, c));
        if report.item.phase != Phase::Merged {
            bar = bar.child(
                button(
                    "forge-checkout",
                    "Check out",
                    c,
                    act(Input::Menu(Menu::Checkout)),
                )
                .w(28.)
                .h(24.)
                .px(0.)
                .center()
                .help("Check out")
                .child(Icon::Branch.draw(14., c.muted)),
            );
        }
        bar.child(small(
            "forge-more-actions",
            "More actions",
            Icon::More,
            c,
            act(Input::Menu(Menu::More)),
        ))
        .child(small(
            "forge-close-item",
            "Close panel",
            Icon::X,
            c,
            act(Input::Close),
        ))
    }

    fn pull_heading(&self, open: &Open, report: &Report) -> El {
        let c = self.data.colors;
        let item = &report.item;
        let who = item.author.as_ref().map_or("ghost", |a| a.login.as_str());
        let time = report.merged.map_or_else(
            || format!("updated {}", ago(item.updated)),
            |at| format!("merged {}", ago(at)),
        );
        let files = if item.files == 1 { "file" } else { "files" };
        col()
            .px(16.)
            .pb(12.)
            .gap(9.)
            .child(self.title_view(open, report))
            .child(
                row()
                    .gap(6.)
                    .center_y()
                    .child(self.face(item.author.as_ref(), 16.))
                    .child(text(who.to_owned()).font(STRONG).color(c.text))
                    .child(quiet(format!("· {time}"), c)),
            )
            .child(
                row()
                    .gap(6.)
                    .center_y()
                    .child(branch(&item.base, c))
                    .child(Icon::Back.draw(12., c.muted))
                    .child(branch(&item.head, c))
                    .child(el().grow(1.))
                    .child(draw(&FILES, 13., c.muted))
                    .child(quiet(format!("{} {files}", item.files), c))
                    .child(changed(item.added, item.removed, c)),
            )
    }

    /// The title, or its field while it is rewritten.
    pub(super) fn title_view(&self, open: &Open, report: &Report) -> El {
        const FONT: TextStyle = TextStyle::new(16., 600.).lh(22.);
        let c = self.data.colors;
        if open.editing == Some(Part::Title) {
            let field = text_input(&open.edit, FONT)
                .key("forge-edit")
                .label("Title")
                .single_line()
                .color(c.text)
                .grow(1.)
                .shrink()
                .min_w(0.)
                .on_edit_opt(|s: &mut Self| s.desk_mut().open.as_mut().map(|o| &mut o.edit))
                .on_submit(|s: &mut Self, tx| s.act(act(Input::Press(Press::Save)), tx));
            let frame = row()
                .grow(1.)
                .shrink()
                .min_w(0.)
                .h(32.)
                .px(9.)
                .center_y()
                .radius(c.round(8.))
                .border(1., c.edge)
                .child(field);
            return row()
                .gap(6.)
                .center_y()
                .child(frame)
                .child(filled(
                    "forge-save-title",
                    "Save",
                    c,
                    Input::Press(Press::Save),
                ))
                .child(outline("forge-keep-title", "Cancel", c, Input::Edit(None)));
        }
        let mut line = row().hover_group().gap(6.).child(
            text(report.item.title.clone())
                .font(FONT)
                .color(c.text)
                .grow(1.)
                .shrink()
                .min_w(0.)
                .wrap()
                .selectable(true),
        );
        if report.access.edit {
            line = line.child(
                small(
                    "forge-edit-title",
                    "Edit title",
                    Icon::Edit,
                    c,
                    act(Input::Edit(Some(Part::Title))),
                )
                .h(22.)
                .group_opacity(0.35, 1.),
            );
        }
        line
    }

    /// A refused action or a failed refresh, over what is still shown.
    pub(super) fn notices(&self, open: &Open) -> Option<El> {
        let c = self.data.colors;
        let words = open.refused.clone().or_else(|| {
            open.error
                .as_ref()
                .map(|e| format!("Could not refresh. {e}"))
        })?;
        Some(
            text(words)
                .key("forge-notice")
                .font(BODY)
                .color(c.error)
                .wrap()
                .mx(16.)
                .mb(10.)
                .padding(9.)
                .radius(c.round(8.))
                .fill(c.error.alpha(0.08)),
        )
    }

    fn tabs(&self, open: &Open, report: &Report) -> El {
        let c = self.data.colors;
        let tab = |label, tab| (label, open.tab == tab, Input::Tab(tab));
        let state = overall(report);
        let mut bar = row().h(42.).px(16.).gap(8.).center_y().child(segments(
            "forge-tab",
            &[
                tab("Summary", Tab::Summary),
                tab("Timeline", Tab::Timeline),
                tab("Code", Tab::Code),
            ],
            c,
        ));
        bar = bar.child(el().grow(1.));
        if let Some(state) = state {
            let (mark, tone) = check(state);
            bar = bar.child(draw(mark, 13., tone.color(c)));
        }
        bar.child(quiet(report.checks_line(), c).shrink().min_w(0.).truncate())
    }
}

fn overall(report: &Report) -> Option<CheckState> {
    [
        CheckState::Failed,
        CheckState::Running,
        CheckState::Action,
        CheckState::Passed,
    ]
    .into_iter()
    .find(|state| report.checks.iter().any(|c| c.state == *state))
}

fn bare_header(open: &Open, frame: Frame, c: Colors) -> El {
    frame
        .band(row())
        .h(46.)
        .pl(16.)
        .pr(12. + frame.trailing)
        .gap(6.)
        .center_y()
        .child(text(open.repo.clone()).font(STRONG).color(c.muted))
        .child(text(format!("#{}", open.number)).font(MONO).color(c.muted))
        .child(el().grow(1.))
        .child(small(
            "forge-close-item",
            "Close panel",
            Icon::X,
            c,
            act(Input::Close),
        ))
}

/// The repository and number, which opens the page on GitHub.
pub fn crumbs(item: &Item, frame: Frame, c: Colors) -> El {
    let (mark, tone) = phase(item.kind, item.phase);
    let hue = tone.color(c);
    let mut bar = frame
        .band(row())
        .h(46.)
        .pl(16.)
        .pr(12. + frame.trailing)
        .gap(5.)
        .center_y()
        .child(draw(mark, 14., hue))
        .child(
            text(item.repo.clone())
                .font(STRONG)
                .color(c.muted)
                .min_w(0.)
                .shrink_by(8.)
                .truncate()
                .help(item.repo.clone()),
        )
        .child(
            button(
                "forge-number",
                format!("Open #{} on GitHub", item.number),
                c,
                act(Input::Browse(item.url.clone())),
            )
            .h(24.)
            .px(4.)
            .gap(3.)
            .help("Open on GitHub")
            .child(text(format!("#{}", item.number)).font(STRONG).color(hue))
            .child(draw(&OUTSIDE, 10., hue)),
        );
    if item.private {
        bar = bar.child(draw(&LOCK, 12., c.muted).help("Private"));
    }
    bar
}

fn approve(open: &Open, report: &Report, c: Colors) -> Option<El> {
    if !report.open() || report.access.author || report.draft() {
        return None;
    }
    if approved(report) {
        return Some(badge("You approved", Tone::Good, c));
    }
    let press = Press::Approve;
    let label = match (&open.busy, &open.confirm) {
        (Some(Press::Approve), _) => "Working…",
        (_, Some(Press::Approve)) => "Confirm approve?",
        _ => "Approve",
    };
    Some(outline("forge-approve", label, c, Input::Press(press)).disabled(open.busy.is_some()))
}

fn badge(words: &str, tone: Tone, c: Colors) -> El {
    let hue = tone.color(c);
    row()
        .h(22.)
        .px(8.)
        .center_y()
        .radius(c.round(7.))
        .fill(hue.alpha(0.13))
        .child(text(words.to_owned()).font(STRONG).color(hue))
}

/// The next step of this pull request, in T3 Code's order.
fn primary(open: &Open, report: &Report, c: Colors) -> Option<El> {
    let item = &report.item;
    match item.phase {
        Phase::Merged => return Some(badge("Merged", Tone::Merged, c)),
        Phase::Closed | Phase::Completed | Phase::Dropped => {
            return Some(badge("Closed", Tone::Bad, c));
        }
        _ => (),
    }
    if item.conflicting {
        return Some(outline(
            "forge-conflicts",
            "Resolve conflicts",
            c,
            Input::Start(Ask::Conflicts),
        ));
    }
    if report.draft() {
        return (report.access.author || report.access.merge).then(|| {
            asked(
                "forge-ready",
                ("Ready for review", ""),
                Press::Ready,
                open,
                c,
            )
        });
    }
    if report.armed.is_some() {
        return Some(badge("Auto-merge on", Tone::Good, c));
    }
    let method = open.chosen_method()?;
    let waiting = matches!(item.checks, Some(Rollup::Pending | Rollup::Failing));
    if waiting && report.access.arm {
        return Some(asked(
            "forge-arm",
            ("Auto-merge", "Confirm auto-merge?"),
            Press::Arm,
            open,
            c,
        ));
    }
    report.access.merge.then(|| {
        asked(
            "forge-merge",
            (merge_word(method), "Confirm merge?"),
            Press::Merge,
            open,
            c,
        )
        .help(super::menus::method_name(method))
    })
}

/// Confirm and keep buttons for something that asks first.
pub fn sure(key: &str, words: &str, press: Press, open: &Open, c: Colors) -> El {
    if open.confirm.as_ref() == Some(&press) {
        danger(key, "Confirm close?", c, Input::Press(press))
    } else {
        outline(key, words, c, Input::Press(press))
    }
    .disabled(open.busy.is_some())
}
