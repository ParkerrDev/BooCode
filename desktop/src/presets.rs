//! The composer's model slider: a short row of saved model and effort pairs.
mod editor;
mod suggest;
pub mod view;
use crate::{Change, Panel, Studio, picker::Choice};
pub use omarchycode::interface::{MAX_PRESETS, Preset};
use omarchycode::ladder::Strategy;
use rune::{TextEdit, Tx};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Menu {
    Model,
    Effort,
}

#[derive(Clone)]
pub enum Input {
    /// The thumb is over this stop. Nothing is saved until it is let go.
    Slide(usize, f32),
    Select(usize),
    Step(isize),
    /// The drag was called off: the thumb goes back.
    Rest,
    Edit(bool),
    Menu(usize, Menu),
    Model(usize, String, String),
    Effort(usize, Option<String>),
    Remove(usize),
    /// A row is being dragged: where it came from, the place it is over and
    /// how far the pointer has taken it.
    Carry(usize, usize, f32),
    Move(usize, usize),
    /// Add a model found in the list under the search field.
    Add(String, String),
    Undo,
    Reset,
    /// What the automatic stops favor, or nothing for the user's own.
    Mode(Option<Strategy>),
    /// Read scores and usage again and work the order out anew.
    Refresh,
    Advanced,
    /// Switch the provider's faster service tier for this thread.
    Fast,
}

struct Dragging {
    stops: Vec<Preset>,
    saved: Vec<Preset>,
    position: f32,
}

#[derive(Default)]
pub struct State {
    drag: Option<Dragging>,
    pub editing: bool,
    pub menu: Option<(usize, Menu)>,
    /// Where the thumb sits while a pick is on its way to the store.
    pub thumb: Option<usize>,
    /// The speed switch while its change is on its way to the store.
    pub fast: Option<bool>,
    pub carry: Option<(usize, usize, f32)>,
    /// What is typed to find a model to add, and the line the arrows are on.
    find: TextEdit,
    at: usize,
    /// The same for the list that changes the model of one row.
    swap: TextEdit,
    swap_at: usize,
    suggested: Vec<Preset>,
    undo: Vec<(Vec<Preset>, bool)>,
}

impl State {
    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// Forgets the kept suggestions, so they are worked out again.
    pub(crate) fn renew(&mut self) {
        self.suggested.clear();
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
}

const UNDO: usize = 32;
/// A slider needs somewhere to slide to.
pub const FEWEST: usize = 2;

/// Levels in the order a second and third stop of one model takes them.
const LEVELS: [&str; 7] = ["high", "medium", "xhigh", "max", "low", "ultra", "minimal"];

/// A stop on this model at a level it has, or else at the one it starts on.
fn stop_for(model: &Choice, effort: Option<&str>) -> Preset {
    let has = |level: &&str| model.options().iter().any(|l| l == level);
    let level = effort
        .filter(has)
        .or_else(|| Some(model.default.as_str()).filter(has));
    let (id, effort) = model.selection(level);
    Preset {
        provider: model.provider.clone(),
        model: id.unwrap_or_default(),
        effort,
    }
}

fn moved<T: Clone>(list: &[T], from: usize, to: usize) -> Vec<T> {
    let mut next = list.to_vec();
    if from < next.len() && to < next.len() {
        let item = next.remove(from);
        next.insert(to, item);
    }
    next
}

impl Studio {
    /// Whether the saved stops make a slider. One stop alone does not, so the
    /// automatic ladder takes over then.
    pub(super) fn own_presets(&self) -> bool {
        !self.prefs.automatic && self.prefs.presets.len() >= FEWEST
    }

    /// The stops in order: the saved ones, or a ladder built from the signed-in accounts.
    pub fn presets(&self) -> Vec<Preset> {
        if self.panel == Some(Panel::Presets)
            && let Some(drag) = &self.presets.drag
        {
            return drag.stops.clone();
        }
        if self.own_presets() {
            return self.prefs.presets.clone();
        }
        if self.panel == Some(Panel::Presets) && !self.presets.suggested.is_empty() {
            return self.presets.suggested.clone();
        }
        self.suggested_presets()
    }

