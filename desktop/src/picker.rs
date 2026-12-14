mod catalog;
mod defaults;
pub use defaults::Defaults;
mod render;
use crate::{Action, Change, Event, Panel, Studio};
pub use catalog::{Catalog, Choice, Preferences};
use rune::{Key, Tx};

#[derive(Default)]
pub struct Selector {
    pub available: Catalog,
    pub defaults: Defaults,
    pub plans: crate::models::plans::Plans,
    pub scores: crate::models::scores::Scores,
    pub sources: crate::models::sources::Sources,
    pub reference: Option<omarchycode::Variant>,
    /// Show measurements as an intelligence map instead of a ranked list.
    pub map: bool,
    loading: bool,
    hover: Option<String>,
    tab: Option<String>,
    cursor: Option<(String, String)>,
    query: String,
    level: Option<String>,
}

#[derive(Clone)]
pub enum Input {
    Tab(Option<String>),
    Highlight(String, String),
    Effort((String, String), String),
    Apply,
    Favorite(String, String),
    Hide(String, String),
    Add(String),
    Remove(String, String),
    Refresh,
    Compare,
    Website,
    Sources(crate::models::sources::Step),
    Plans,
    Plan(crate::models::plans::Command),
    Map(bool),
}

fn toggle(set: &mut std::collections::BTreeSet<(String, String)>, key: (String, String)) {
    if !set.remove(&key) && set.len() < 1024 {
        set.insert(key);
    }
}

impl Studio {
    pub fn read_catalog(&mut self) {
        let Some(worker) = &self.worker else { return };
        if self.selector.loading {
            return;
        }
        let profiles = self.data.profiles.clone();
        match worker.task(move |_| {
            Event::Catalog(
                profiles.clone(),
                catalog::read(&profiles),
                defaults::read(&profiles),
            )
        }) {
            Ok(()) => self.selector.loading = true,
            Err(e) => self.note = Some(e.to_string()),
        }
    }

    pub fn accept_catalog(
        &mut self,
        profiles: &[omarchycode::Profile],
        available: Catalog,
        defaults: Defaults,
    ) {
        self.selector.loading = false;
        if self.data.profiles == profiles {
            self.load_scores();
            self.selector.defaults = defaults;
            for (name, models) in available {
                self.selector.available.entry(name).or_insert(models);
            }
            self.refresh_presets();
            self.ensure_native_models();
        } else {
            self.selector.available.clear();
            self.read_catalog();
        }
    }

    pub fn open_picker(&mut self, tx: &mut Tx) {
        self.load_scores();
        let favorites = self.prefs.favorites.iter().any(|(p, id)| {
            self.can_pick(p)
                && !self.prefs.hidden.contains(&(p.clone(), id.clone()))
                && self
                    .data
                    .profiles
                    .iter()
                    .any(|a| &a.name == p && self.catalog_for(a).iter().any(|m| &m.id == id))
        });
        let tab = (!favorites).then(|| self.active.provider.clone());
        if self.selector.available.is_empty() {
            self.read_catalog();
        }
        self.pick_tab(tab, tx);
    }

    fn pick_tab(&mut self, tab: Option<String>, tx: &mut Tx) {
        self.selector.hover = None;
        self.selector.tab = tab;
        self.selector.cursor = None;
        self.selector.level = None;
        if self.panel != Some(Panel::Picker) {
            return;
        }
        self.field.clear();
        tx.focus("picker-filter", false);
        tx.scroll_to_instant("picker-entries", 0., 0.);
        self.ensure_native_models();
    }

    pub fn picker_shortcut(&mut self, event: &rune::KeyEvent, tx: &mut Tx) -> bool {
        if self.panel != Some(Panel::Picker) {
            return false;
        }
        match event.key {
            Key::Command(digit @ '1'..='9') => {
                let index = digit
                    .to_digit(10)
                    .and_then(|n| usize::try_from(n).ok())
                    .unwrap_or_default()
                    .saturating_sub(1);
                if !self.pending.write
                    && !self.pending.quit
                    && let Some(choice) = self.choices().get(index)
                {
                    self.commit_pick(choice, tx);
                }
            }
            Key::Up | Key::Down if event.mods.cmd && event.mods.shift && !event.mods.alt => {
                let tabs = std::iter::once(None)
                    .chain(
                        self.data
                            .profiles
                            .iter()
                            .take(64)
                            .filter(|p| self.can_pick(&p.name))
                            .map(|p| Some(p.name.clone())),
                    )
                    .collect::<Vec<_>>();
                let current = tabs
                    .iter()
                    .position(|t| t == &self.selector.tab)
                    .unwrap_or_default();
                let next = step(
                    current,
                    tabs.len().saturating_sub(1),
                    event.key == Key::Down,
                );
                if let Some(tab) = tabs.get(next) {
                    self.pick_tab(tab.clone(), tx);
                    let key = tab
                        .as_ref()
                        .map_or_else(|| "favorites".into(), |v| format!("tab-{v}"));
                    tx.scroll_into_view(key);
                }
            }
            _ => return false,
        }
        true
    }

