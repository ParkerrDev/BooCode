//! The update pill of the sidebar, its release notes, and Settings' version row.
use super::{Input, Stage, State, Step};
use crate::{
    Action, Studio,
    controls::{BODY, CAPTION, Icon, LABEL, TITLE, button, named, primary},
    settings::rows::{Line, outline},
    theme::Colors,
};
use rune::{Align, El, Shape, Side, Tx, canvas, col, el, row, text};
use std::time::{Duration, Instant};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

const LINGER: Duration = Duration::from_millis(180);

/// Whether the pointer is over the pill or its card. Leaving waits a moment,
/// so the pointer can cross from one to the other.
#[derive(Default)]
pub struct Hover {
    shown: bool,
    until: Option<Instant>,
}

impl Hover {
    fn over(&mut self, inside: bool, tx: &mut Tx) {
        if inside {
            self.shown = true;
            self.until = None;
        } else {
            self.until = Instant::now().checked_add(LINGER);
            tx.wake_after(LINGER);
        }
    }

    pub fn pin(&mut self) {
        self.shown = true;
    }

    pub fn expire(&mut self, tx: &mut Tx) -> bool {
        let Some(until) = self.until else {
            return false;
        };
        let wait = until.saturating_duration_since(Instant::now());
        if !wait.is_zero() {
            tx.wake_after(wait);
            return false;
        }
        *self = Self::default();
        true
    }
}

/// How long ago a release came out, in days.
fn age(published: &str, now: OffsetDateTime) -> Option<String> {
    let then = OffsetDateTime::parse(published, &Rfc3339).ok()?;
    let days = now
        .unix_timestamp()
        .saturating_sub(then.unix_timestamp())
        .div_euclid(86_400);
    Some(match days {
        ..0 => return None,
        0 => "Released today".into(),
        1 => "Released yesterday".into(),
        _ => format!("Released {days} days ago"),
    })
}

/// A 14 point ring that fills clockwise from the top.
fn ring(part: f32, c: Colors) -> El {
    let arc = |to: f32| {
        (0..=48u8)
            .map(|i| {
                let turn = f32::from(i) / 48. * to * std::f32::consts::TAU;
                [
                    14f32.mul_add(turn.sin(), 16.),
                    (-14f32).mul_add(turn.cos(), 16.),
                ]
            })
            .collect::<Vec<_>>()
    };
    let mut shape = Shape::new().stroke(arc(1.), 1.5, c.text.alpha(0.22));
    if part > 0. {
        shape = shape.stroke(arc(part.min(1.)), 1.5, c.accent);
    }
    canvas(shape).w(32.).h(32.)
}

impl State {
    /// What the pill says, as T3 Code words it.
    fn tip(&self) -> String {
        let v = self.version();
        match &self.stage {
            Stage::Idle => "Check for updates".into(),
            Stage::Current => {
                format!("BooCode {} is up to date", env!("CARGO_PKG_VERSION"))
            }
            Stage::Building => "Building the new version. This takes a few minutes…".into(),
            Stage::Available if self.local() => "A newer build is ready to install".into(),
            Stage::Failed(Step::Build, _) => {
                "The build failed. This version still runs. Click to retry.".into()
            }
            Stage::Checking => "Checking for updates…".into(),
            Stage::Available => format!("Update {v} ready to download"),
            Stage::Downloading => match self.percent() {
                Some(100) => "Verifying update…".into(),
                Some(n) => format!("Downloading update ({n}%)"),
                None => "Downloading update…".into(),
            },
            Stage::Downloaded => {
                format!("Update {v} downloaded. Click to restart and install.")
            }
            Stage::Installing => format!("Installing update {v}…"),
            Stage::Installed => "New version installed. Click to restart.".into(),
            Stage::Failed(Step::Check, _) => "Could not check for updates. Click to retry.".into(),
            Stage::Failed(Step::Download, _) => format!("Download failed for {v}. Click to retry."),
            Stage::Failed(Step::Install, _) => format!("Install failed for {v}. Click to retry."),
        }
    }

    fn local(&self) -> bool {
        self.offer.as_ref().is_some_and(|o| o.checkout.is_some())
    }

