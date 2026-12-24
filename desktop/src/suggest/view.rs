//! The menu itself: a drawer over the composer, as wide as it.
use super::{Input, Item, What};
use crate::{
    Action, Studio,
    controls::{CAPTION, Icon, LABEL, button, scroll},
    theme::Colors,
};
use omarchycode::{abilities::Origin, suggest::Kind};
use rune::{Align, El, Side, col, el, row, text};

const ROW: f32 = 30.;
const TALL: f32 = 288.;

pub(super) fn row_key(id: &str) -> String {
    format!("suggest-{id}")
}

fn origin_mark(origin: Origin) -> Icon {
    match origin {
        Origin::Personal => Icon::People,
        Origin::Project => Icon::Folder,
        Origin::App => Icon::Models,
        Origin::System => Icon::Settings,
        Origin::Provider => Icon::Terminal,
    }
}

/// Where a skill comes from, as T3 Code's badge.
pub fn origin_badge(origin: Origin, c: Colors) -> El {
    row()
        .center_y()
        .gap(4.)
        .h(18.)
        .px(6.)
        .shrink_by(0.)
        .radius(c.soft(5.))
        .fill(c.text.alpha(0.06))
        .child(origin_mark(origin).draw(11., c.muted))
        .child(text(origin.label()).font(CAPTION).color(c.muted))
}

impl Studio {
    fn suggest_mark(what: &What, c: Colors) -> Option<El> {
        Some(match what {
            What::Path(_, true) => Icon::Folder.draw(14., c.muted),
            What::Path(..) => crate::forge::file_mark(14., c.muted),
            What::Thread(_) => Icon::Prompt.draw(14., c.muted),
            What::Organize => Icon::Organize.draw(14., c.signal),
            What::Skill(..) => Icon::Skill.draw(14., c.muted),
            What::Command(_) => Icon::Terminal.draw(14., c.muted),
            What::Pull(_, phase) => crate::forge::phase_mark(*phase, 14., c),
            _ => return None,
        })
    }

    fn suggest_row(&self, item: &Item, slash: bool) -> El {
        let c = self.data.colors;
        let current = self.suggest.at.as_ref() == Some(&item.id);
        let mut name = row()
            .center_y()
            .shrink_by(0.)
            .max_w(self.suggest.width * 0.45);
        if slash && matches!(item.what, What::Skill(..)) {
            name = name.child(text("/skill:").font(LABEL).color(c.muted));
        }
        name = name.child(
            text(item.label.clone())
                .font(LABEL)
                .color(c.text)
                .min_w(0.)
                .shrink()
                .truncate(),
        );
        let id = item.id.clone();
        let mut line = button(
            row_key(&item.id),
            format!("{}, {}", item.label, item.detail),
            c,
            Action::Suggest(Input::Pick(item.id.clone())),
        )
        .h(ROW)
        .shrink_by(0.)
        .focusable(false)
        .role("option")
        .hover(c.text.alpha(0.))
        .fill(c.text.alpha(if current { 0.08 } else { 0. }))
        .on_hover_change(move |s: &mut Self, inside, _| {
            if inside {
                s.suggest.at = Some(id.clone());
            }
        })
        .children(Self::suggest_mark(&item.what, c))
        .child(name)
        .child(
            text(item.detail.lines().next().unwrap_or_default().to_owned())
                .font(CAPTION)
                .color(c.muted)
                .grow(1.)
                .min_w(0.)
                .shrink()
                .truncate(),
        );
        if let What::Skill(_, origin) = item.what {
            line = line.child(origin_badge(origin, c));
        }
        line
    }

    /// Why the list is empty: still reading, or nothing fits.
    fn suggest_empty(&self, kind: Kind) -> String {
        match kind {
            Kind::Path if self.suggest.reading => "Searching workspace files…".into(),
            Kind::Path => "No matching files or folders.".into(),
            Kind::Pull if self.suggest.asking => "Finding pull requests…".into(),
            Kind::Pull => self
                .suggest
                .pulls
                .as_ref()
                .and_then(|p| p.error.clone())
                .unwrap_or_else(|| "No pull requests found in this repository.".into()),
            Kind::Skill | Kind::Slash if self.known_abilities(&self.active.provider).is_none() => {
                "Searching workspace skills…".into()
            }
            Kind::Skill => "No skills found. Try / to browse provider commands.".into(),
            Kind::Slash => "No matching command.".into(),
        }
    }

    pub fn suggest_menu(&self) -> Option<El> {
        let kind = self.suggesting()?.kind;
        let c = self.data.colors;
        let count = u16::try_from(self.suggest.items.len()).unwrap_or(u16::MAX);
        let body = if count == 0 {
            el().px(10.).py(9.).child(
                text(self.suggest_empty(kind))
                    .font(LABEL)
                    .color(c.muted)
                    .wrap(),
            )
        } else {
            col().h((f32::from(count) * (ROW + 1.)).min(TALL)).child(
                scroll("suggest-list").gap(1.).children(
                    self.suggest
                        .items
                        .iter()
                        .map(|item| self.suggest_row(item, kind == Kind::Slash)),
                ),
            )
        };
        // It follows the composer, which grows as the prompt does.
        Some(
            self.follow_anchor(
                c.popover(
                    col()
                        .key("suggest-menu")
                        .role("listbox")
                        .w((self.suggest.width - 16.).max(280.))
                        .padding(4.),
                )
                .child(body),
                // A tall composer has no room above it, only above its tools.
                if self.is_tall(&self.active) {
                    format!("pane-{}/tools", self.active.number)
                } else {
                    format!("pane-{}/card", self.active.number)
                },
                (Side::Top, Align::Center, 6.),
            ),
        )
    }
}
