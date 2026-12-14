use super::{Page, Query, Section, check, fetch, invalid, repository};
use crate::{Result, Store};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub struct LinkedItem {
    pub url: String,
    pub title: String,
    pub status: Option<String>,
    pub checked_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub watch: Option<super::ReviewWatch>,
}

pub(super) struct Location {
    pub(super) repo: String,
    pub(super) number: u64,
    pub(super) section: Section,
}

impl Location {
    pub(super) fn parse(url: &str) -> Result<Self> {
        let bad =
            || invalid("Use a full https://github.com/OWNER/REPO/pull/NUMBER or issues/NUMBER URL");
        let path = url.strip_prefix("https://github.com/").ok_or_else(bad)?;
        let parts: Vec<_> = path.trim_end_matches('/').split('/').take(5).collect();
        let [owner, name, kind, id] = parts.as_slice() else {
            return Err(bad());
        };
        let section = match *kind {
            "pull" => Section::Pr,
            "issues" => Section::Issue,
            _ => return Err(bad()),
        };
        let number = id.parse().map_err(|_| bad())?;
        check(
            number > 0 && id.bytes().all(|b| b.is_ascii_digit()),
            "Invalid GitHub number",
        )?;
        Ok(Self {
            repo: repository(&format!("{owner}/{name}"))?,
            number,
            section,
        })
    }

    pub(super) fn url(&self) -> String {
        let kind = if self.section == Section::Pr {
            "pull"
        } else {
            "issues"
        };
        format!("https://github.com/{}/{kind}/{}", self.repo, self.number)
    }

    fn read(&self, query: Option<Query>) -> Result<Page> {
        let q = query.unwrap_or(Query {
            section: self.section,
            number: self.number,
            ..Query::default()
        });
        q.validate()?;
        check(
            q.number == self.number
                && (q.section == self.section
                    || q.section == Section::Comments
                    || (self.section == Section::Pr && !q.list() && q.section != Section::Issue)),
            "Select a section of the linked item",
        )?;
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?
            .block_on(fetch(self.repo.clone(), q))
    }
}

