use super::{
    Model, Result, Scope, Store, Value, check, context, invalid, json, params, program, space,
};
use crate::ActionRevision;
use rusqlite::{Connection, OptionalExtension, Row};

// Host revisions stay disjoint from engine row IDs and exactly representable in JSON.
pub(in crate::brain) const BASE: u64 = 1_000_000_000_000;

pub(super) struct Space {
    project: i64,
    root: String,
    identity: String,
}

#[derive(Default)]
pub(super) struct Record {
    pub revision: u64,
    pub parent: u64,
    pub model: Model,
    pub action: String,
    created: i64,
    source: String,
}

fn read_id(row: &Row<'_>, column: usize) -> rusqlite::Result<u64> {
    let id: i64 = row.get(column)?;
    u64::try_from(id).map_err(|_| rusqlite::Error::IntegralValueOutOfRange(column, id))
}

fn sql_id(id: u64) -> Result<i64> {
    i64::try_from(id).map_err(|_| invalid("Invalid name format revision"))
}

// Older clients deserialize every revision in a folder. Leave them a retired
// model so they can read the history without running or undoing a new format.
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct TitleRecord<T> {
    rules: [(); 0],
    inputs: [(); 0],
    title_v1: T,
}

impl Record {
    fn read(row: &Row<'_>) -> rusqlite::Result<Self> {
        let raw: String = row.get(2)?;
        let action: String = row.get(3)?;
        let model = if action == "name-release" {
            serde_json::from_str::<TitleRecord<Model>>(&raw).map(|r| r.title_v1)
        } else {
            serde_json::from_str(&raw)
        }
        .map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(2, rusqlite::types::Type::Text, Box::new(e))
        })?;
        Ok(Self {
            revision: read_id(row, 0)?,
            parent: read_id(row, 1)?,
            model,
            action,
            created: row.get(4)?,
            source: row.get(5)?,
        })
    }

    pub(super) fn detail(&self) -> Value {
        json!({"name":self.action,"action":self.action,"revision":self.revision,
            "status":self.model.status(),"examples":self.model.examples(),
            "body":{"op":"name","content":self.model.description(),"program":self.model.program()}})
    }

    fn metadata(self) -> ActionRevision {
        ActionRevision {
            action: self.action,
            revision: self.revision,
            status: self.model.status().into(),
            created: Some(self.created),
            source: Some(self.source),
            author: None,
            format: Some(self.model.description()),
        }
    }
}

impl Space {
    pub(super) fn open(db: &Connection, project: i64, root: &str) -> Result<Self> {
        Ok(Self {
            identity: context(db, project, root)?,
            project,
            root: root.into(),
        })
    }

    pub(super) fn latest(&self, db: &Connection, action: &str) -> Result<Record> {
        Ok(db
            .query_row(
                "SELECT revision,parent,model,action,created,source FROM name_formats
             WHERE project=? AND root=? AND identity=? AND action=? ORDER BY revision DESC LIMIT 1",
                params![self.project, self.root, self.identity, action],
                Record::read,
            )
            .optional()?
            .unwrap_or_else(|| Record {
                action: action.into(),
                ..Record::default()
            }))
    }

    pub(super) fn at(&self, db: &Connection, revision: u64) -> Result<Record> {
        db.query_row(
            "SELECT revision,parent,model,action,created,source FROM name_formats
             WHERE project=? AND root=? AND identity=? AND revision=?",
            params![self.project, self.root, self.identity, sql_id(revision)?],
            Record::read,
        )
        .optional()?
        .ok_or_else(|| invalid("Name format not found in this folder"))
    }

    pub(super) fn save(&self, db: &Connection, row: &Record, source: &str) -> Result<u64> {
        let raw = if row.action == "name-release" {
            serde_json::to_string(&TitleRecord {
                rules: [],
                inputs: [],
                title_v1: &row.model,
            })?
        } else {
            serde_json::to_string(&row.model)?
        };
        Ok(db.query_row(
            "INSERT INTO name_formats(revision,project,root,identity,action,parent,model,source)
             SELECT coalesce(max(revision)+1,?),?,?,?,?,?,?,? FROM name_formats RETURNING revision",
            params![
                sql_id(BASE)?,
                self.project,
                self.root,
                self.identity,
                row.action,
                sql_id(row.parent)?,
                raw,
                source
            ],
            |r| read_id(r, 0),
        )?)
    }

    fn list(&self, db: &Connection, history: bool) -> Result<Vec<ActionRevision>> {
        if history {
            let mut stmt = db.prepare(
                "SELECT revision,parent,model,action,created,source FROM name_formats
                 WHERE project=? AND root=? AND identity=? ORDER BY revision DESC LIMIT 512",
            )?;
            let rows = stmt.query_map(
                params![self.project, self.root, self.identity],
                Record::read,
            )?;
            return Ok(rows
                .map(|row| row.map(Record::metadata))
                .collect::<rusqlite::Result<Vec<_>>>()?);
        }
        let mut out = Vec::new();
        for name in program::NAMES {
            let row = self.latest(db, name)?;
            if row.model.status() != "retired" {
                out.push(row.metadata());
            }
        }
        Ok(out)
    }
}

pub(in crate::brain) fn catalog(
    db: &Connection,
    project: i64,
    root: &str,
    history: bool,
) -> Result<Vec<ActionRevision>> {
    Space::open(db, project, root)?.list(db, history)
}

pub(in crate::brain) fn inspect(
    db: &Connection,
    project: i64,
    root: &str,
    item: &ActionRevision,
) -> Result<crate::ActionEvidence> {
    let row = Space::open(db, project, root)?.at(db, item.revision)?;
    check(row.action == item.action, "Name format changed")?;
    Ok(crate::ActionEvidence {
        operation: row.model.description(),
        examples: row.model.examples(),
        reads: Vec::new(),
    })
}

pub(super) fn undo(store: &Store, scope: &Scope, revision: u64) -> Result<Value> {
    store.write(|db| {
        let here = space(db, scope)?;
        let current = here.at(db, revision)?;
        check(
            here.latest(db, &current.action)?.revision == revision
                && current.model.status() != "retired",
            "The name format changed. Review its latest revision.",
        )?;
        let mut prior = if current.parent == 0 {
            Record {
                action: current.action,
                ..Record::default()
            }
        } else {
            here.at(db, current.parent)?
        };
        prior.revision = here.save(db, &prior, "Undo")?;
        Ok(prior.detail())
    })
}
