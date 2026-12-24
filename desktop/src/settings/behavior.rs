//! Where a preference changes what the rest of the window does.
use super::{Calls, Projects, Studio};
use crate::controls::LABEL;
use rune::{El, el, row, text};

/// Levels that name a mode rather than a step on the scale.
const NAMED: [&str; 4] = ["default", "auto", "max", "ultra"];

/// The place of `label` on a model's scale and how many steps it has.
fn step(levels: &[String], label: &str) -> Option<(u8, u8)> {
    let scale: Vec<_> = levels
        .iter()
        .filter(|level| !NAMED.contains(&level.as_str()))
        .take(8)
        .collect();
    let at = scale
        .iter()
        .position(|level| crate::picker::effort_label(level) == label)?;
    let at = u8::try_from(at).ok()?.saturating_add(1);
    let count = u8::try_from(scale.len()).ok()?;
    (count > 1).then_some((at, count))
}

impl Studio {
    /// The families in use: the person's choice first, then the theme's.
    pub fn font_families(&self) -> (String, String) {
        let (mut sans, mut mono) = crate::typography::families(&self.data.settings.theme);
        let p = &self.options.now;
        if let Some(font) = self.extend.font() {
            sans = format!("{font}, {sans}");
        }
        if let Some(font) = &p.interface_font {
            sans = format!("{font}, {sans}");
        }
        if let Some(font) = &p.code_font {
            mono = format!("{font}, {mono}");
        }
        (sans, mono)
    }

    /// A model's effort beside its name: rising bars, or the word. A level
    /// that is not on the model's scale always keeps its word.
    pub fn effort_mark(&self, provider: &str, model: Option<&str>, label: String) -> El {
        let c = self.data.colors;
        let bars = self
            .options
            .now
            .effort_bars
            .then(|| {
                let (base, _) = self.selection_parts(provider, model?, None);
                let known = self.selector.available.get(provider)?;
                let choice = known.iter().find(|m| m.id == base)?;
                step(choice.options(), &label)
            })
            .flatten();
        let Some((at, count)) = bars else {
            return text(label).font(LABEL).color(c.muted).group_color(c.text);
        };
        let mut line = row()
            .h(12.)
            .items_end()
            .gap(2.)
            .label(label.clone())
            .help(label);
        for i in 1..=count {
            let height = 3. + 9. * f32::from(i) / f32::from(count);
            let tone = if i <= at { c.text } else { c.text.alpha(0.22) };
            line = line.child(el().w(2.).h(height).radius(1.).fill(tone));
        }
        line
    }

    /// Whether plain Enter adds a line in pane `n`.
    pub fn enter_breaks(&self, n: u8) -> bool {
        self.pane(n).is_some_and(|p| self.is_tall(p))
            || self.display.chat.command_send
            || self.options.now.send_multiline
                && self.pane(n).is_some_and(|p| p.draft.text.contains('\n'))
    }

    /// The sidebar's projects, pinned ones first, each part in the chosen order.
    /// The store lists projects by age, and threads newest first.
    pub fn ordered_projects(&self) -> Vec<&omarchycode::Project> {
        let all = &self.data.overview;
        let mut projects: Vec<_> = all.projects.iter().collect();
        match self.options.now.projects {
            Projects::Oldest => (),
            Projects::Newest => projects.reverse(),
            Projects::Recent => {
                let mut place = std::collections::BTreeMap::new();
                for (i, thread) in all.threads.iter().enumerate() {
                    place.entry(thread.project).or_insert(i);
                }
                projects.sort_by_key(|p| place.get(&p.id).copied().unwrap_or(usize::MAX));
            }
        }
        let pins = &self.data.sidebar.pins;
        projects.sort_by_key(|p| (std::cmp::Reverse(pins.get(&p.id)), self.scratch(p)));
        projects
    }

    /// The last message the person sent in `thread`, when threads open there.
    pub fn opening_message(&self, thread: i64) -> Option<i64> {
        if !self.options.now.open_at_last {
            return None;
        }
        let messages = &self.data.histories.get(&thread)?.messages;
        messages
            .iter()
            .rev()
            .find(|m| m.role == "user")
            .map(|m| m.id)
    }

    /// Whether tool calls show for work with this many problems.
    pub fn shows_calls(&self, issues: u32) -> bool {
        match self.options.now.calls {
            Calls::All => true,
            Calls::Failed => issues > 0,
            Calls::None | Calls::Zen => false,
        }
    }

    pub fn quiet(&self) -> bool {
        self.options.now.calls == Calls::Zen
    }
}

#[cfg(test)]
mod tests {
    use super::step;

    #[test]
    fn effort_bars_leave_named_levels_as_words() {
        let levels: Vec<String> = ["default", "low", "medium", "high", "max"]
            .into_iter()
            .map(Into::into)
            .collect();
        assert_eq!(step(&levels, "Low"), Some((1, 3)));
        assert_eq!(step(&levels, "High"), Some((3, 3)));
        assert_eq!(step(&levels, "Max"), None);
        assert_eq!(step(&[], "High"), None);
    }
}
