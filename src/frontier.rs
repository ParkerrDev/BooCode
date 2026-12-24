//! Notices new models worth knowing about. Every model list and score list
//! the app reads anyway is compared with the models seen before.
use crate::{
    Result, Store,
    notices::{Kind, Place, first, post},
};
use rusqlite::{Connection, OptionalExtension, params};

/// How close to the best score a model must be to count as frontier.
pub const NEAR_TOP: f64 = 3.;
/// The most models read from one list.
const MAX_MODELS: usize = 512;
/// The most models remembered.
const MAX_SEEN: u32 = 8_192;

/// A model as one list names it.
#[derive(Clone, Debug, PartialEq)]
pub struct Sighting {
    pub id: String,
    pub name: String,
    /// Its best Intelligence Index, when measured.
    pub score: Option<f64>,
    /// The provider of an account the user has, when the list is that provider's own.
    pub provider: Option<String>,
    /// The provider lists it first or marks it as its default.
    pub leads: bool,
}

/// Why a new model is worth a notification.
#[derive(Clone, Debug, PartialEq)]
pub enum Reason {
    /// The highest measured score of all models.
    Best(f64),
    /// Within a few points of the best: its score, then the best.
    Near(f64, f64),
    /// The best measured model of a provider the user has.
    Leads(String, f64),
    /// Not measured yet, but its provider lists it first.
    Listed(String),
}

impl Reason {
    #[must_use]
    pub fn text(&self) -> String {
        match self {
            Self::Best(score) => format!("Highest Intelligence Index so far: {score:.1}."),
            Self::Near(score, best) => {
                format!("Intelligence Index {score:.1}. The best model has {best:.1}.")
            }
            Self::Leads(provider, score) => {
                format!("The best {provider} model so far: Intelligence Index {score:.1}.")
            }
            Self::Listed(provider) => {
                format!("{provider} now lists it first. No Intelligence Index yet.")
            }
        }
    }
}

/// One key for the same model across lists: "openai/GPT-6.3 Astra" and
/// "gpt-6-3-astra" are one model.
#[must_use]
pub fn key(id: &str) -> String {
    id.rsplit('/')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .take(200)
        .collect()
}

/// Whether a new model is frontier, against the best score overall and the
/// best score its provider had before.
#[must_use]
pub fn judge(model: &Sighting, best: Option<f64>, provider_best: Option<f64>) -> Option<Reason> {
    let Some(score) = model.score.filter(|s| s.is_finite() && *s > 0.) else {
        return model
            .provider
            .clone()
            .filter(|_| model.leads)
            .map(Reason::Listed);
    };
    match best {
        None => return Some(Reason::Best(score)),
        Some(best) if score >= best => return Some(Reason::Best(score)),
        Some(best) if score >= best - NEAR_TOP => return Some(Reason::Near(score, best)),
        Some(_) => (),
    }
    model
        .provider
        .clone()
        .filter(|_| provider_best.is_none_or(|old| score > old))
        .map(|p| Reason::Leads(p, score))
}

fn known(db: &Connection, model: &str) -> Result<Option<bool>> {
    Ok(db
        .query_row(
            "SELECT announced FROM seen_models WHERE model=?",
            [model],
            |r| r.get(0),
        )
        .optional()?)
}

fn remember(db: &Connection, model: &str, announced: bool) -> Result<()> {
    db.execute(
        "INSERT INTO seen_models(model,announced) VALUES(?1,?2)
         ON CONFLICT(model) DO UPDATE SET announced=max(announced,excluded.announced)",
        params![model, announced],
    )?;
    Ok(())
}

fn highest<'a>(models: impl Iterator<Item = &'a Sighting>) -> Option<f64> {
    models.filter_map(|m| m.score).reduce(f64::max)
}

impl Store {
    /// Compare one list with the models seen before, remember it, and post a
    /// notice for each new frontier model. `best` is the top score of all
    /// models. The first read of a source only fills the set.
    ///
    /// Returns the title and text of each notice posted, for the desktop.
    /// # Errors
    /// Reports storage errors. Nothing is remembered then, so it retries.
    pub fn sight_models(
        &self,
        source: &str,
        models: &[Sighting],
        best: Option<f64>,
    ) -> Result<Vec<(String, String)>> {
        let rows: Vec<(String, &Sighting)> = models
            .iter()
            .take(MAX_MODELS)
            .map(|m| (key(&m.id), m))
            .filter(|(key, _)| !key.trim_matches('-').is_empty())
            .collect();
        if rows.is_empty() || !self.unsettled(source, &rows)? {
            return Ok(Vec::new());
        }
        self.write(|db| {
            let seeding = first(db, &format!("seeded:{source}"))?;
            if seeding {
                for (key, _) in &rows {
                    remember(db, key, true)?;
                }
                return Ok(Vec::new());
            }
            let before = rows
                .iter()
                .map(|(key, _)| known(db, key))
                .collect::<Result<Vec<_>>>()?;
            let old = rows.iter().zip(&before).filter(|(_, b)| b.is_some());
            let previous = highest(old.map(|((_, model), _)| *model));
            let mut posted = Vec::new();
            for ((key, model), seen) in rows.iter().zip(&before) {
                if *seen == Some(true) || known(db, key)? == Some(true) {
                    continue;
                }
                let reason = judge(model, best, previous);
                remember(db, key, reason.is_some())?;
                if let Some(reason) = reason.filter(|_| posted.len() < 4) {
                    let title = format!("{} is available", model.name);
                    let body = reason.text();
                    post(db, Kind::Model, (&title, &body), &Place::Models)?;
                    posted.push((title, body));
                }
            }
            db.execute(
                "DELETE FROM seen_models WHERE model NOT IN
                 (SELECT model FROM seen_models ORDER BY at DESC,rowid DESC LIMIT ?)",
                [MAX_SEEN],
            )?;
            Ok(posted)
        })
    }

