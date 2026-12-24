//! What each model request of a turn cost in tokens and time, taken from the
//! provider's own stream while it runs. Tokens are the provider's numbers.
//! Times are measured here, between the events the provider sends.
use crate::{Result, Store, statistics::Tokens};
use rusqlite::{Connection, params};
use serde::Serialize;
use std::{collections::BTreeMap, time::Instant};

/// Requests and compactions one turn can record.
const LIMIT: usize = 512;
/// Rows one thread's panel reads.
const ROWS: u32 = 4096;
/// Less time than this between two events measures the pipe, not the model.
const SHORTEST_MS: i64 = 100;

/// One thing a provider's stream says about its model requests.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Meter {
    /// A request reached the model.
    Began(Option<String>),
    /// The model started writing: thinking, text or a tool call.
    Wrote,
    /// The request ended. `timed` is false when the provider ends it only
    /// after running tools, so its length says nothing about the model.
    Ended {
        tokens: Tokens,
        timed: bool,
    },
    /// Tool results went back to the model, so the next request starts now.
    Returned,
    /// The model's context window.
    Window(u64),
    /// How much the first request carried besides the prompt.
    Carried(Carried),
    Compacting,
    Compacted(Compacted),
    /// The provider's estimate of the context after a compaction.
    Holds(u64),
}

/// What a provider said it loaded before the first request.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Carried {
    pub tools: Option<u32>,
    pub servers: Option<u32>,
    pub skills: Option<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Compacted {
    pub cause: Option<String>,
    pub elapsed_ms: Option<i64>,
    pub before: Option<i64>,
    pub after: Option<i64>,
}

/// One saved compaction. `reply` is the answer it happened in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Compaction {
    pub reply: Option<i64>,
    /// Unix seconds.
    pub at: i64,
    #[serde(flatten)]
    pub facts: Compacted,
}

/// One model request. A missing number was not reported.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ModelRequest {
    pub reply: i64,
    pub number: u32,
    pub model: Option<String>,
    /// Unix seconds when it ended.
    pub at: i64,
    pub elapsed_ms: Option<i64>,
    /// From sending to the model's first sign.
    pub first_ms: Option<i64>,
    /// From the first sign to the end.
    pub writing_ms: Option<i64>,
    pub tokens: Tokens,
}

impl ModelRequest {
    /// Everything the model read.
    #[must_use]
    pub fn input(&self) -> u64 {
        self.tokens.processed().saturating_sub(self.tokens.output)
    }
}

/// A reply's measured length and what it left in the context.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ReplyMeter {
    pub elapsed_ms: i64,
    pub first_ms: Option<i64>,
    pub writing_ms: Option<i64>,
    /// Tokens written while `writing_ms` ran.
    pub written: Option<u64>,
    pub context: Option<u64>,
    pub window: Option<u64>,
    pub carried: Carried,
    pub requests: u32,
    pub tokens: Option<Tokens>,
    pub cost_micros: Option<i64>,
}

/// Everything measured in one thread.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Metrics {
    pub replies: BTreeMap<i64, ReplyMeter>,
    pub requests: Vec<ModelRequest>,
    pub compactions: Vec<Compaction>,
}

/// Tokens a second, rounded, from tokens and the time they took to write.
#[must_use]
pub fn speed(tokens: u64, ms: i64) -> Option<u64> {
    let ms = u64::try_from(ms).ok().filter(|ms| *ms > 0)?;
    let half = ms.checked_div(2)?;
    tokens
        .checked_mul(1_000)?
        .checked_add(half)?
        .checked_div(ms)
}

fn since(now: Instant, from: Instant) -> i64 {
    i64::try_from(now.saturating_duration_since(from).as_millis()).unwrap_or(i64::MAX)
}

fn whole(n: u64) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_secs()).ok())
        .unwrap_or_default()
}

/// Listens to one turn.
pub(crate) struct Meters {
    began: Instant,
    /// When the current request was sent.
    sent: Instant,
    first: Option<Instant>,
    model: Option<String>,
    requests: Vec<ModelRequest>,
    compactions: Vec<(i64, Compacted)>,
    compacting: Option<Instant>,
    window: Option<u64>,
    carried: Carried,
}

impl Meters {
    pub fn new(now: Instant) -> Self {
        Self {
            began: now,
            sent: now,
            first: None,
            model: None,
            requests: Vec::new(),
            compactions: Vec::new(),
            compacting: None,
            window: None,
            carried: Carried::default(),
        }
    }

