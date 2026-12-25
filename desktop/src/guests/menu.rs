//! Where a new thread runs, from the computer's name under its prompt, and what
//! a thread on another computer runs on, from the model's name in the prompt.
use super::Input;
use crate::{
    Action, Studio,
    controls::{CAPTION, Icon, LABEL, button, scroll},
    devices::{
        asleep,
        computers::{Act, act},
        here,
    },
    identity::{monogram, tone},
    layout::Pane,
    settings::rows::outline,
};
use omarchycode_remote::{Choose, Model, Offer};
use rune::{Align, El, Side, col, el, row, text};

const WIDTH: f32 = 300.;
const ROW: f32 = 32.;

fn guest(input: Input) -> Action {
    Action::Guest(input)
}

/// The model a thread runs on is this one, whatever its effort.
fn same(model: &Model, now: Option<&str>) -> bool {
    now.and_then(|id| id.strip_prefix(model.id.as_str()))
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(['#', '-']))
}

impl Studio {
    /// Where the thread of a blank pane runs: here or on a paired computer.
    pub fn place_menu(&self, pane: &Pane) -> El {
        let c = self.data.colors;
        let away = pane.target.thread.and_then(|id| self.origin(id));
        let mut menu = c
            .popover(col().key("devices-menu").w(WIDTH).padding(6.).gap(1.))
            .role("menu")
            .label("Where this thread runs")
            .modal_tx(true, |s: &mut Self, _| s.devices.computers.menu = false)
            .child(self.line("Run on", None))
            .child(self.computer_choice(
                ("place-here", here(), None),
                away.is_none(),
                None,
                guest(Input::Here(pane.number)),
            ));
        for (at, known) in self.devices.computers.list.iter().enumerate().take(32) {
            let looked = self.guests.offer.as_ref().filter(|(id, _)| *id == known.id);
            let state = &self.devices.computers;
            let hint = asleep(state, known).then_some("Offline");
            menu = menu.child(self.computer_choice(
                (&format!("place-{at}"), &known.name, hint),
                away.is_some_and(|at| at.device == known.id),
                Some(looked.is_some()),
                guest(Input::Look(known.id.clone())),
            ));
            if let Some((_, offer)) = looked {
                menu = menu.child(self.offered(pane.number, offer.as_ref()));
            }
        }
        menu.child(row().pt(4.).px(4.).pb(4.).child(outline(
            "devices-manage",
            "Manage computers",
            c,
            act(Act::Manage),
        )))
    }

    fn line(&self, words: &str, problem: Option<()>) -> El {
        let c = self.data.colors;
        row().key(format!("line-{words}")).px(9.).py(6.).child(
            text(words.to_owned())
                .font(CAPTION.lh(17.))
                .color(if problem.is_some() { c.error } else { c.muted })
                .min_w(0.)
                .shrink()
                .wrap(),
        )
    }

    fn computer_choice(
        &self,
        (key, name, hint): (&str, &str, Option<&str>),
        chosen: bool,
        open: Option<bool>,
        action: Action,
    ) -> El {
        let c = self.data.colors;
        let mut item = button(key.to_owned(), name.to_owned(), c, action)
            .role("menuitem")
            .w_full()
            .h(ROW)
            .gap(9.)
            .child(Icon::Laptop.draw(15., c.muted))
            .child(self.choice_words(name))
            .children(hint.map(|hint| text(hint.to_owned()).font(CAPTION).color(c.muted)))
            .children(chosen.then(|| Icon::Check.draw(13., c.accent)));
        if let Some(open) = open {
            item = item
                .expanded(open)
                .child(crate::controls::turning(open, 13., c.muted));
        }
        item
    }

    fn choice_words(&self, words: &str) -> El {
        text(words.to_owned())
            .font(LABEL)
            .color(self.data.colors.text)
            .grow(1.)
            .min_w(0.)
            .shrink()
            .truncate()
    }

    /// The projects of the computer that was pressed, the same one first.
    fn offered(&self, pane: u8, offer: Option<&Result<Offer, String>>) -> El {
        let c = self.data.colors;
        let offer = match offer {
            None => return self.line("Looking…", None),
            Some(Err(why)) => return self.line(why, Some(())),
            Some(Ok(offer)) => offer,
        };
        let now = self.pane(pane).map(|p| p.target.project);
        let name = now
            .and_then(|id| self.any_project(id))
            .map(|p| p.name.as_str());
        let mut places: Vec<_> = offer.places.iter().take(256).collect();
        // Every chat folder is one choice, and the newest will do.
        let mut chat = false;
        places.retain(|p| !p.loose || !std::mem::replace(&mut chat, true));
        places.sort_by_key(|p| (Some(p.name.as_str()) != name, !p.loose));
        if places.is_empty() {
            return self.line("It has no projects yet. Add one in BooCode there.", None);
        }
        let height = crate::presets::view::f32_from(places.len()).min(7.) * ROW + 4.;
        let rows = places.into_iter().map(|p| {
            let (mark, words) = if p.loose {
                (Icon::Chat.draw(14., c.muted), "No project")
            } else {
                (monogram(&p.name, 14., c), p.name.as_str())
            };
            let ink = if p.loose { c.text } else { tone(&p.name, c) };
            button(
                format!("place-project-{}", p.id),
                format!("Start in {words}"),
                c,
                guest(Input::Begin(pane, p.id)),
            )
            .role("menuitem")
            .w_full()
            .h(ROW)
            .pl(33.)
            .gap(8.)
            .disabled(self.guests.starting)
            .child(mark)
            .child(self.choice_words(words).color(ink))
        });
        el().key("place-list").w_full().h(height).child(
            scroll("place-projects")
                .h_full()
                .w_full()
                .children(rows.collect::<Vec<_>>()),
        )
    }