    /// Whether a list could change anything. Most reads end here, without a write.
    fn unsettled(&self, source: &str, rows: &[(String, &Sighting)]) -> Result<bool> {
        let db = self.db()?;
        let seeded: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM notice_marks WHERE mark=?)",
            [format!("seeded:{source}")],
            |r| r.get(0),
        )?;
        if !seeded {
            return Ok(true);
        }
        for (key, model) in rows {
            match known(&db, key)? {
                None => return Ok(true),
                // Known but not announced: a score since may lift it.
                Some(false) if model.score.is_some() || model.leads => return Ok(true),
                Some(_) => (),
            }
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(id: &str, score: Option<f64>) -> Sighting {
        Sighting {
            id: id.into(),
            name: id.to_uppercase(),
            score,
            provider: None,
            leads: false,
        }
    }

    #[test]
    fn the_same_model_has_one_key_in_every_list() {
        assert_eq!(key("openai/GPT-6.3 Astra"), key("gpt-6-3-astra"));
        assert_ne!(key("gpt-6-3-astra"), key("gpt-6-3"));
    }

    #[test]
    fn frontier_means_near_the_top_or_a_providers_new_best() {
        let mut m = model("new", Some(60.));
        assert_eq!(judge(&m, Some(59.), None), Some(Reason::Best(60.)));
        assert_eq!(judge(&m, Some(62.), None), Some(Reason::Near(60., 62.)));
        assert_eq!(judge(&m, Some(70.), None), None);
        m.provider = Some("Codex".into());
        assert_eq!(judge(&m, Some(70.), Some(61.)), None);
        assert_eq!(
            judge(&m, Some(70.), Some(55.)),
            Some(Reason::Leads("Codex".into(), 60.))
        );
        m.score = None;
        assert_eq!(judge(&m, Some(70.), Some(55.)), None);
        m.leads = true;
        assert_eq!(
            judge(&m, Some(70.), Some(55.)),
            Some(Reason::Listed("Codex".into()))
        );
    }

    #[test]
    fn the_first_list_seeds_and_a_new_top_model_notifies_once() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path())?;
        let old = [model("alpha", Some(60.)), model("beta", Some(40.))];
        assert_eq!(store.sight_models("scores", &old, Some(60.))?.len(), 0);
        assert_eq!(store.notices()?.len(), 0, "the first run is quiet");
        let mut next = old.to_vec();
        next.push(model("gamma", Some(64.)));
        next.push(model("small", Some(12.)));
        let posted = store.sight_models("scores", &next, Some(64.))?;
        assert_eq!(posted.len(), 1);
        assert_eq!(
            posted.first().map(|p| p.0.as_str()),
            Some("GAMMA is available")
        );
        assert_eq!(store.sight_models("scores", &next, Some(64.))?.len(), 0);
        // Another list naming the same model stays quiet too.
        store.sight_models("list:codex", &[model("alpha", None)], Some(64.))?;
        let again = [model("alpha", None), model("x/Gamma", Some(64.))];
        assert_eq!(
            store.sight_models("list:codex", &again, Some(64.))?.len(),
            0
        );
        assert_eq!(store.notices()?.len(), 1);
        Ok(())
    }

    #[test]
    fn an_unmeasured_model_notifies_when_its_score_arrives() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path())?;
        store.sight_models("list:codex", &[model("alpha", Some(60.))], Some(60.))?;
        let mut rows = vec![model("alpha", Some(60.)), model("delta", None)];
        assert_eq!(store.sight_models("list:codex", &rows, Some(60.))?.len(), 0);
        if let Some(row) = rows.last_mut() {
            row.score = Some(61.);
        }
        assert_eq!(store.sight_models("list:codex", &rows, Some(61.))?.len(), 1);
        Ok(())
    }
}
