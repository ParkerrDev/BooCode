//! Where the panes stand. A pane keeps its own number for as long as it is
//! open, and is shown and reached by its place, so the numbers always run
//! from 1 without a gap. Panes trade places when one is dragged onto another,
//! and each says which project it belongs to.
use crate::{
    Action, Pane, Studio, Target,
    controls::{CAPTION, Icon, LABEL, TITLE, button, scroll},
    identity::tone,
    layout::SLOTS,
};
use rune::{
    Align, DragPayload, El, PayloadHover, PayloadHoverPhase, PointerEvent, Side, Tx, col, el, row,
    text,
};
use std::{cell::RefCell, collections::BTreeMap};

/// Projects the menu lists before it scrolls.
const LISTED: f32 = 9.;
const ROW: f32 = 32.;

#[derive(Clone, Copy, Debug)]
pub enum Input {
    /// Opens the list of projects a new thread can go to, or closes it.
    Menu(u8),
    Project(u8, i64),
}

/// A pane on its way to another place.
struct Moving(u8);

/// A thread on its way from the list to a pane.
pub struct Carried(pub i64);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Aim {
    /// It takes the pane.
    Whole,
    /// It opens beside it.
    Beside,
}

#[derive(Default)]
pub struct State {
    /// Pane numbers from the first place to the last.
    order: Vec<u8>,
    menu: Option<u8>,
    aim: Option<(u8, Aim)>,
    /// How wide each pane is drawn.
    wide: RefCell<BTreeMap<u8, f32>>,
}

impl State {
    pub fn measure(&self, number: u8, width: f32) {
        self.wide.borrow_mut().insert(number, width);
    }

    /// Whether a pane is at least this wide.
    pub fn fits(&self, number: u8, width: f32) -> bool {
        self.wide.borrow().get(&number).is_none_or(|w| *w >= width)
    }

    pub fn set(&mut self, order: Vec<u8>) {
        self.order = order;
    }
}

impl Studio {
    /// Every open pane, in the order they stand.
    pub fn panes(&self) -> impl Iterator<Item = &Pane> {
        let order = &self.places.order;
        let rest = SLOTS.into_iter().filter(|n| !order.contains(n));
        order
            .iter()
            .copied()
            .chain(rest)
            .filter_map(|number| self.pane(number))
    }

    /// The number a person sees on a pane.
    pub fn place(&self, number: u8) -> usize {
        self.panes()
            .position(|p| p.number == number)
            .unwrap_or_default()
            .saturating_add(1)
    }

    /// The pane at a place, counted from 1.
    pub fn pane_at(&self, place: usize) -> Option<u8> {
        let at = place.checked_sub(1)?;
        self.panes().nth(at).map(|p| p.number)
    }

    fn keep_order(&mut self) {
        self.places.order = self.panes().map(|p| p.number).collect();
    }

    /// Opens a pane in the last place, or puts it where its number already is.
    pub fn add_pane(&mut self, pane: Pane) {
        self.keep_order();
        if !self.places.order.contains(&pane.number) {
            self.places.order.push(pane.number);
        }
        self.others.insert(pane.number, pane);
    }

    fn trade_places(&mut self, one: u8, other: u8, tx: &mut Tx) {
        self.keep_order();
        let order = &mut self.places.order;
        let at = |n: u8| order.iter().position(|p| *p == n);
        if let (Some(a), Some(b)) = (at(one), at(other))
            && a != b
        {
            order.swap(a, b);
            self.pane_moved(one, tx);
        }
    }

    /// Moves the newest pane to right after another one.
    fn stand_after(&mut self, number: u8, before: u8) {
        self.keep_order();
        let order = &mut self.places.order;
        order.retain(|n| *n != number);
        let at = order.iter().position(|n| *n == before);
        let at = at.map_or(order.len(), |at| at.saturating_add(1));
        order.insert(at.min(order.len()), number);
    }

    fn pane_moved(&mut self, number: u8, tx: &mut Tx) {
        self.persist();
        self.draft_changed(tx);
        self.focus_pane(number, tx);
        tx.animated();
    }

