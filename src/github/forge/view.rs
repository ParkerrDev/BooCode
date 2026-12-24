//! Saved views of the list pages. They share `github_views` with the
//! repository views: `@pulls` and `@issues` can never be repository names.
use super::{board::Scope, item::Kind};
use crate::{Result, Store, check};
use rusqlite::params;

const VIEWS: usize = 50;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedPage {
    pub id: i64,
    pub name: String,
    pub scope: Scope,
}

fn page(kind: Kind) -> &'static str {
    match kind {
        Kind::Pull => "@pulls",
        Kind::Issue => "@issues",
    }
}

impl Store {
    /// # Errors
    /// Requires a readable workspace.
    pub fn forge_views(&self, kind: Kind) -> Result<Vec<SavedPage>> {
        let db = self.db()?;
        let mut stmt = db.prepare(
            "SELECT id,name,listing FROM github_views WHERE repo=? ORDER BY name LIMIT 50",
        )?;
        let rows = stmt.query_map([page(kind)], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get::<_, String>(2)?))
        })?;
        let mut views = Vec::new();
        for row in rows.take(VIEWS) {
            let (id, name, listing) = row?;
            // A view from a newer version with choices this one lacks is not shown.
            if let Ok(scope) = serde_json::from_str(&listing) {
                views.push(SavedPage { id, name, scope });
            }
        }
        Ok(views)
    }

    /// Save the current choices under a name, replacing the view that has it.
    /// # Errors
    /// Rejects an empty or long name and more than 50 views.
    pub fn forge_save_view(&self, name: &str, scope: &Scope) -> Result<()> {
        let name = name.trim();
        check(
            !name.is_empty() && name.len() <= 80 && !name.chars().any(char::is_control),
            "Choose a view name of up to 80 bytes",
        )?;
        let listing = serde_json::to_string(scope)?;
        let repo = page(scope.kind);
        self.write(|db| {
            let others: i64 = db.query_row(
                "SELECT count(*) FROM github_views WHERE repo=? AND name<>?",
                params![repo, name],
                |r| r.get(0),
            )?;
            check(others < 50, "Remove a saved view before adding another")?;
            db.execute(
                "INSERT INTO github_views(repo,name,listing) VALUES(?,?,?)
                 ON CONFLICT(repo,name) DO UPDATE SET listing=excluded.listing,revision=revision+1",
                params![repo, name, listing],
            )?;
            Ok(())
        })
    }

    /// # Errors
    /// Requires a writable workspace.
    pub fn forge_remove_view(&self, kind: Kind, id: i64) -> Result<()> {
        self.write(|db| {
            db.execute(
                "DELETE FROM github_views WHERE repo=? AND id=?",
                params![page(kind), id],
            )?;
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        Store,
        github::forge::{Kind, Scope, Standing},
    };
    use anyhow::{Result, bail};

    #[test]
    fn views_stay_with_their_page() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path())?;
        let mut scope = Scope::new(Kind::Pull);
        store.forge_save_view(" Mine ", &scope)?;
        scope.standing = Standing::Merged;
        store.forge_save_view("mine", &scope)?;
        store.forge_save_view("Mine", &Scope::new(Kind::Issue))?;
        let pulls = store.forge_views(Kind::Pull)?;
        let [view] = pulls.as_slice() else {
            bail!("{} views", pulls.len())
        };
        assert_eq!(view.scope.standing, Standing::Merged);
        assert!(store.forge_save_view("  ", &scope).is_err());
        store.forge_remove_view(Kind::Issue, view.id)?;
        assert_eq!(store.forge_views(Kind::Pull)?.len(), 1);
        store.forge_remove_view(Kind::Pull, view.id)?;
        assert_eq!(store.forge_views(Kind::Pull)?, []);
        assert_eq!(store.forge_views(Kind::Issue)?.len(), 1);
        Ok(())
    }
}