    /// The stops as the editor shows them, with a dragged row already in its new place.
    pub fn presets_in_order(&self) -> Vec<(usize, Preset)> {
        let list: Vec<_> = self.presets().into_iter().enumerate().collect();
        match self.presets.carry {
            Some((from, to, _)) => moved(&list, from, to),
            None => list,
        }
    }

    fn usable(&self, provider: &str) -> bool {
        self.data
            .overview
            .providers
            .iter()
            .any(|v| v.name == provider)
    }

    /// The models an account lists, with the one its CLI starts on first.
    fn lineup(&self, provider: &str) -> Vec<Choice> {
        let Some(profile) = self.data.profiles.iter().find(|p| p.name == provider) else {
            return vec![];
        };
        let mut models = self.catalog_for(profile);
        models.retain(|m| !self.hides(m));
        let start = self.selector.defaults.get(provider).map(|d| d.0.as_str());
        if let Some(head) = models
            .iter()
            .position(|m| Some(m.id.as_str()) == start)
            .and_then(|at| models.get_mut(..=at))
        {
            head.rotate_right(1);
        }
        models
    }

    fn plain_presets(&self) -> Vec<Preset> {
        let home = self.active.provider.as_str();
        let mut list = vec![];
        let first = self
            .suggested_account(home)
            .and_then(|_| self.lineup(home).into_iter().next());
        if let Some(m) = &first {
            let has = |level: &str| m.options().iter().any(|l| l == level);
            list.extend(
                ["low", "medium", "high"]
                    .into_iter()
                    .filter(|l| has(l))
                    .map(|l| stop_for(m, Some(l))),
            );
            if list.is_empty() {
                list.push(stop_for(m, None));
            }
        }
        if let Some(m) = &first
            && let Some(top) = ["ultra", "max", "xhigh"]
                .into_iter()
                .find(|l| m.options().iter().any(|v| v == l))
        {
            list.push(stop_for(m, Some(top)));
        }
        // One stop for each other provider, however many accounts it has.
        let mut pools: Vec<String> = self.pool_of(home).into_iter().collect();
        for p in self.data.profiles.iter().take(64) {
            let pool = p.pool();
            if list.len() >= MAX_PRESETS
                || pools.contains(&pool)
                || self.suggested_account(&p.name).is_none()
            {
                continue;
            }
            if let Some(m) = self.lineup(&p.name).first() {
                let stop = stop_for(m, Some("high"));
                let word = self.preset_word(&stop);
                // Two providers may run the same model. It is one stop.
                if list.iter().all(|other| self.preset_word(other) != word) {
                    list.push(stop);
                }
                pools.push(pool);
            }
        }
        list
    }

    /// The stop that matches what the pane will run, if it is one of them.
    pub fn preset_index(&self, list: &[Preset]) -> Option<usize> {
        if let Some(i) = self.presets.thumb.filter(|i| *i < list.len()) {
            return Some(i);
        }
        let (model, level) = self.effective_selection(&self.active);
        let model = model?;
        let same = |p: &&Preset| p.provider == self.active.provider && p.model == model;
        list.iter()
            .position(|p| same(&p) && p.effort.as_deref() == level)
            .or_else(|| list.iter().position(|p| same(&p) && p.effort.is_none()))
    }

    pub fn preset_open(&self, p: &Preset) -> bool {
        if self.own_presets() {
            self.can_pick(&p.provider)
        } else {
            self.suggested_account(&p.provider).is_some()
                && !self.spent_for(&p.provider, self.parts(p).0)
        }
    }

    pub(crate) fn refresh_presets(&mut self) {
        if self.panel == Some(Panel::Presets)
            && self.presets.drag.is_none()
            && !self.presets.editing
            && !self.own_presets()
            && !self.pending.write
        {
            self.presets.suggested = self.suggested_presets();
        }
    }

    fn slide(&mut self, index: usize, position: f32) {
        if self.busy() || self.pending.write || self.presets.editing {
            return;
        }
        if let Some(drag) = &mut self.presets.drag {
            drag.position = position;
        } else {
            self.presets.drag = Some(Dragging {
                stops: self.presets(),
                saved: self.prefs.presets.clone(),
                position,
            });
        }
        self.presets.thumb = Some(index);
    }