impl Store {
    /// List a thread's local links without any GitHub request.
    /// # Errors
    /// Requires a valid thread and readable store.
    pub fn github_links(&self, thread: i64) -> Result<Vec<LinkedItem>> {
        self.thread_by_id(thread)?;
        let db = self.db()?;
        let mut stmt = db.prepare(
            "SELECT l.url,l.title,s.status,s.checked_at,w.id,w.stopped,w.failures,w.partial,
             (SELECT notice FROM github_review_events WHERE watch=w.id ORDER BY id DESC LIMIT 1)
             FROM github_links l
             LEFT JOIN github_link_status s USING(thread,url)
             LEFT JOIN github_watches w USING(thread,url)
             WHERE l.thread=? ORDER BY l.rowid DESC LIMIT 256",
        )?;
        let rows = stmt.query_map([thread], |r| {
            Ok(LinkedItem {
                url: r.get(0)?,
                title: r.get(1)?,
                status: r.get(2)?,
                checked_at: r.get(3)?,
                watch: super::ReviewWatch::load(r)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Verify a PR or issue before linking. Unlinking is local and works offline.
    /// # Errors
    /// Rejects unknown threads, invalid GitHub URLs, inaccessible items or a full list.
    pub fn github_link(&self, thread: i64, url: &str, linked: bool) -> Result<()> {
        let item = Location::parse(url)?;
        self.thread_by_id(thread)?;
        let url = item.url();
        if !linked {
            return self.write(|db| {
                db.execute(
                    "UPDATE github_creations SET withdrawn=1 WHERE url=?2
                     AND turn IN (SELECT turn FROM live_turns WHERE thread=?1)",
                    params![thread, url],
                )?;
                db.execute(
                    "DELETE FROM github_links WHERE thread=? AND url=?",
                    params![thread, url],
                )?;
                Ok(())
            });
        }
        self.verify_link(thread, &item, false)
    }

    fn verify_link(&self, thread: i64, item: &Location, created: bool) -> Result<()> {
        let url = item.url();
        let revision = link_revision(&self.db()?, thread, &url)?;
        let page = item.read(None)?;
        let (title, status) = snapshot(&page)?;
        self.write(|db| {
            revision.validate(db, thread, &url)?;
            let n = db.execute(
                "INSERT INTO github_links(thread,url,title)
                SELECT ?1,?2,?3 WHERE (SELECT count(*) FROM github_links WHERE thread=?1 AND url<>?2)<256
                ON CONFLICT(thread,url) DO UPDATE SET title=excluded.title",
                params![thread, url, title],
            )?;
            check(n == 1, "Unlink an item before adding another")?;
            if created && item.section==Section::Pr {
                crate::alerts::claim_created(db,thread,&item.repo,item.number)?;
            }
            remember(db, thread, &url, status)
        })
    }

    /// Read the specific linked item using a fresh request and the current account.
    /// # Errors
    /// Refuses a URL belonging only to a different thread or a mismatched section.
    pub fn github_linked(&self, thread: i64, url: &str, query: Option<Query>) -> Result<Page> {
        let item = Location::parse(url)?;
        let url = item.url();
        let revision = link_revision(&self.db()?, thread, &url)?;
        check(
            revision != Revision::Absent,
            "This thread has no such GitHub link",
        )?;
        let page = item.read(query)?;
        if page.query.section == item.section {
            let (title, status) = snapshot(&page)?;
            self.write(|db| {
                revision.validate(db, thread, &url)?;
                db.execute(
                    "UPDATE github_links SET title=? WHERE thread=? AND url=?",
                    params![title, thread, url],
                )?;
                remember(db, thread, &url, status)
            })?;
        }
        Ok(page)
    }
}

#[derive(PartialEq, Eq)]
pub(super) enum Revision {
    Absent,
    Legacy,
    Current(String),
}

impl Revision {
    pub(super) fn validate(&self, db: &Connection, thread: i64, url: &str) -> Result<()> {
        check(
            *self == link_revision(db, thread, url)?,
            "GitHub link changed while refreshing. Reopen the item",
        )
    }
}

pub(super) fn link_revision(db: &Connection, thread: i64, url: &str) -> Result<Revision> {
    let saved = db
        .query_row(
            "SELECT s.revision FROM github_links l LEFT JOIN github_link_status s USING(thread,url)
         WHERE l.thread=? AND l.url=?",
            params![thread, url],
            |r| r.get::<_, Option<String>>(0),
        )
        .optional()?;
    Ok(match saved {
        None => Revision::Absent,
        Some(None) => Revision::Legacy,
        Some(Some(id)) => Revision::Current(id),
    })
}

pub(super) fn snapshot(page: &Page) -> Result<(String, &str)> {
    let first = page
        .entries
        .first()
        .ok_or_else(|| invalid("Missing GitHub item"))?;
    let status = first
        .status
        .as_deref()
        .ok_or_else(|| invalid("Missing GitHub status"))?;
    check(
        matches!(status, "open" | "closed")
            || (page.query.section == Section::Pr && matches!(status, "draft" | "merged")),
        "Unexpected GitHub status",
    )?;
    Ok((first.title.chars().take(512).collect(), status))
}

pub(super) fn remember(db: &Connection, thread: i64, url: &str, status: &str) -> Result<()> {
    db.execute(
        "INSERT INTO github_link_status(thread,url,status,checked_at,revision)
         VALUES(?,?,?,datetime('now'),hex(randomblob(16)))
         ON CONFLICT(thread,url) DO UPDATE SET status=excluded.status,
         checked_at=excluded.checked_at,revision=excluded.revision",
        params![thread, url, status],
    )?;
    Ok(())
}

impl LinkedItem {
    /// Label the cached observation so offline clients can distinguish it from live state.
    #[must_use]
    pub fn last_checked(&self) -> String {
        let time = match (&self.status, &self.checked_at) {
            (Some(status), Some(stamp)) => format!("{status} · checked {stamp} UTC"),
            _ => "Open to check status".to_owned(),
        };
        self.watch
            .as_ref()
            .map_or_else(|| time.clone(), |w| format!("{} · {time}", w.label()))
    }

    /// Return the section and item number for this stored URL.
    /// # Errors
    /// Rejects malformed links.
    pub fn query(&self) -> Result<Query> {
        let item = Location::parse(&self.url)?;
        Ok(Query {
            section: item.section,
            number: item.number,
            ..Query::default()
        })
    }
}

impl Store {
    /// Link a confirmed issue or PR to its originating thread without retrying publication.
    /// # Errors
    /// Rejects cross-project thread references and failed publication. Link failures
    /// after publication are reported in the receipt.
    pub fn github_publish_for(
        &self,
        target: crate::Target,
        folder: Option<&str>,
        repo: &str,
        action: &super::Publication,
    ) -> Result<serde_json::Value> {
        if let Some(id) = target.thread {
            let thread = self.thread_by_id(id)?;
            check(
                thread.project == target.project
                    && thread
                        .folder
                        .as_deref()
                        .is_none_or(|root| Some(root) == folder),
                "Check the selected project, folder and thread",
            )?;
        }
        let mut receipt = self.github_publish(target.project, folder, repo, action)?;
        let path = match action {
            super::Publication::Pull { .. } => "pull",
            super::Publication::Issue { .. } => "issues",
            _ => return Ok(receipt),
        };
        if let Some(thread) = target.thread {
            let linked = receipt
                .get("number")
                .and_then(serde_json::Value::as_u64)
                .is_some_and(|number| {
                    Location::parse(&format!("https://github.com/{repo}/{path}/{number}"))
                        .and_then(|item| self.verify_link(thread, &item, true))
                        .is_ok()
                });
            if let Some(row) = receipt.as_object_mut() {
                row.insert("linked".into(), serde_json::Value::Bool(linked));
            }
        }
        Ok(receipt)
    }
}
