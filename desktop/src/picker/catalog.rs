use crate::Studio;
use omarchycode::Profile;
pub use omarchycode::choices::{Catalog, Choice, discover, read};
pub use omarchycode::interface::ModelPreferences as Preferences;

impl Studio {
    fn include_saved_model(&self, p: &Profile, entries: &mut Vec<Choice>) {
        let Some(t) = self
            .active
            .target
            .thread
            .and_then(|id| self.thread(id))
            .filter(|t| t.provider == p.name)
        else {
            return;
        };
        let Some(id) = t.model.as_ref().filter(|id| p.accepts_model(id)) else {
            return;
        };
        if let Some(choice) = entries.iter_mut().find(|m| m.covers(id)) {
            if let Some(level) = &t.effort
                && !choice.levels.contains(level)
            {
                choice.levels.push(level.clone());
            }
        } else {
            entries.insert(
                0,
                Choice {
                    provider: p.name.clone(),
                    name: omarchycode::names::model_name(id),
                    id: id.clone(),
                    levels: t.effort.iter().cloned().collect(),
                    recent: Some(t.id),
                    ..Choice::default()
                },
            );
        }
    }

    /// The models to offer for an account: what it lists, what the user added
    /// by hand and what the open thread runs on. A model that an old thread
    /// used is not offered for that alone.
    pub fn catalog_for(&self, p: &Profile) -> Vec<Choice> {
        let listed = self.selector.available.get(&p.name);
        let mut entries = listed.cloned().unwrap_or_default();
        // A connection that is gone from OpenCode takes its models with it.
        let gone = |id: &str| {
            p.command == "opencode"
                && listed.is_some_and(|l| {
                    let connection = id.split_once('/').map(|(c, _)| c);
                    !l.is_empty()
                        && !l
                            .iter()
                            .any(|m| m.id.split_once('/').map(|(c, _)| c) == connection)
                })
        };
        // A model the user added belongs to every account of its provider.
        let pool = p.pool();
        let added = self.prefs.custom.iter().take(256);
        for (_, id) in added
            .filter(|(name, _)| name == &p.name || self.pool_of(name).as_ref() == Some(&pool))
            .chain(self.prefs.favorites.iter().filter(|(n, _)| n == &p.name))
            .take(256)
        {
            if p.accepts_model(id) && !gone(id) && !entries.iter().any(|m| m.covers(id)) {
                entries.push(Choice {
                    provider: p.name.clone(),
                    name: omarchycode::names::model_name(id),
                    id: id.clone(),
                    ..Choice::default()
                });
            }
        }
        self.include_saved_model(p, &mut entries);
        if !self.prefs.order.is_empty() {
            let order: std::collections::BTreeMap<_, _> = self
                .prefs
                .order
                .iter()
                .take(256)
                .enumerate()
                .filter(|(_, entry)| entry.0 == p.name)
                .map(|(n, entry)| (entry.1.as_str(), n))
                .collect();
            entries.sort_by_key(|item| order.get(item.id.as_str()).copied().unwrap_or(usize::MAX));
        }
        entries
    }
}