    fn rest(&mut self) {
        self.presets.drag = None;
        self.presets.thumb = None;
        self.refresh_presets();
    }

    /// The stop that was let go of, until the thread has it. The composer
    /// keeps its label while the thumb still moves, so nothing beside it shifts.
    pub(super) fn chosen_stop(&self, pane: &crate::Pane) -> Option<Preset> {
        let dragged = self.panel == Some(Panel::Presets)
            && pane.number == self.active.number
            && !self.presets.dragging();
        let thumb = self.presets.thumb.filter(|_| dragged);
        let Some(at) = thumb else {
            return self.auto_pick(pane).map(|(_, stop)| stop.clone());
        };
        self.presets().get(at).cloned()
    }

    pub fn open_presets(&mut self) {
        self.load_scores();
        // Cache suggestions between updates. A gesture keeps its own snapshot.
        self.presets = State {
            suggested: self.suggested_presets(),
            ..State::default()
        };
        if self.selector.available.is_empty() {
            self.read_catalog();
        }
        self.ensure_native_models();
    }

    fn pick_preset(&mut self, index: usize) {
        let list = self.presets();
        let drag = self.presets.drag.take();
        self.presets.thumb = None;
        if self.busy() || self.pending.write || self.presets.editing {
            return;
        }
        if drag.as_ref().is_some_and(|d| d.saved != self.prefs.presets) {
            self.note = Some("Presets changed. Choose again.".into());
            self.refresh_presets();
            return;
        }
        let Some(p) = list.get(index) else { return };
        if !self.can_pick(&p.provider) {
            self.note = Some(format!(
                "This thread has started on {}. Open a new thread to use {}.",
                self.active.provider, p.provider
            ));
            return;
        }
        if !self.own_presets() && !self.suggested_presets().contains(p) {
            self.note = Some(format!("{} suggestions changed. Choose again.", p.provider));
            self.refresh_presets();
            return;
        }
        if self.preset_index(&list) == Some(index) {
            self.refresh_presets();
            return;
        }
        self.presets.thumb = Some(index);
        self.leave_auto();
        self.write(Change::Pick(
            self.active.target,
            p.provider.clone(),
            Some(p.model.clone()),
            p.effort.clone(),
        ));
    }

    fn edit_presets(&mut self, change: impl FnOnce(&mut Vec<Preset>)) {
        let before = self.presets();
        let mut next = before.clone();
        change(&mut next);
        if next == before || next.len() > MAX_PRESETS {
            return;
        }
        if next.len() < FEWEST && next.len() < before.len() {
            self.note =
                Some("The slider needs two presets. Add another before removing this.".into());
            return;
        }
        self.keep_undo();
        self.prefs.presets = next;
        self.prefs.automatic = false;
        self.change_interface();
    }

    fn keep_undo(&mut self) {
        if self.presets.undo.len() >= UNDO {
            self.presets.undo.remove(0);
        }
        let now = (self.prefs.presets.clone(), self.prefs.automatic);
        self.presets.undo.push(now);
    }

    fn set_preset_model(&mut self, index: usize, provider: &str, id: &str) {
        let Some(model) = self.lineup(provider).into_iter().find(|m| m.id == id) else {
            return;
        };
        let level = self
            .presets()
            .get(index)
            .and_then(|p| self.parts(p).1.map(str::to_owned));
        self.edit_presets(|list| {
            if let Some(p) = list.get_mut(index) {
                *p = stop_for(&model, level.as_deref());
            }
        });
    }

    /// Adds a model at the level it starts on. A model that is there already
    /// comes again at the next level it is not there with.
    fn add_preset(&mut self, provider: &str, id: &str) {
        let Some(model) = self.lineup(provider).into_iter().find(|m| m.id == id) else {
            return;
        };
        let list = self.presets();
        if list.len() >= MAX_PRESETS {
            self.note = Some(format!(
                "The slider holds {MAX_PRESETS} presets. Remove one to add another."
            ));
            return;
        }
        let options = model.options().iter().map(String::as_str);
        let fresh = std::iter::once(None)
            .chain(LEVELS.into_iter().map(Some))
            .chain(options.take(64).map(Some))
            .map(|level| stop_for(&model, level))
            .find(|stop| !list.contains(stop));
        match fresh {
            Some(stop) => self.edit_presets(|list| list.push(stop)),
            None => self.note = Some("Every effort of this model is on the slider.".into()),
        }
    }

