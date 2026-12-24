//! The bell: a list of what happened while you looked elsewhere, over its
//! button in the sidebar. The store keeps it, see `omarchycode::notices`.
mod post;
#[cfg(test)]
mod tests;

use crate::{
    Action, Panel, Studio,
    controls::{CAPTION, Icon, LABEL, TITLE, named, small},
    picker::Choice,
    settings::Page,
};
pub use omarchycode::notices::Place;
use omarchycode::notices::{Kind, Notice};
use rune::{Align, El, ScrollSpec, Side, TextStyle, Tx, col, el, row, text};
use std::collections::{BTreeMap, BTreeSet};

const WIDTH: f32 = 372.;
const HEIGHT: f32 = 480.;
const COUNT: TextStyle = TextStyle::new(9., 700.);

#[derive(Default)]
pub struct State {
    open: bool,
    /// The menu with the pages that are not needed every day.
    pub more: bool,
    /// The thread whose notices were last marked read.
    seen: Option<i64>,
    /// Once-only events already handed to the store from this window.
    posted: BTreeSet<String>,
    /// The latest model lists by where they came from and the account.
    lists: BTreeMap<(&'static str, String), Vec<Choice>>,
}

#[derive(Clone)]
pub enum Input {
    Toggle,
    Open(i64),
    ReadAll,
    Clear,
    Reports,
}

fn icon(kind: Kind) -> Icon {
    match kind {
        Kind::Finished => Icon::Check,
        Kind::Failed => Icon::X,
        Kind::Approval => Icon::Ask,
        Kind::Model => Icon::Star,
        Kind::Reset => Icon::Ticket,
        Kind::Limit => Icon::Usage,
        Kind::Switch => Icon::Swap,
        Kind::Update => Icon::Download,
        Kind::Crash => Icon::Alert,
        Kind::Github => Icon::Pull,
        Kind::Password | Kind::Exposed => Icon::Key,
        Kind::Info => Icon::Info,
    }
}

/// "now", "8m", "5h" or "3d" since a moment.
fn since(at: i64, now: i64) -> String {
    let secs = now.saturating_sub(at).max(0);
    match secs {
        0..60 => "now".into(),
        60..3_600 => format!("{}m", secs / 60),
        3_600..86_400 => format!("{}h", secs / 3_600),
        _ => format!("{}d", secs / 86_400),
    }
}

impl Studio {
    pub fn notice_input(&mut self, input: &Input, tx: &mut Tx) {
        let newest = self.data.notices.first().map_or(0, |n| n.id);
        match *input {
            Input::Toggle => {
                let open = !self.notices.open;
                self.close_menus();
                self.notices.open = open;
            }
            Input::ReadAll => self.keep(move |s| s.read_notices(None, newest)),
            Input::Clear => self.keep(move |s| s.clear_notices(None, newest)),
            Input::Open(id) => {
                let Some(notice) = self.data.notices.iter().find(|n| n.id == id).cloned() else {
                    return;
                };
                self.keep(move |s| s.read_notices(Some(id), 0));
                self.open_place(&notice.target, tx);
            }
            Input::Reports => self.show(Panel::Inbox, tx),
        }
    }

    fn open_place(&mut self, place: &Place, tx: &mut Tx) {
        if *place != Place::Nowhere {
            self.close_menus();
        }
        match place {
            Place::Nowhere => (),
            Place::Thread(id) => self.pending.open = Some(*id),
            Place::Usage => self.open_limits(tx),
            Place::Models => self.act(Action::Page(Panel::Models), tx),
            Place::Updates => {
                self.show(Panel::Settings, tx);
                self.set_section(Page::About);
            }
            Place::Passwords => {
                self.show(Panel::Settings, tx);
                self.set_section(Page::Passwords);
            }
            Place::Storage => self.act(Action::Page(Panel::Storage), tx),
            Place::Report(id) => {
                self.inbox.launch = Some(*id);
                self.show(Panel::Inbox, tx);
            }
            Place::Link(url) => {
                if tx.open_url_redacted(url).is_err() {
                    self.note = Some("Could not open the link in your browser.".into());
                }
            }
        }
    }

    /// Closes the popups over the sidebar's buttons. True when one was open.
    pub fn close_menus(&mut self) -> bool {
        std::mem::take(&mut self.notices.open)
            | std::mem::take(&mut self.accounts.limits.open)
            | std::mem::take(&mut self.notices.more)
            | std::mem::take(&mut self.top.details)
            | std::mem::take(&mut self.top.menu).is_some()
            | std::mem::take(&mut self.devices.computers.menu)
            | self.close_models()
            | self.close_places()
    }

    pub fn window_focused(&mut self, focused: bool, _: &mut Tx) {
        self.effects.away = !focused;
        self.notices.seen = None;
    }