    pub fn observe(&mut self, event: &Meter, now: Instant) {
        match event {
            Meter::Began(model) => {
                self.first = None;
                if model.is_some() {
                    self.model.clone_from(model);
                }
            }
            Meter::Wrote => {
                self.first.get_or_insert(now);
            }
            Meter::Ended { tokens, timed } => self.ended(*tokens, *timed, now),
            Meter::Returned => self.sent = now,
            Meter::Window(size) => self.window = Some(*size),
            Meter::Carried(carried) => self.carried = *carried,
            Meter::Compacting => self.compacting = Some(now),
            Meter::Compacted(facts) => self.compacted(facts, now),
            Meter::Holds(tokens) => self.settle(whole(*tokens)),
        }
    }

    fn ended(&mut self, tokens: Tokens, timed: bool, now: Instant) {
        let first = self.first.take().filter(|_| timed);
        let writing = first
            .map(|at| since(now, at))
            .filter(|ms| *ms >= SHORTEST_MS);
        let request = ModelRequest {
            reply: 0,
            number: u32::try_from(self.requests.len().saturating_add(1)).unwrap_or(u32::MAX),
            model: self.model.clone(),
            at: now_unix(),
            elapsed_ms: timed.then(|| since(now, self.sent)),
            first_ms: first.map(|at| since(at, self.sent)),
            writing_ms: writing,
            tokens,
        };
        self.settle(whole(request.input()));
        if self.requests.len() < LIMIT {
            self.requests.push(request);
        }
        self.sent = now;
    }

    /// The first size seen after a compaction is what it left.
    fn settle(&mut self, tokens: i64) {
        if let Some((_, last)) = self.compactions.last_mut()
            && last.after.is_none()
        {
            last.after = Some(tokens);
        }
    }

    fn compacted(&mut self, facts: &Compacted, now: Instant) {
        let started = self.compacting.take();
        let held = self.requests.last().map(|r| whole(r.tokens.processed()));
        let facts = Compacted {
            cause: facts.cause.clone(),
            elapsed_ms: facts.elapsed_ms.or(started.map(|at| since(now, at))),
            before: facts.before.or(held),
            after: facts.after,
        };
        if self.compactions.len() < LIMIT {
            self.compactions.push((now_unix(), facts));
        }
        self.sent = now;
    }

    /// Keep the turn's numbers with its reply, in the transaction that saves it.
    pub fn save(&self, db: &Connection, thread: i64, message: i64, now: Instant) -> Result<()> {
        let sum = |part: fn(&ModelRequest) -> Option<i64>| {
            self.requests
                .iter()
                .filter_map(part)
                .reduce(i64::saturating_add)
        };
        let context = self.requests.last().map(|r| whole(r.tokens.processed()));
        db.execute(
            "INSERT OR REPLACE INTO reply_metrics(message,elapsed_ms,first_ms,writing_ms,context,
             context_window,tools,servers,skills) VALUES(?,?,?,?,?,?,?,?,?)",
            params![
                message,
                since(now, self.began),
                self.requests.first().and_then(|r| r.first_ms),
                sum(|r| r.writing_ms),
                context,
                self.window.map(whole),
                self.carried.tools,
                self.carried.servers,
                self.carried.skills,
            ],
        )?;
        for r in &self.requests {
            db.execute(
                "INSERT OR REPLACE INTO model_requests(message,number,model,at,elapsed_ms,first_ms,
                 writing_ms,input,cached,cache_write,output,reasoning) VALUES(?,?,?,?,?,?,?,?,?,?,?,?)",
                params![
                    message,
                    r.number,
                    r.model,
                    r.at,
                    r.elapsed_ms,
                    r.first_ms,
                    r.writing_ms,
                    whole(r.tokens.uncached),
                    whole(r.tokens.cached),
                    whole(r.tokens.cache_write),
                    whole(r.tokens.output),
                    whole(r.tokens.reasoning),
                ],
            )?;
        }
        for (at, c) in &self.compactions {
            db.execute(
                "INSERT INTO compactions(thread,message,at,cause,elapsed_ms,before_tokens,after_tokens)
                 VALUES(?,?,?,?,?,?,?)",
                params![thread, message, at, c.cause, c.elapsed_ms, c.before, c.after],
            )?;
        }
        Ok(())
    }
}

fn unsigned(n: Option<i64>) -> Option<u64> {
    n.and_then(|n| u64::try_from(n).ok())
}

