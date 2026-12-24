use super::{
    Brain, Page, Proposal, Result, Review, STALE, Scope, Source, Store, check, invalid, model,
};
use crate::story::Kind;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;

const MISSING: &str =
    "Choose the latest completed exchange without edits, attachments, quotes or failed tools.";
const PENDING: &str = "Review or discard the current proposal first.";

fn source(db: &Connection, thread: i64) -> Result<Option<Source>> {
    Ok(db
        .query_row(
            "SELECT a.id,q.body,a.body FROM reply_turns t
         JOIN messages q ON q.id=t.prompt JOIN messages a ON a.id=t.reply
         WHERE t.thread=?1 AND q.thread=?1 AND a.thread=?1
         AND a.role='assistant' AND q.role='user' AND q.source IS NULL AND a.source IS NULL
         AND a.id=(SELECT max(id) FROM messages WHERE thread=?1)
         AND length(cast(q.body AS blob)) BETWEEN 1 AND 4096
         AND length(cast(a.body AS blob)) BETWEEN 1 AND 8192
         AND NOT EXISTS(SELECT 1 FROM turn_issues WHERE turn=t.turn)
         AND NOT EXISTS(SELECT 1 FROM attachments WHERE message IN (q.id,a.id))
         AND NOT EXISTS(SELECT 1 FROM message_citations WHERE message IN (q.id,a.id))
         AND NOT EXISTS(SELECT 1 FROM message_versions WHERE message IN (q.id,a.id))",
            [thread],
            |row| {
                Ok(Source {
                    reply: row.get(0)?,
                    prompt: row.get(1)?,
                    answer: row.get(2)?,
                })
            },
        )
        .optional()?)
}

fn fingerprint(scope: &Scope, exchange: &Source, body: &str) -> Result<[u8; 32]> {
    let bytes = serde_json::to_vec(&(scope.thread, &scope.root, &scope.provider, exchange, body))?;
    Ok(*blake3::hash(&bytes).as_bytes())
}

pub(super) fn pending(
    db: &Connection,
    scope: &Scope,
    latest: Option<&Source>,
) -> Result<Option<Review>> {
    let stored: Option<(String, i64, [u8; 32], String)> = db
        .query_row(
            "SELECT ticket,reply,fingerprint,proposal FROM skill_reviews WHERE thread=?",
            [scope.thread],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .optional()?;
    let Some((ticket, reply, hash, body)) = stored else {
        return Ok(None);
    };
    let current = if let Some(last) = latest {
        last.reply == reply && fingerprint(scope, last, &body)? == hash
    } else {
        false
    };
    Ok(Some(Review {
        ticket,
        change: serde_json::from_str(&body)?,
        current,
    }))
}

fn confirm_scope(db: &Connection, scope: &Scope) -> Result<()> {
    let t = Store::stored_thread(db, scope.thread)?;
    let roots = Store::context_roots(db, t.project, scope.thread)?;
    check(
        t.status == "idle" && t.provider == scope.provider && roots.first() == Some(&scope.root),
        STALE,
    )
}

impl Store {
    pub(super) fn skill_page(
        &self,
        scope: &Scope,
        draft: Option<String>,
        notice: String,
    ) -> Result<Page> {
        let db = self.db()?;
        confirm_scope(&db, scope)?;
        let source = source(&db, scope.thread)?;
        let mut pending = pending(&db, scope, source.as_ref())?;
        if let Some(p) = &mut pending
            && p.current
        {
            p.current = self.current_skill(scope, &p.change.name)? == p.change.previous;
        }
        let active = self.skills_for(scope, "")?;
        Ok(Page {
            root: scope.root.clone(),
            source,
            pending,
            active,
            draft,
            notice,
        })
    }

    pub(super) fn propose_skill(
        &self,
        scope: &Scope,
        id: i64,
        update: Option<&(String, u64)>,
    ) -> Result<()> {
        let sample = {
            let db = self.db()?;
            let latest = source(&db, scope.thread)?
                .filter(|s| s.reply == id)
                .ok_or_else(|| invalid(MISSING))?;
            check(pending(&db, scope, Some(&latest))?.is_none(), PENDING)?;
            latest
        };
        let original = update
            .map(|(name, rev)| self.checked_skill(scope, name, *rev))
            .transpose()?;
        let proposal = model::propose(&sample, original)?;
        check(
            self.current_skill(scope, &proposal.name)? == proposal.previous,
            "This skill already exists or changed. Choose Improve on its current revision.",
        )?;
        let body = serde_json::to_string(&proposal)?;
        let digest = fingerprint(scope, &sample, &body)?;
        self.write(|db| {
            confirm_scope(db, scope)?;
            check(source(db, scope.thread)?.as_ref() == Some(&sample), STALE)?;
            let inserted = db.execute(
                "INSERT INTO skill_reviews(thread,reply,fingerprint,proposal) VALUES(?,?,?,?)
                 ON CONFLICT(thread) DO NOTHING",
                params![scope.thread, id, digest, body],
            )?;
            check(inserted == 1, PENDING)
        })
    }

    pub(super) fn approve_skill(&self, scope: &Scope, ticket: &str) -> Result<String> {
        let expected = pending(&self.db()?, scope, None)?
            .filter(|p| p.ticket == ticket)
            .ok_or_else(|| invalid(STALE))?;
        let Proposal {
            name,
            content,
            previous,
            ..
        } = expected.change;
        check(self.current_skill(scope, &name)? == previous, STALE)?;
        let (kind, title) = if previous.is_none() {
            (Kind::SkillCreated, format!("Created skill {name}"))
        } else {
            (Kind::SkillChanged, format!("Changed skill {name}"))
        };
        let saved = content.clone();
        // Serialize against message edits only for the final version check and
        // the engine's conditional write. Inference never runs in this transaction.
        let notice = self.write(|db| {
            confirm_scope(db, scope)?;
            let latest = source(db, scope.thread)?;
            let review = pending(db, scope, latest.as_ref())?
                .filter(|p| p.current && p.ticket == ticket)
                .ok_or_else(|| invalid(STALE))?;
            check(
                review.change.name == name
                    && review.change.content == content
                    && review.change.previous == previous,
                STALE,
            )?;
            let action = Brain::Learn(
                "skill".into(),
                name.clone(),
                content,
                previous.map(|s| s.revision),
            );
            let data = self.brain_in(scope, &action)?;
            let revision = data
                .get("revision")
                .and_then(Value::as_u64)
                .filter(|n| *n > 0)
                .ok_or_else(|| invalid("Missing skill revision"))?;
            check(
                data.get("status").and_then(Value::as_str) == Some("active")
                    && data.get("name").and_then(Value::as_str) == Some(&format!("skill/{name}")),
                "Check the saved skill before retrying",
            )?;
            db.execute(
                "DELETE FROM skill_reviews WHERE thread=? AND ticket=?",
                params![scope.thread, ticket],
            )?;
            Ok(format!("Saved {name} · revision {revision}"))
        })?;
        let _kept = self.tell(scope.thread, kind, &title, &saved);
        Ok(notice)
    }

    pub(super) fn discard_skill(&self, thread: i64, ticket: &str) -> Result<()> {
        let rows = self.change(
            "DELETE FROM skill_reviews WHERE thread=? AND ticket=?",
            params![thread, ticket],
        )?;
        check(rows == 1, STALE)
    }
}
