use super::{Listing, Page, Result, Store, check, invalid};
use rusqlite::{Connection, params};
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub struct SavedView {
    pub id: i64,
    pub revision: i64,
    pub name: String,
    pub listing: Listing,
}

#[derive(Debug, Serialize)]
pub struct ViewList {
    pub repo: String,
    pub views: Vec<SavedView>,
}

pub enum ViewChange {
    List,
    Save(String, Listing),
    Update(i64, i64, String, Listing),
    Remove(i64, i64),
}

#[derive(Serialize)]
#[serde(untagged)]
pub enum Read {
    Page(Page),
    Views(ViewList),
}

impl Read {
    pub(super) fn report(&self) -> String {
        match self {
            Self::Page(page) => page.report(),
            Self::Views(list) => {
                let mut lines = vec![format!(
                    "GitHub · {} · {} saved views",
                    list.repo,
                    list.views.len()
                )];
                for v in list.views.iter().take(50) {
                    let q = v.listing.query;
                    lines.push(format!(
                        "/github view {}   {} · {:?} · {:?} · {:?}   {}",
                        v.id,
                        v.name,
                        q.section,
                        q.state,
                        v.listing.filter.sort,
                        v.listing.filter.text
                    ));
                }
                lines.join("\n")
            }
        }
    }
}

fn validate(name: &str, listing: &Listing) -> Result<()> {
    check(
        !name.trim().is_empty()
            && name.trim() == name
            && name.len() <= 80
            && !name.chars().any(|c| {
                c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
            }),
        "Choose a view name of up to 80 bytes",
    )?;
    check(
        listing.query.list() && listing.query.page == 1,
        "Save the first page of a pull request or issue list",
    )?;
    listing.validate()
}

fn load(db: &Connection, repo: &str) -> Result<Vec<SavedView>> {
    let mut stmt = db.prepare(
        "SELECT id,revision,name,listing FROM github_views WHERE repo=? ORDER BY name LIMIT 51",
    )?;
    let mut rows = stmt.query([repo])?;
    let mut views = Vec::new();
    for _ in 0..51 {
        let Some(row) = rows.next()? else { break };
        let name: String = row.get(2)?;
        let listing = serde_json::from_str(&row.get::<_, String>(3)?)?;
        validate(&name, &listing)?;
        views.push(SavedView {
            id: row.get(0)?,
            revision: row.get(1)?,
            name,
            listing,
        });
    }
    check(
        views.len() <= 50,
        "Remove a saved view before adding another",
    )?;
    Ok(views)
}

impl ViewChange {
    fn apply(&self, db: &Connection, repo: &str) -> Result<()> {
        let unchanged = "This view changed. Reload saved views and try again.";
        if let Self::Remove(id, revision) = self {
            return check(
                db.execute(
                    "DELETE FROM github_views WHERE repo=? AND id=? AND revision=?",
                    params![repo, id, revision],
                )? == 1,
                unchanged,
            );
        }
        let (name, listing, id, revision) = match self {
            Self::Save(name, v) => (name, v, None, 0),
            Self::Update(id, r, name, v) => (name, v, Some(*id), *r),
            _ => return Ok(()),
        };
        validate(name, listing)?;
        let taken: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM github_views WHERE repo=? AND name=? AND id IS NOT ?)",
            params![repo, name, id],
            |r| r.get(0),
        )?;
        check(!taken, "A saved view already has this name")?;
        let json = serde_json::to_string(listing)?;
        if let Some(id) = id {
            check(db.execute("UPDATE github_views SET name=?,listing=?,revision=revision+1 WHERE repo=? AND id=? AND revision=?",params![name,json,repo,id,revision])?==1,unchanged)?;
        } else {
            db.execute(
                "INSERT INTO github_views(repo,name,listing) VALUES(?,?,?)",
                params![repo, name, json],
            )?;
        }
        Ok(())
    }
}

impl Store {
    /// Load or edit local saved views for the current GitHub origin.
    /// # Errors
    /// Rejects stale revisions, name collisions and changes to the selected repository.
    pub fn github_views(
        &self,
        project: i64,
        folder: Option<&str>,
        expected: Option<&str>,
        change: &ViewChange,
    ) -> Result<ViewList> {
        let repo = self.github_repo(project, folder)?;
        check(
            expected.is_none_or(|v| v == repo),
            "GitHub origin changed. Reopen GitHub.",
        )?;
        let views = if matches!(change, ViewChange::List) {
            load(&self.db()?, &repo)?
        } else {
            self.write(|db| {
                change.apply(db, &repo)?;
                load(db, &repo)
            })?
        };
        Ok(ViewList { repo, views })
    }

    /// Read a GitHub page or a local saved view from the CLI or a slash command.
    /// # Errors
    /// Rejects malformed filters and unknown views. Never publishes any changes.
    pub fn github_read(&self, project: i64, folder: Option<&str>, args: &[&str]) -> Result<Read> {
        match args {
            ["views"] => Ok(Read::Views(self.github_views(
                project,
                folder,
                None,
                &ViewChange::List,
            )?)),
            ["view", key, tail @ ..] => {
                let id = key
                    .parse::<i64>()
                    .map_err(|_| invalid("Choose a saved view number"))?;
                let list = self.github_views(project, folder, None, &ViewChange::List)?;
                let mut view = list
                    .views
                    .into_iter()
                    .find(|v| v.id == id)
                    .ok_or_else(|| invalid("No such view for this repository"))?;
                view.listing.query.page = match tail {
                    [] => 1,
                    [page] => page.parse().map_err(|_| invalid("Choose a page number"))?,
                    _ => return Err(invalid("Use view ID [PAGE]")),
                };
                self.github_filtered(project, folder, &view.listing, Some(&list.repo))
                    .map(Read::Page)
            }
            _ => self
                .github_filtered(project, folder, &Listing::parse(args)?, None)
                .map(Read::Page),
        }
    }
}