const REPLIES: &str = "SELECT m.id,coalesce(x.elapsed_ms,t.elapsed_ms),x.first_ms,x.writing_ms,x.context,x.context_window,
 x.tools,x.servers,x.skills,
 (SELECT count(*) FROM model_requests r WHERE r.message=m.id),
 (SELECT sum(output) FROM model_requests r WHERE r.message=m.id AND r.writing_ms IS NOT NULL),
 u.input,u.cached,u.cache_write,u.output,u.reasoning,u.cost
 FROM messages m LEFT JOIN reply_metrics x ON x.message=m.id
 LEFT JOIN reply_turns t ON t.reply=m.id
 LEFT JOIN (SELECT message,sum(input) input,sum(cached) cached,sum(cache_write) cache_write,
  sum(output) output,sum(reasoning) reasoning,sum(cost_micros) cost FROM reply_usage GROUP BY message) u
  ON u.message=m.id
 WHERE m.thread=?1 AND m.role!='user' AND (x.message IS NOT NULL OR u.message IS NOT NULL OR t.reply IS NOT NULL)
 ORDER BY m.id DESC LIMIT ?2";

fn reply(r: &rusqlite::Row<'_>) -> rusqlite::Result<(i64, ReplyMeter)> {
    let uncached = unsigned(r.get(11)?);
    let part = |at| -> rusqlite::Result<u64> { Ok(unsigned(r.get(at)?).unwrap_or_default()) };
    let tokens = match uncached {
        Some(uncached) => Some(Tokens {
            uncached,
            cached: part(12)?,
            cache_write: part(13)?,
            output: part(14)?,
            reasoning: part(15)?,
        }),
        None => None,
    };
    Ok((
        r.get(0)?,
        ReplyMeter {
            elapsed_ms: r.get::<_, Option<i64>>(1)?.unwrap_or_default(),
            first_ms: r.get(2)?,
            writing_ms: r.get(3)?,
            context: unsigned(r.get(4)?),
            window: unsigned(r.get(5)?),
            carried: Carried {
                tools: r.get(6)?,
                servers: r.get(7)?,
                skills: r.get(8)?,
            },
            requests: r.get(9)?,
            written: unsigned(r.get(10)?),
            tokens,
            cost_micros: r.get(16)?,
        },
    ))
}

fn request(r: &rusqlite::Row<'_>) -> rusqlite::Result<ModelRequest> {
    let part = |at| -> rusqlite::Result<u64> { Ok(unsigned(r.get(at)?).unwrap_or_default()) };
    Ok(ModelRequest {
        reply: r.get(0)?,
        number: r.get(1)?,
        model: r.get(2)?,
        at: r.get(3)?,
        elapsed_ms: r.get(4)?,
        first_ms: r.get(5)?,
        writing_ms: r.get(6)?,
        tokens: Tokens {
            uncached: part(7)?,
            cached: part(8)?,
            cache_write: part(9)?,
            output: part(10)?,
            reasoning: part(11)?,
        },
    })
}

impl Store {
    /// Every measured reply, request and compaction of a thread, oldest first.
    /// # Errors
    /// Returns storage errors.
    pub fn thread_metrics(&self, thread: i64) -> Result<Metrics> {
        let mut db = self.db()?;
        let tx = db.transaction()?;
        let replies = tx
            .prepare(REPLIES)?
            .query_map(params![thread, ROWS], reply)?
            .collect::<rusqlite::Result<_>>()?;
        let mut requests = tx
            .prepare(
                "SELECT r.message,r.number,r.model,r.at,r.elapsed_ms,r.first_ms,r.writing_ms,r.input,
                 r.cached,r.cache_write,r.output,r.reasoning FROM model_requests r
                 JOIN messages m ON m.id=r.message WHERE m.thread=?1
                 ORDER BY r.message DESC,r.number DESC LIMIT ?2",
            )?
            .query_map(params![thread, ROWS], request)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        requests.reverse();
        let mut compactions = tx
            .prepare(
                "SELECT message,at,cause,elapsed_ms,before_tokens,after_tokens FROM compactions
                 WHERE thread=?1 ORDER BY id DESC LIMIT ?2",
            )?
            .query_map(params![thread, ROWS], |r| {
                Ok(Compaction {
                    reply: r.get(0)?,
                    at: r.get(1)?,
                    facts: Compacted {
                        cause: r.get(2)?,
                        elapsed_ms: r.get(3)?,
                        before: r.get(4)?,
                        after: r.get(5)?,
                    },
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        compactions.reverse();
        Ok(Metrics {
            replies,
            requests,
            compactions,
        })
    }
}

#[cfg(test)]
mod tests;