    /// Whether the pill marks a failure. One nobody asked for stays plain.
    pub(super) fn alarming(&self) -> bool {
        match &self.stage {
            Stage::Failed(Step::Check, _) => self.asked,
            Stage::Failed(..) => true,
            _ => false,
        }
    }

    /// What pressing the pill or the Settings button does next.
    fn next_step(&self) -> Option<(&'static str, Input)> {
        Some(match &self.stage {
            Stage::Idle | Stage::Current => ("Check for updates", Input::Check),
            Stage::Available if self.local() => ("Install the new build", Input::Download),
            Stage::Available => ("Download update", Input::Download),
            Stage::Installed => ("Restart BooCode", Input::Restart),
            Stage::Failed(Step::Build, _) => ("Try again", Input::Download),
            Stage::Downloaded => ("Restart to update", Input::Ask),
            Stage::Failed(Step::Check, _) => ("Try again", Input::Check),
            Stage::Failed(Step::Download, _) => ("Retry download", Input::Download),
            Stage::Failed(Step::Install, _) => ("Retry install", Input::Ask),
            _ => return None,
        })
    }

    fn face(&self, c: Colors) -> El {
        let dot = |color| el().absolute(21., 5.).w(6.).h(6.).radius(3.).fill(color);
        let frame = || row().w(32.).h(32.).center();
        match &self.stage {
            Stage::Downloading => {
                let part = self.percent().and_then(|n| u8::try_from(n).ok());
                row()
                    .w(32.)
                    .h(32.)
                    .child(ring(part.map_or(0., |n| f32::from(n) / 100.), c).absolute(0., 0.))
                    .child(
                        frame()
                            .absolute(0., 0.)
                            .child(Icon::Download.draw(14., c.text)),
                    )
            }
            Stage::Downloaded | Stage::Installed => frame()
                .child(Icon::Restart.draw(16., c.text))
                .child(dot(c.accent)),
            Stage::Available => frame()
                .child(Icon::Download.draw(16., c.text))
                .child(dot(c.accent)),
            Stage::Failed(step, _) => {
                let icon = match step {
                    Step::Check | Step::Download | Step::Build => Icon::Download,
                    Step::Install => Icon::Restart,
                };
                if self.alarming() {
                    frame().child(icon.draw(16., c.text)).child(dot(c.error))
                } else {
                    frame().child(icon.draw(16., c.muted))
                }
            }
            Stage::Checking | Stage::Installing | Stage::Building => {
                frame().child(crate::controls::spinning(16., c.muted))
            }
            Stage::Idle | Stage::Current => frame().child(Icon::Download.draw(16., c.muted)),
        }
    }

    fn detail(&self) -> String {
        match &self.stage {
            Stage::Current => "Up to date".into(),
            Stage::Checking => "Checking for updates…".into(),
            Stage::Failed(step, why) => {
                let lead = match step {
                    Step::Check => "Could not check for updates",
                    Step::Download => "Download failed",
                    Step::Install => "Install failed",
                    Step::Build => "The build failed",
                };
                format!("{lead}. {why}")
            }
            Stage::Idle => "Current version of the application.".into(),
            _ => self.tip(),
        }
    }
}

impl Studio {
    /// T3 Code's round update button at the foot of the sidebar.
    pub fn update_pill(&self) -> El {
        let c = self.data.colors;
        let tip = self.update.tip();
        let next = self.update.next_step();
        let input = next.map_or(Input::Check, |(_, input)| input);
        let pill = button("update-pill", tip.clone(), c, Action::Update(input))
            .w(32.)
            .h(32.)
            .px(0.)
            .radius(16.)
            .disabled(next.is_none())
            .on_hover_change(|s: &mut Self, inside, tx| s.update.hover.over(inside, tx))
            .child(self.update.face(c));
        // The card already says it, so a tooltip would only cover it.
        if self.update.offered() {
            pill
        } else {
            pill.help(tip)
        }
    }