    fn step_preset(&mut self, by: isize) {
        if self.presets.drag.is_some() || by == 0 || self.pending.write {
            return;
        }
        let list = self.presets();
        let end = list.len().saturating_sub(1);
        let index = self
            .preset_index(&list)
            .map_or(if by > 0 { 0 } else { end }, |at| {
                at.saturating_add_signed(by).min(end)
            });
        self.pick_preset(index);
    }

    pub fn handle_preset(&mut self, input: Input, tx: &mut Tx) {
        if self.panel != Some(Panel::Presets) {
            return;
        }
        let open = self.presets.menu.take();
        match input {
            Input::Slide(i, position) => self.slide(i, position),
            Input::Rest => self.rest(),
            Input::Select(i) => self.pick_preset(i),
            Input::Step(by) => self.step_preset(by),
            Input::Edit(on) => {
                self.presets.editing = on;
                self.presets.find.clear();
                self.presets.at = 0;
                self.rest();
                if on {
                    self.ensure_native_models();
                }
                tx.focus(if on { "preset-filter" } else { "preset-track" }, false);
            }
            Input::Menu(i, menu) => {
                self.presets.menu = Some((i, menu)).filter(|m| open != Some(*m));
                self.presets.swap.clear();
                self.presets.swap_at = 0;
                if self.presets.menu.is_some() && menu == Menu::Model {
                    tx.focus("preset-swap", false);
                }
            }
            Input::Model(i, provider, id) => self.set_preset_model(i, &provider, &id),
            Input::Effort(i, level) => self.set_preset_level(i, level),
            Input::Remove(i) => self.edit_presets(|list| {
                if i < list.len() {
                    list.remove(i);
                }
            }),
            Input::Carry(from, to, by) => self.presets.carry = Some((from, to, by)),
            Input::Move(from, to) => {
                self.presets.carry = None;
                self.edit_presets(|list| *list = moved(list, from, to));
            }
            Input::Add(provider, id) => self.add_preset(&provider, &id),
            Input::Undo => {
                if let Some(saved) = self.presets.undo.pop() {
                    (self.prefs.presets, self.prefs.automatic) = saved;
                    self.change_interface();
                }
            }
            Input::Reset => {
                if !self.prefs.presets.is_empty() {
                    self.keep_undo();
                    self.prefs.presets.clear();
                    self.prefs.automatic = false;
                    self.presets.suggested = self.suggested_presets();
                    self.change_interface();
                }
            }
            Input::Mode(mode) => self.preset_mode(mode),
            Input::Refresh => self.refresh_order(tx),
            Input::Advanced => self.show(Panel::Picker, tx),
            Input::Fast => self.toggle_fast(),
        }
    }

    /// Whether the pane's account has a faster service tier to offer.
    pub fn fast_offered(&self, pane: &crate::Pane) -> bool {
        self.provider_fast_offered(&pane.provider)
    }

    fn provider_fast_offered(&self, provider: &str) -> bool {
        self.data
            .profiles
            .iter()
            .find(|p| p.name == provider)
            .is_some_and(omarchycode::Profile::accepts_speed)
    }

    pub fn fast_on(&self, pane: &crate::Pane) -> bool {
        let saved = pane
            .target
            .thread
            .and_then(|id| self.thread(id))
            .is_some_and(|t| t.fast);
        if pane.number == self.active.number {
            self.presets.fast.unwrap_or(saved)
        } else {
            saved
        }
    }

    fn toggle_fast(&mut self) {
        if self.busy() || self.pending.write || !self.fast_offered(&self.active) {
            return;
        }
        let next = !self.fast_on(&self.active);
        self.presets.fast = Some(next);
        self.write(Change::Speed(
            self.active.target,
            self.active.provider.clone(),
            next,
        ));
    }