    pub fn place_input(&mut self, input: Input, tx: &mut Tx) {
        match input {
            Input::Menu(number) => {
                let open = self.places.menu == Some(number);
                self.close_menus();
                self.places.menu = (!open).then_some(number);
            }
            Input::Project(number, project) => {
                self.places.menu = None;
                let known = self.data.overview.projects.iter().any(|p| p.id == project);
                if let Some(pane) = self
                    .pane_mut(number)
                    .filter(|p| known && p.target.thread.is_none())
                {
                    pane.target = Target::blank(project);
                    self.refresh();
                    self.draft_changed(tx);
                }
                self.focus_pane(number, tx);
            }
        }
    }

    pub fn close_places(&mut self) -> bool {
        self.places.menu.take().is_some()
    }

    fn drop_thread(&mut self, number: u8, id: i64, aim: Aim, tx: &mut Tx) {
        if self.panel.is_some() {
            return;
        }
        let shown = self.panes().find(|p| p.target.thread == Some(id));
        if let Some(open) = shown.map(|p| p.number) {
            return self.trade_places(open, number, tx);
        }
        let Some(thread) = self.thread(id).cloned() else {
            return;
        };
        if aim == Aim::Beside && self.space() {
            self.open_child(thread, tx);
            let new = self.active.number;
            if new != number {
                self.stand_after(new, number);
                self.pane_moved(new, tx);
            }
            self.refresh();
            return;
        }
        self.activate(number);
        let target = Target {
            project: thread.project,
            thread: Some(id),
            parent: None,
        };
        self.select(target, tx);
    }

    fn aimed(&self, at: Option<PointerEvent>) -> Aim {
        let right = at.is_some_and(|p| p.x > p.w * 0.6);
        if right && self.space() {
            Aim::Beside
        } else {
            Aim::Whole
        }
    }

    fn hovered(&mut self, number: u8, hover: &PayloadHover) {
        let aim = if hover.payload().is::<Carried>() {
            self.aimed(hover.point())
        } else {
            Aim::Whole
        };
        self.places.aim = match hover.phase() {
            PayloadHoverPhase::Leave => self.places.aim.filter(|(n, _)| *n != number),
            _ => Some((number, aim)),
        };
    }

    /// Lets a pane be a place to drop a thread or another pane.
    pub fn landing(&self, pane: &Pane, body: El) -> El {
        let c = self.data.colors;
        let number = pane.number;
        let body = body
            .on_payload_hover(move |s: &mut Self, hover, tx| {
                let before = s.places.aim;
                s.hovered(number, hover);
                if s.places.aim == before {
                    tx.live_only();
                }
            })
            .on_payload_drop_as(move |s: &mut Self, from: &Moving, _, tx| {
                s.places.aim = None;
                s.trade_places(from.0, number, tx);
            })
            .on_payload_drop_as(move |s: &mut Self, thread: &Carried, point, tx| {
                s.places.aim = None;
                let aim = s.aimed(Some(point));
                s.drop_thread(number, thread.0, aim, tx);
            });
        let Some((_, aim)) = self.places.aim.filter(|(n, _)| *n == number) else {
            return body;
        };
        let left = if aim == Aim::Beside { 0.6 } else { 0. };
        body.child(
            el().key(format!("pane-{number}/landing"))
                .pin_frac(Some(left), Some(0.), Some(0.), Some(0.))
                .radius(c.soft(14.))
                .fill(c.signal.alpha(0.14))
                .border(1.5, c.signal.alpha(0.6)),
        )
    }

    /// The color a project keeps on every pane that shows it.
    pub fn project_tone(&self, id: i64) -> rune::Color {
        let c = self.data.colors;
        self.any_project(id)
            .filter(|p| !self.scratch(p))
            .map_or(c.muted, |p| tone(&p.name, c))
    }