    /// The model button of a thread on another computer.
    pub fn models_menu(&self) -> Option<El> {
        let (thread, found) = self.guests.models.as_ref()?;
        let pane = self.panes().find(|p| p.target.thread == Some(*thread))?;
        let c = self.data.colors;
        let menu = c
            .popover(col().key("guest-models").w(WIDTH).padding(6.).gap(1.))
            .role("menu")
            .label("Models on the other computer")
            .modal_tx(true, |s: &mut Self, _| s.guests.models = None)
            .child(self.line(&format!("Models on {}", self.runs_on(pane).0), None));
        let menu = match found {
            None => menu.child(self.line("Looking…", None)),
            Some(Err(why)) => menu.child(self.line(why, Some(()))),
            Some(Ok(all)) => self.model_choices(menu, (pane, *thread), all),
        };
        let key = format!("pane-{}/providers", pane.number);
        Some(self.attach(menu, key, (Side::Top, Align::End, 6.)))
    }

    fn model_choices(&self, menu: El, (pane, thread): (&Pane, i64), all: &[Model]) -> El {
        let c = self.data.colors;
        let now = self.thread(thread);
        let model = now.and_then(|t| t.model.as_deref());
        // An account is chosen before the first message. Afterwards the
        // conversation stays with the one that has it.
        let blank = self.blank_draft(pane);
        let shown: Vec<_> = all
            .iter()
            .filter(|m| blank || m.provider == pane.provider)
            .take(256)
            .collect();
        if shown.is_empty() {
            return menu.child(self.line("It lists no models for this account.", None));
        }
        let current = |m: &Model| m.provider == pane.provider && same(m, model);
        let height = crate::presets::view::f32_from(shown.len()).min(9.) * ROW + 4.;
        let levels = shown.iter().find(|m| current(m)).copied();
        let rows = shown.iter().enumerate().map(|(at, m)| {
            let choice = Choose {
                thread: None,
                project: 0,
                provider: m.provider.clone(),
                model: Some(m.id.clone()),
                level: (!m.level.is_empty()).then(|| m.level.clone()),
            };
            button(
                format!("guest-model-{at}"),
                m.name.clone(),
                c,
                guest(Input::Choose(thread, Box::new(choice))),
            )
            .role("menuitem")
            .w_full()
            .h(ROW)
            .gap(9.)
            .help(format!("{} · {}", m.provider, m.name))
            .child(self.provider_mark(&m.provider, 15.))
            .child(self.choice_words(&m.name))
            .children(current(m).then(|| Icon::Check.draw(13., c.accent)))
        });
        menu.child(
            el().key("guest-models-box").w_full().h(height).child(
                scroll("guest-model-list")
                    .h_full()
                    .w_full()
                    .children(rows.collect::<Vec<_>>()),
            ),
        )
        .children(levels.and_then(|m| self.model_levels(thread, m)))
    }

    /// How hard the chosen model thinks.
    fn model_levels(&self, thread: i64, model: &Model) -> Option<El> {
        if model.levels.len() < 2 {
            return None;
        }
        let c = self.data.colors;
        let now = self.thread(thread);
        let level = now.and_then(|t| t.effort.as_deref());
        let named = now
            .and_then(|t| t.model.as_deref())
            .and_then(|id| id.strip_prefix(model.id.as_str()))
            .map(|rest| rest.trim_start_matches(['#', '-']));
        let level = level
            .or(named.filter(|l| !l.is_empty()))
            .unwrap_or(&model.level);
        let mut rows = row()
            .key("guest-levels")
            .flex_wrap()
            .gap(2.)
            .px(5.)
            .pt(4.)
            .pb(3.);
        for each in model.levels.iter().take(8) {
            let on = each == level;
            let words = crate::picker::effort_label(each);
            let choice = Choose {
                thread: None,
                project: 0,
                provider: model.provider.clone(),
                model: Some(model.id.clone()),
                level: Some(each.clone()),
            };
            rows = rows.child(
                button(
                    format!("guest-level-{each}"),
                    words.clone(),
                    c,
                    guest(Input::Choose(thread, Box::new(choice))),
                )
                .h(26.)
                .px(8.)
                .fill(if on { c.tint } else { c.text.alpha(0.) })
                .child(
                    text(words)
                        .font(CAPTION)
                        .color(if on { c.text } else { c.muted }),
                ),
            );
        }
        Some(rows)
    }
}