    /// Close the open menu, then the editor, before the popover itself.
    pub fn back_out_of_presets(&mut self, tx: &mut Tx) -> bool {
        if self.panel != Some(Panel::Presets) {
            return false;
        }
        if self.presets.menu.take().is_some() {
            return true;
        }
        if self.presets.editing {
            self.handle_preset(Input::Edit(false), tx);
            return true;
        }
        false
    }

    fn uses_variants(&self, provider: &str) -> bool {
        self.data
            .profiles
            .iter()
            .take(64)
            .any(|p| p.name == provider && matches!(p.command.as_str(), "opencode" | "agy"))
    }

    fn joins_effort(&self, provider: &str) -> bool {
        self.data
            .profiles
            .iter()
            .take(64)
            .any(|p| p.name == provider && p.command == "agy")
    }

    /// `OpenCode` and Antigravity carry the variant in the model ID. Keep that ID on disk.
    pub(crate) fn selection_parts<'a>(
        &self,
        provider: &str,
        id: &'a str,
        effort: Option<&'a str>,
    ) -> (&'a str, Option<&'a str>) {
        if self.joins_effort(provider) {
            return omarchycode::split_effort(id)
                .map_or((id, effort), |(base, level)| (base, Some(level)));
        }
        if self.uses_variants(provider)
            && let Some((base, variant)) = id.split_once('#')
            && base.contains('/')
            && !variant.is_empty()
            && !variant.contains('#')
        {
            return (base, Some(variant));
        }
        (id, effort)
    }

    fn parts<'a>(&self, p: &'a Preset) -> (&'a str, Option<&'a str>) {
        self.selection_parts(&p.provider, &p.model, p.effort.as_deref())
    }

    fn set_preset_level(&mut self, index: usize, level: Option<String>) {
        let Some(mut stop) = self.presets().get(index).cloned() else {
            return;
        };
        if self.uses_variants(&stop.provider) {
            if level
                .as_ref()
                .is_some_and(|v| !self.preset_levels(&stop).contains(v))
            {
                return;
            }
            let (base, _) = self.parts(&stop);
            let mark = if self.joins_effort(&stop.provider) {
                '-'
            } else {
                '#'
            };
            stop.model = level.map_or_else(|| base.to_owned(), |v| format!("{base}{mark}{v}"));
            stop.effort = None;
        } else {
            stop.effort = level;
        }
        self.edit_presets(|list| {
            if let Some(p) = list.get_mut(index) {
                *p = stop;
            }
        });
    }

    /// The name under a stop: the model's name with its version.
    pub fn preset_word(&self, p: &Preset) -> String {
        self.short_model(&p.provider, self.parts(p).0)
    }

    /// Every model a stop may hold, across the accounts in use.
    pub fn preset_models(&self) -> Vec<Choice> {
        let mut all = vec![];
        for p in self.data.profiles.iter().take(64) {
            if self.usable(&p.name) {
                all.extend(self.lineup(&p.name).into_iter().take(64));
            }
        }
        all.truncate(256);
        all
    }

    pub fn preset_levels(&self, p: &Preset) -> Vec<String> {
        if self.uses_variants(&p.provider) {
            return self.native_variants(p);
        }
        self.lineup(&p.provider)
            .into_iter()
            .find(|m| m.id == p.model)
            .map_or_default(|m| m.levels)
    }

    fn native_variants(&self, p: &Preset) -> Vec<String> {
        let (base, _) = self.parts(p);
        let models = self.lineup(&p.provider);
        let saved = self
            .prefs
            .presets
            .iter()
            .take(MAX_PRESETS)
            .filter(|v| v.provider == p.provider)
            .map(|v| v.model.as_str());
        let ids = std::iter::once(p.model.as_str())
            .chain(saved)
            .chain(models.iter().take(256).map(|m| m.id.as_str()));
        let mut options = models
            .iter()
            .find(|m| m.id == base)
            .map_or_default(|m| m.variants.clone());
        for id in ids {
            let (model, level) = self.selection_parts(&p.provider, id, None);
            if base == model
                && let Some(level) = level
                && !options.iter().any(|v| v == level)
            {
                options.push(level.to_owned());
            }
        }
        options
    }
}