    fn enabled(&self, name: &str) -> bool {
        self.data.overview.providers.iter().any(|p| p.name == name)
    }
    fn transfers_to(&self, provider: &str) -> bool {
        self.panel == Some(Panel::Picker)
            && self.active.provider != provider
            && self.active.target.thread.is_some_and(|id| {
                self.thread(id).is_some_and(|t| t.parent.is_none())
                    && self
                        .data
                        .histories
                        .get(&id)
                        .is_some_and(|h| !h.messages.is_empty())
            })
    }
    /// The active thread's handoff that nothing was sent after yet.
    pub(crate) fn pending_handoff(&self) -> Option<&omarchycode::Transfer> {
        let id = self.active.target.thread?;
        let history = self
            .data
            .histories
            .get(&id)
            .filter(|h| h.before.is_none())?;
        let last = history.messages.last()?;
        history
            .transfers
            .get(&last.id)
            .filter(|t| t.state == omarchycode::TransferState::Pending)
    }
    /// Choosing the provider a pending handoff came from cancels it, as in T3 Code.
    fn returns_to(&self, provider: &str) -> bool {
        self.pending_handoff().is_some_and(|t| t.sender == provider)
    }
    pub(crate) fn can_pick(&self, p: &str) -> bool {
        (self.blank_draft(&self.active) || self.active.provider == p || self.transfers_to(p))
            && self.data.overview.providers.iter().any(|v| v.name == p)
    }

    fn choices(&self) -> Vec<Choice> {
        let query = self.field.text.trim().to_lowercase();
        let tab = self.selector.tab.as_ref();
        let mut list = vec![];
        for p in self.data.profiles.iter().take(64) {
            if !self.can_pick(&p.name) || query.is_empty() && tab.is_some_and(|t| t != &p.name) {
                continue;
            }
            let mut models = self.catalog_for(p);
            if tab.is_some() || !query.is_empty() {
                models.push(Choice {
                    provider: p.name.clone(),
                    name: format!("{} default", p.name),
                    ..Choice::default()
                });
            }
            for m in models {
                if self.prefs.hidden.contains(&m.key()) {
                    continue;
                }
                let matched = if query.is_empty() {
                    tab.is_some() || self.prefs.favorites.contains(&m.key())
                } else {
                    let value = format!("{} {} {}", m.name, m.id, m.provider).to_lowercase();
                    query
                        .split_whitespace()
                        .take(16)
                        .all(|word| value.contains(word))
                };
                if matched {
                    list.push(m);
                }
                if list.len() >= 256 {
                    return list;
                }
            }
        }
        list
    }

    fn current_choice(&self, m: &Choice) -> bool {
        self.active.provider == m.provider
            && m.covers(self.effective_selection(&self.active).0.unwrap_or_default())
    }

    fn cursor(&self, models: &[Choice]) -> usize {
        if self.selector.query == self.field.text
            && let Some(key) = &self.selector.cursor
            && let Some(index) = models
                .iter()
                .position(|m| m.provider == key.0 && m.id == key.1)
        {
            return index;
        }
        if self.field.text.is_empty() && self.effective_selection(&self.active).0.is_some() {
            return models
                .iter()
                .position(|m| self.current_choice(m))
                .unwrap_or_default();
        }
        0
    }

    fn effort_index(&self, m: &Choice) -> usize {
        if self.selector.query == self.field.text
            && self.selector.cursor == Some(m.key())
            && let Some(level) = &self.selector.level
        {
            return m
                .options()
                .iter()
                .position(|l| l == level)
                .map_or(0, |i| i.saturating_add(1));
        }
        let (model, effort) = self.effective_selection(&self.active);
        if self.current_choice(m)
            && let Some(level) = self
                .selection_parts(&m.provider, model.unwrap_or_default(), effort)
                .1
            && let Some(i) = m.options().iter().position(|l| l == level)
        {
            return i.saturating_add(1);
        }
        0
    }

    fn highlight(&mut self, m: &Choice, tx: &mut Tx) {
        self.selector.cursor = Some(m.key());
        self.selector.query.clone_from(&self.field.text);
        self.selector.level = None;
        tx.scroll_into_view(m.row_key());
        tx.focus("picker-filter", false);
    }