    fn unread(&self) -> usize {
        self.data.notices.iter().filter(|n| n.unread).count()
    }

    /// The sidebar's bell with how many notices are unread.
    pub fn bell(&self) -> El {
        let c = self.data.colors;
        let unread = self.unread();
        let bell = small(
            "inbox",
            "Notifications",
            Icon::Bell,
            c,
            Action::Notice(Input::Toggle),
        );
        if unread == 0 {
            return bell;
        }
        let count = if unread > 9 {
            "9+".into()
        } else {
            unread.to_string()
        };
        bell.label(format!("Notifications, {unread} unread")).child(
            row()
                .key("inbox-unread")
                .absolute_frac(0.5, 0.02)
                .min_w(14.)
                .h(14.)
                .px(3.)
                .radius(7.)
                .center()
                .fill(c.accent)
                .child(text(count).font(COUNT).color(c.ink())),
        )
    }

    pub fn notice_popup(&self) -> Option<El> {
        if !self.notices.open || self.panel.is_some_and(|p| self.popup(p)) {
            return None;
        }
        let c = self.data.colors;
        let now = crate::limits::now();
        let mut list = col()
            .key("notice-list")
            .w_full()
            .min_h(0.)
            .shrink()
            .scroll(ScrollSpec::default())
            .px(6.)
            .pb(6.)
            .gap(1.);
        for notice in self.data.notices.iter().take(200) {
            list = list.child(self.notice_row(notice, now));
        }
        if self.data.notices.is_empty() {
            list = list.child(
                col()
                    .h(96.)
                    .center()
                    .child(text("No notifications.").font(LABEL).color(c.muted)),
            );
        }
        Some(
            self.attach(
                c.popover(col().key("notice-popup").w(WIDTH).max_h(HEIGHT))
                    .role("dialog")
                    .label("Notifications")
                    .modal_tx(true, |s: &mut Self, _| s.notices.open = false)
                    .child(self.notice_head())
                    .child(list)
                    .child(el().h(1.).w_full().fill(c.line.alpha(0.6)))
                    .child(
                        row().h(42.).px(6.).center_y().child(
                            named(
                                "notice-reports",
                                "Crash reports",
                                Icon::Alert,
                                c,
                                Action::Notice(Input::Reports),
                            )
                            .h(28.),
                        ),
                    ),
                "inbox",
                (Side::Top, Align::Center, 6.),
            ),
        )
    }

    fn notice_head(&self) -> El {
        let c = self.data.colors;
        row()
            .h(44.)
            .pl(14.)
            .pr(8.)
            .gap(2.)
            .center_y()
            .child(text("Notifications").font(TITLE).color(c.text))
            .child(el().grow(1.))
            .child(
                small(
                    "notice-read",
                    "Mark all as read",
                    Icon::Check,
                    c,
                    Action::Notice(Input::ReadAll),
                )
                .disabled(self.unread() == 0),
            )
            .child(
                small(
                    "notice-clear",
                    "Clear all",
                    Icon::Trash,
                    c,
                    Action::Notice(Input::Clear),
                )
                .disabled(self.data.notices.is_empty()),
            )
    }

    fn notice_row(&self, notice: &Notice, now: i64) -> El {
        let c = self.data.colors;
        let bad = matches!(notice.kind, Kind::Failed | Kind::Crash | Kind::Exposed);
        let tone = if bad { c.error } else { c.muted };
        let mut words = col().grow(1.).shrink().min_w(0.).gap(1.).child(
            text(notice.title.clone())
                .font(if notice.unread { TITLE } else { LABEL })
                .color(if notice.unread { c.text } else { c.muted })
                .truncate(),
        );
        if !notice.body.is_empty() {
            words = words.child(
                text(notice.body.clone())
                    .font(CAPTION)
                    .color(c.muted)
                    .max_lines(2)
                    .wrap(),
            );
        }
        let dot = if notice.unread {
            c.signal
        } else {
            c.signal.alpha(0.)
        };
        let id = notice.id;
        row()
            .key(format!("notice-{id}"))
            .role("button")
            .label(notice.title.clone())
            .focusable(true)
            .w_full()
            .min_h(38.)
            .center_y()
            .py(7.)
            .px(8.)
            .gap(10.)
            .radius(c.round(8.))
            .hover(c.text.alpha(0.06))
            .press(c.text.alpha(0.1))
            .on_press(move |s: &mut Self, tx: &mut Tx| {
                s.act(Action::Notice(Input::Open(id)), tx);
            })
            .child(icon(notice.kind).draw(15., tone))
            .child(words)
            .child(
                text(since(notice.created, now))
                    .font(CAPTION)
                    .color(c.muted),
            )
            .child(el().w(6.).h(6.).radius(3.).fill(dot))
    }
}
