use crate::{
    Action as App, Panel, Studio,
    controls::{BODY, LABEL, TITLE, button, primary, scroll},
    inbox::{self, Response},
};
use omarchycode::upstream::Review;
use rune::{El, Tx, col, row, text};

#[derive(Default)]
pub struct Browser {
    items: Vec<Review>,
    selected: Option<i64>,
}
impl Browser {
    pub fn set(&mut self, items: Vec<Review>) {
        self.selected = None;
        self.items = items;
    }
    fn current(&self) -> Option<&Review> {
        let id = self.selected?;
        self.items.iter().find(|i| i.id == id)
    }
}

#[derive(Clone, Copy)]
pub enum Action {
    Page(Option<i64>),
    Select(Option<i64>),
    Decide(i64, bool),
    Copy,
}

fn app(a: Action) -> App {
    App::Inbox(inbox::Action::Review(a))
}

impl Studio {
    pub fn load_reviews(&mut self, before: Option<i64>) {
        self.inbox_task(move |store| store.upstream(before).map(Response::Reviews));
    }

    pub fn review_action(&mut self, a: Action, tx: &mut Tx) {
        if self.panel != Some(Panel::Upstream) {
            return;
        }
        match a {
            Action::Page(before) => self.load_reviews(before),
            Action::Select(id) => self.upstream.selected = id,
            Action::Copy => {
                if let Some(item) = self.upstream.current() {
                    tx.copy(item.url());
                    self.note = Some("Commit link copied".into());
                }
            }
            Action::Decide(id, approve) => {
                let Some(item) = self
                    .upstream
                    .current()
                    .filter(|r| r.id == id && r.state == "ready")
                else {
                    return;
                };
                let sha = item.sha.clone();
                self.inbox_task(move |store| {
                    store.decide_port(id, &sha, approve)?;
                    store.upstream(None).map(Response::Reviews)
                });
            }
        }
    }

    fn review_button(&self, key: &str, title: &str, a: Action) -> El {
        let c = self.data.colors;
        button(key, title, c, app(a)).child(text(title).font(LABEL).color(c.text))
    }

    pub fn upstream_view(&self) -> El {
        let c = self.data.colors;
        if self.pending.write {
            return text("Loading…").font(BODY).color(c.muted);
        }
        if let Some(item) = self.upstream.current() {
            return self.commit_review(item);
        }
        let mut list = scroll("upstream-list").gap(10.).child(
            row()
                .center_y()
                .child(text("T3 Code  ·  Herdr").font(TITLE).grow(1.).color(c.text))
                .child(self.review_button("reviews-refresh", "Latest", Action::Page(None))),
        );
        if self.upstream.items.is_empty() {
            return list.child(
                text("No reviews on this device. Run boocode upstream watch on your review host.")
                    .font(BODY)
                    .color(c.muted)
                    .wrap(),
            );
        }
        for item in &self.upstream.items {
            list = list.child(self.review_row(item));
        }
        if self.upstream.items.len() == 40
            && let Some(last) = self.upstream.items.last()
        {
            list = list.child(self.review_button(
                "reviews-more",
                "Older reviews",
                Action::Page(Some(last.id)),
            ));
        }
        list
    }

    fn review_row(&self, item: &Review) -> El {
        let c = self.data.colors;
        let label = if item.state == "ready" {
            item.analysis
                .as_ref()
                .map_or("ready", |a| a.recommendation.as_str())
        } else {
            &item.state
        };
        let detail = format!(
            "{} · {} · {}",
            item.repo,
            item.sha.get(..9).unwrap_or_default(),
            label
        );
        button(
            format!("upstream-{}", item.id),
            &item.title,
            c,
            app(Action::Select(Some(item.id))),
        )
        .h(66.)
        .w_full()
        .child(
            col()
                .gap(5.)
                .grow(1.)
                .min_w(0.)
                .child(
                    text(item.title.clone())
                        .font(TITLE)
                        .color(c.text)
                        .truncate(),
                )
                .child(text(detail).font(LABEL).color(c.muted).truncate()),
        )
    }

    fn commit_review(&self, item: &Review) -> El {
        let c = self.data.colors;
        let mut body = scroll(format!("decision-{}", item.id))
            .gap(14.)
            .child(
                row()
                    .gap(8.)
                    .child(self.review_button("reviews-back", "All reviews", Action::Select(None)))
                    .child(self.review_button("reviews-copy", "Copy link", Action::Copy)),
            )
            .child(
                text(item.title.clone())
                    .font(TITLE)
                    .color(c.text)
                    .wrap_anywhere(),
            )
            .child(
                text(item.url())
                    .font(LABEL)
                    .color(c.muted)
                    .wrap_anywhere()
                    .selectable(true),
            );
        if let Some(a) = &item.analysis {
            let model = item.model.as_deref().unwrap_or_default();
            body = body.child(
                text(format!("Recommendation · {}  /  {model}", a.recommendation))
                    .font(TITLE)
                    .color(c.signal)
                    .wrap(),
            );
            for (label, message) in [
                ("What changed", &a.change),
                ("Why", &a.rationale),
                ("Risks", &a.risks),
                ("Port plan", &a.plan),
                ("Tests", &a.tests),
            ] {
                body = body.child(
                    col()
                        .gap(4.)
                        .child(text(label).font(LABEL).color(c.muted))
                        .child(
                            text(message.clone())
                                .font(BODY)
                                .color(c.text)
                                .wrap_anywhere()
                                .selectable(true),
                        ),
                );
            }
            body=body.child(text("Assessment uses a sample of up to 12 files and 1,800 patch characters per file.").font(LABEL).color(c.muted).wrap());
        }
        self.review_decision(item, body)
    }

    fn review_decision(&self, item: &Review, body: El) -> El {
        let c = self.data.colors;
        if item.state == "ready" {
            let consent = "Authorize one agent to implement this change in an isolated copy, run local CI and push to ParkerrDev/pBrainCode on master.";
            let choices = row()
                .gap(10.)
                .justify_end()
                .flex_wrap()
                .child(self.review_button("review-skip", "Decline", Action::Decide(item.id, false)))
                .child(primary(
                    "review-port",
                    "Approve port and push",
                    c,
                    app(Action::Decide(item.id, true)),
                ));
            return crate::panels::with_footer(
                body,
                col()
                    .gap(10.)
                    .child(text(consent).font(LABEL).color(c.text).wrap())
                    .child(choices),
            );
        }
        body.child(
            text(format!(
                "{} · {} {}",
                item.id,
                item.state,
                item.detail.as_deref().unwrap_or_default()
            ))
            .font(BODY)
            .color(c.muted)
            .wrap_anywhere()
            .selectable(true),
        )
    }
}