    /// The project's icon and name on a pane.
    fn project_words(&self, id: i64) -> [El; 2] {
        let name = self.project_name(id).to_owned();
        [
            self.project_mark(id, 14.),
            text(name)
                .font(CAPTION)
                .color(self.project_tone(id))
                .truncate()
                .min_w(0.)
                .shrink(),
        ]
    }

    /// A pane's title: its project above its thread. It is also the handle
    /// that moves the pane.
    pub fn pane_title(&self, pane: &Pane, title: &str) -> El {
        let c = self.data.colors;
        let n = pane.number;
        let name = self.project_name(pane.target.project);
        let words = col()
            .grow(1.)
            .min_w(0.)
            .shrink()
            .gap(1.)
            .child(
                row()
                    .key(format!("pane-{n}/project"))
                    .h(17.)
                    .gap(5.)
                    .center_y()
                    .children(self.project_words(pane.target.project))
                    .children(
                        // Before the first message it is under the prompt.
                        (!self.unsent(pane)).then(|| self.device_mark(self.runs_on(pane).0).pl(3.)),
                    ),
            )
            .child(
                row()
                    .h(18.)
                    .gap(5.)
                    .center_y()
                    .child(self.provider_mark(&pane.provider, 14.))
                    .child(
                        text(title.to_owned())
                            .font(TITLE)
                            .color(c.text)
                            .shrink()
                            .min_w(0.)
                            .truncate(),
                    ),
            );
        let bar = button(
            format!("pane-{n}/title"),
            format!("{title}, {name}"),
            c,
            Action::Focus(n),
        )
        .h(42.)
        .grow(1.)
        .shrink()
        .min_w(0.)
        .child(words);
        if self.others.is_empty() {
            return bar;
        }
        bar.draggable(move |_: &Self| Some(DragPayload::new(Moving(n))))
            .drag_preview_label(title.to_owned())
    }

    /// Which project a new thread goes to, with the others behind it.
    pub fn project_pick(&self, pane: &Pane) -> El {
        let c = self.data.colors;
        let n = pane.number;
        let name = self.project_name(pane.target.project);
        button(
            format!("pane-{n}/project-pick"),
            format!("Project, {name}"),
            c,
            Action::Place(Input::Menu(n)),
        )
        .help("Choose a project")
        .max_w(260.)
        .child(
            text(name.to_owned())
                .font(TITLE)
                .color(c.text)
                .truncate()
                .min_w(0.)
                .shrink(),
        )
        .child(Icon::Down.draw(13., c.muted))
    }

    pub fn projects_menu(&self) -> Option<El> {
        let number = self.places.menu.filter(|_| self.panel.is_none())?;
        let pane = self.pane(number)?;
        let c = self.data.colors;
        let projects = &self.data.overview.projects;
        let mut list = scroll("project-pick-list");
        let mut count = 0.;
        for project in projects.iter().filter(|p| !self.scratch(p)).take(256) {
            count += 1.;
            let on = project.id == pane.target.project;
            let line = button(
                format!("project-pick-{}", project.id),
                project.name.clone(),
                c,
                Action::Place(Input::Project(number, project.id)),
            )
            .h(ROW)
            .px(8.)
            .gap(8.)
            .child(self.project_mark(project.id, 16.))
            .child(
                text(project.name.clone())
                    .font(LABEL)
                    .color(c.text)
                    .truncate()
                    .min_w(0.)
                    .shrink()
                    .grow(1.),
            )
            .children(on.then(|| Icon::Check.draw(14., c.muted)));
            list = list.child(line);
        }
        let menu = c
            .popover(col().key("project-pick-menu").w(250.).padding(5.))
            .role("menu")
            .label("Projects")
            .modal_tx(true, |s: &mut Self, _| {
                s.close_places();
            })
            .child(col().h(ROW * f32::clamp(count, 1., LISTED)).child(list));
        Some(self.attach(
            menu,
            format!("pane-{number}/project-pick"),
            (Side::Bottom, Align::Center, 6.),
        ))
    }
}

#[cfg(test)]
mod tests;