    fn commit_pick(&mut self, m: &Choice, tx: &mut Tx) {
        if self.busy() || !self.can_pick(&m.provider) {
            return;
        }
        let option = self
            .effort_index(m)
            .checked_sub(1)
            .and_then(|i| m.options().get(i));
        if self.selector.query == self.field.text
            && self.selector.cursor == Some(m.key())
            && self
                .selector
                .level
                .as_ref()
                .is_some_and(|v| !v.is_empty() && Some(v) != option)
        {
            self.note = Some("That option is no longer available. Choose another.".into());
            return;
        }
        let (id, level) = m.selection(option.map(String::as_str));
        if id.is_none() && self.active.target.thread.is_none() {
            self.choose(m.provider.clone(), tx);
        } else if self.transfers_to(&m.provider)
            && let Some(origin) = self.active.target.thread
        {
            self.write(Change::Handoff(
                origin,
                self.active.provider.clone(),
                m.provider.clone(),
                id,
                level,
            ));
        } else {
            self.write(Change::Pick(
                self.active.target,
                m.provider.clone(),
                id,
                level,
            ));
        }
    }

    fn select_option(&mut self, m: &Choice, i: usize) {
        self.selector.level = if i == 0 {
            Some(String::new())
        } else {
            m.options().get(i.saturating_sub(1)).cloned()
        };
    }

    fn picker_key(&mut self, key: &Key, tx: &mut Tx) -> bool {
        if !matches!(
            key,
            Key::Up | Key::Down | Key::Enter | Key::Right | Key::Left | Key::Escape
        ) {
            return false;
        }
        let list = self.choices();
        let index = self.cursor(&list);
        let current = list.get(index);
        match key {
            Key::Escape | Key::Left if self.selector.level.is_some() => self.selector.level = None,
            Key::Escape if !self.field.text.is_empty() => self.field.clear(),
            Key::Escape => self.dismiss(tx),
            Key::Enter => self.act(Action::Pick(Input::Apply), tx),
            Key::Right
                if self.field.focus == self.field.text.len()
                    && self.field.focus == self.field.anchor
                    && let Some(m) = current
                    && !m.options().is_empty() =>
            {
                let level = self.effort_index(m);
                self.highlight(m, tx);
                self.select_option(m, level);
            }

            Key::Up | Key::Down => {
                let Some(m) = current else { return true };
                let down = *key == Key::Down;
                if self.selector.level.is_some() && self.selector.query == self.field.text {
                    let next = step(self.effort_index(m), m.options().len(), down);
                    self.select_option(m, next);
                    tx.scroll_into_view(format!("effort-{next}"));
                } else if let Some(next) = list.get(step(index, list.len().saturating_sub(1), down))
                {
                    self.highlight(next, tx);
                }
            }
            _ => return false,
        }
        true
    }

    pub fn handle_pick(&mut self, event: Input, tx: &mut Tx) {
        match event {
            Input::Favorite(p, id) => toggle(&mut self.prefs.favorites, (p, id)),
            Input::Hide(p, id) => toggle(&mut self.prefs.hidden, (p, id)),
            Input::Remove(p, id) => {
                let key = (p, id);
                self.prefs.custom.remove(&key);
                self.prefs.favorites.remove(&key);
                self.prefs.hidden.remove(&key);
            }
            Input::Add(p) => {
                let id = self.name.text.trim();
                if !self
                    .data
                    .profiles
                    .iter()
                    .any(|a| a.name == p && a.accepts_model(id))
                    || self.prefs.custom.len() >= 256
                {
                    self.note = Some("Check the model ID and the account’s model flags.".into());
                    return;
                }
                self.prefs.custom.insert((p, id.into()));
                self.name.clear();
                self.note = None;
            }
            Input::Compare => return self.compare_model(tx),
            Input::Plan(cmd) => return self.plan_input(cmd, tx),
            Input::Plans => return self.toggle_plans(),
            Input::Map(on) => self.selector.map = on,
            Input::Sources(step) => return self.source_step(step, tx),
            Input::Website => {
                if tx
                    .open_url_redacted("https://artificialanalysis.ai/leaderboards/models")
                    .is_err()
                {
                    self.note = Some("Could not open Artificial Analysis in your browser.".into());
                }
                return;
            }
            Input::Refresh => return self.refresh_models(),
            Input::Tab(tab) => {
                self.name.clear();
                self.pick_tab(tab, tx);
                return;
            }
            e => {
                self.select_choice(e, tx);
                return;
            }
        }
        self.change_interface();
    }
    fn select_choice(&mut self, e: Input, tx: &mut Tx) {
        if self.panel != Some(Panel::Picker) {
            return;
        }
        let list = self.choices();
        let Some(m) = list.get(self.cursor(&list)) else {
            return;
        };
        match e {
            Input::Highlight(p, id) => {
                if let Some(selected) = list.iter().find(|m| m.provider == p && m.id == id) {
                    self.highlight(selected, tx);
                    if selected.options().is_empty() {
                        self.commit_pick(selected, tx);
                    }
                }
            }
            Input::Effort(identity, value) if m.key() == identity => {
                self.highlight(m, tx);
                self.selector.level = Some(value);
            }
            Input::Apply
                if self.selector.query == self.field.text
                    && self
                        .selector
                        .cursor
                        .as_ref()
                        .is_some_and(|key| key != &m.key()) =>
            {
                self.note = Some("That model is no longer available. Choose another.".into());
                self.selector.cursor = None;
                self.selector.level = None;
            }
            Input::Apply => self.commit_pick(m, tx),
            _ => (),
        }
    }
}