    /// The release card over the pill.
    pub fn update_card(&self) -> Option<El> {
        let state = &self.update;
        if !state.hover.shown || !state.offered() || self.panel.is_some() {
            return None;
        }
        let c = self.data.colors;
        let offer = state.offer.as_ref()?;
        let title = match state.stage {
            Stage::Available => "Update ready to download".to_owned(),
            Stage::Downloaded => "Update ready to install".to_owned(),
            _ => state.tip(),
        };
        let mut meta = format!("Version {}", state.version());
        if let Some(age) = offer
            .published
            .as_deref()
            .and_then(|at| age(at, OffsetDateTime::now_utc()))
        {
            meta = format!("{meta} · {age}");
        }
        let mut card = c
            .popover(col().w(320.).padding(14.).gap(10.))
            .child(text(title).font(TITLE).color(c.text).wrap())
            .child(text(meta).font(CAPTION).color(c.muted));
        if let Stage::Failed(_, why) = &state.stage {
            card = card.child(text(why.clone()).font(LABEL).color(c.error).wrap());
        }
        if !offer.notes.is_empty() {
            card = card
                .child(text("What's changed").font(TITLE).color(c.text))
                .children(offer.notes.iter().map(|note| bullet(note, c)));
        }
        if !offer.url.is_empty() {
            card = card.child(row().child(named(
                "update-notes",
                "View release on GitHub",
                Icon::Link,
                c,
                Action::Update(Input::Notes),
            )));
        }
        // The space under the card belongs to it, so the pointer can cross.
        Some(
            self.follow_anchor(
                col()
                    .key("update-card")
                    .pb(8.)
                    .on_hover_change(|s: &mut Self, inside, tx| s.update.hover.over(inside, tx))
                    .child(card),
                "update-pill",
                (Side::Top, Align::End, 0.),
            ),
        )
    }

    pub fn version_row(&self) -> El {
        let c = self.data.colors;
        let state = &self.update;
        let mut control = row().center_y().gap(8.);
        if state.stage == Stage::Downloading {
            let part = state.percent().and_then(|n| u8::try_from(n).ok());
            control = control.child(bar(part.map_or(0., f32::from), c));
        }
        if state.offer.as_ref().is_some_and(|o| !o.url.is_empty()) {
            control = control.child(outline(
                "release-notes",
                "Changelog",
                c,
                Action::Update(Input::Notes),
            ));
        }
        if let Some((label, input)) = state.next_step() {
            control = control.child(if matches!(input, Input::Check) {
                outline("check-update", label, c, Action::Update(input))
            } else {
                primary("check-update", label, c, Action::Update(input))
            });
        }
        let detail = format!("{} · {}", env!("CARGO_PKG_VERSION"), state.detail());
        Line::new("version", "Version", &detail).show(c, control)
    }

    /// T3 Code's question before it restarts into the new version.
    pub fn update_question(&self) -> El {
        let c = self.data.colors;
        let question = format!(
            "Install update {} and restart BooCode? Your drafts and layout are saved first. Make sure you're ready before continuing.",
            self.update.version()
        );
        col()
            .gap(20.)
            .child(text(question).font(BODY).color(c.muted).wrap())
            .child(
                row()
                    .gap(12.)
                    .child(
                        button("cancel", "Not now", c, Action::Dismiss)
                            .child(text("Not now").font(LABEL).color(c.text)),
                    )
                    .child(primary(
                        "install-update",
                        "Restart to update",
                        c,
                        Action::Update(Input::Install),
                    )),
            )
    }
}

fn bullet(note: &str, c: Colors) -> El {
    row()
        .gap(7.)
        .child(text("•").font(LABEL).color(c.muted))
        .child(
            text(note.to_owned())
                .font(LABEL)
                .color(c.text)
                .shrink()
                .min_w(0.)
                .wrap(),
        )
}

fn bar(percent: f32, c: Colors) -> El {
    row()
        .w(120.)
        .h(4.)
        .radius(2.)
        .fill(c.text.alpha(0.14))
        .child(el().w(percent * 1.2).h(4.).radius(2.).fill(c.accent))
}

impl State {
    /// Whether the pill stands for a release rather than for checking.
    fn offered(&self) -> bool {
        self.offer.as_ref().is_some_and(|o| o.checkout.is_none())
            && !matches!(
                self.stage,
                Stage::Idle | Stage::Current | Stage::Checking | Stage::Failed(Step::Check, _)
            )
    }
}