fn step(i: usize, last: usize, down: bool) -> usize {
    if down {
        if i >= last { 0 } else { i.saturating_add(1) }
    } else {
        i.checked_sub(1).unwrap_or(last)
    }
}

impl Studio {
    pub(crate) fn ensure_native_models(&mut self) {
        if self.selector.loading {
            return;
        }
        let profile = self.data.profiles.iter().take(64).find(|p| {
            p.command == "opencode"
                && !self.selector.available.contains_key(&p.name)
                && self.enabled(&p.name)
                && match self.panel {
                    Some(Panel::Picker) => {
                        self.selector.tab.as_ref() == Some(&p.name) && self.can_pick(&p.name)
                    }
                    Some(Panel::Presets) => {
                        self.presets.editing
                            || p.name == self.active.provider
                            || self.prefs.presets.iter().any(|v| v.provider == p.name)
                    }
                    _ => false,
                }
        });
        if let Some(p) = profile.cloned() {
            self.discover_models(p);
        }
    }

    fn refresh_models(&mut self) {
        let target = self.selector.tab.as_ref().unwrap_or(&self.active.provider);
        let Some(profile) = self
            .data
            .profiles
            .iter()
            .find(|p| p.name == *target)
            .cloned()
        else {
            return;
        };
        if !matches!(profile.command.as_str(), "codex" | "opencode") {
            self.read_catalog();
            return;
        }
        self.discover_models(profile);
    }

    fn discover_models(&mut self, profile: omarchycode::Profile) {
        if self.selector.loading {
            return;
        }
        let Some(worker) = &self.worker else { return };
        let job = worker.task(move |_| {
            let list = catalog::discover(&profile).map_err(|e| e.to_string());
            Event::Discovery(Box::new(profile), list)
        });
        match job {
            Ok(()) => self.selector.loading = true,
            Err(e) => self.note = Some(e.to_string()),
        }
    }

    pub fn discovery_result(
        &mut self,
        p: &omarchycode::Profile,
        result: Result<Vec<Choice>, String>,
    ) {
        self.selector.loading = false;
        if !self.data.profiles.contains(p) {
            self.read_catalog();
            return;
        }
        match result {
            Ok(models) if !models.is_empty() => {
                self.selector.available.insert(p.name.clone(), models);
                self.refresh_presets();
                self.ensure_native_models();
            }
            Ok(_) => {
                self.note = Some(format!(
                    "{} returned no models. Kept the previous list.",
                    p.name
                ));
            }
            Err(e) => self.note = Some(format!("{} could not refresh models. {e}", p.name)),
        }
    }
}

impl Studio {
    /// A model's name as its provider lists it, or the readable form of its slug.
    pub fn model_name(&self, provider: &str, id: &str) -> String {
        self.selector
            .available
            .get(provider)
            .and_then(|choices| choices.iter().find(|c| c.id == id))
            .map(|c| c.display().0)
            .filter(|s| !s.is_empty())
            .map_or_else(
                || {
                    let name = omarchycode::names::model_name(id);
                    name.rsplit_once('/')
                        .map_or_else(|| name.clone(), |(_, model)| model.to_owned())
                },
                str::to_owned,
            )
    }

    /// The name beside the provider's own mark, where its family goes without saying.
    pub fn short_model(&self, provider: &str, id: &str) -> String {
        let name = self.model_name(provider, id);
        let command = self
            .data
            .profiles
            .iter()
            .find(|p| p.name == provider)
            .map_or("", |p| p.command.as_str());
        let native: &[&str] = match command {
            "codex" => &["GPT-", "GPT "],
            "claude" => &["Claude "],
            "agy" | "antigravity" => &["Gemini "],
            _ => &[],
        };
        omarchycode::names::short_name(&name, native).unwrap_or(name)
    }
}

fn provider_name(provider: &str) -> &str {
    match provider {
        "Claude" => "Claude Code",
        _ => provider,
    }
}

pub fn effort_label(level: &str) -> String {
    if level == "xhigh" {
        return "Extra High".into();
    }
    let mut chars = level.chars();
    chars.next().map_or_else(String::new, |c| {
        format!("{}{}", c.to_uppercase(), chars.as_str())
    })
}
