//! Threads: what there is, what runs, and where each belongs.
use super::Server;
use crate::{
    Result, Target, check,
    organize::Proposal,
    threads::{Facts, Mark, Moved},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    time::{SystemTime, UNIX_EPOCH},
};

const MAX_CHANGES: usize = 200;
const DAY: i64 = 86_400;

pub(crate) fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_secs()).ok())
        .unwrap_or(0)
}

pub(super) fn shorten(text: &str, most: usize) -> String {
    let mut out: String = text.chars().take(most).collect();
    if out.len() < text.len() {
        out.push('…');
    }
    out
}

/// How long ago in words a person would use.
fn ago(seconds: i64) -> String {
    match seconds {
        ..60 => "now".into(),
        60..3600 => format!("{} min ago", seconds.div_euclid(60)),
        3600..DAY => format!("{} h ago", seconds.div_euclid(3600)),
        _ => format!("{} d ago", seconds.div_euclid(DAY)),
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum State {
    #[default]
    Open,
    Running,
    Waiting,
    Unread,
    Pinned,
    Settled,
    Snoozed,
    Archived,
    All,
}

impl State {
    fn holds(self, running: bool, facts: &Facts, now: i64) -> bool {
        match self {
            Self::All => true,
            Self::Open => facts.archived.is_none() && facts.settled.is_none(),
            Self::Running => running,
            Self::Waiting => facts.approval,
            Self::Unread => facts.unread,
            Self::Pinned => facts.pinned.is_some(),
            Self::Settled => facts.settled.is_some(),
            Self::Snoozed => facts.asleep(now),
            Self::Archived => facts.archived.is_some(),
        }
    }
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct List {
    state: State,
    project: Option<i64>,
    query: Option<String>,
    /// Add how each thread began, to sort threads by what they are about.
    with_first_message: bool,
    limit: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Read {
    thread: Option<i64>,
    before: Option<i64>,
    longest: Option<usize>,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Edit {
    thread: Option<i64>,
    title: Option<String>,
    project: Option<i64>,
    /// An empty name takes the thread out of its group.
    group: Option<String>,
    pinned: Option<bool>,
    settled: Option<bool>,
    archived: Option<bool>,
    unread: Option<bool>,
    /// Nothing wakes the thread again.
    snooze_hours: Option<f64>,
    provider: Option<String>,
    model: Option<String>,
    effort: Option<String>,
    fast: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Edits {
    changes: Vec<Edit>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Delete {
    thread: i64,
    title: String,
}

fn row(thread: &crate::Thread, facts: &Facts, now: i64) -> Value {
    let mut out = json!({
        "thread": thread.id, "title": thread.title, "project": thread.project,
        "provider": thread.provider, "status": thread.status,
    });
    let extra = [
        ("model", json!(thread.model)),
        ("effort", json!(thread.effort)),
        ("side_thread_of", json!(thread.parent)),
        (
            "last_active",
            json!(facts.active.map(|at| ago(now.saturating_sub(at)))),
        ),
        ("pull_request", json!(facts.pull)),
    ];
    let flags = [
        ("waits_for_permission", facts.approval),
        ("unread", facts.unread),
        ("pinned", facts.pinned.is_some()),
        ("settled", facts.settled.is_some()),
        ("snoozed", facts.asleep(now)),
        ("archived", facts.archived.is_some()),
    ];
    if let Some(map) = out.as_object_mut() {
        map.extend(
            extra
                .into_iter()
                .filter(|(_, v)| !v.is_null())
                .map(|(k, v)| (k.to_owned(), v)),
        );
        map.extend(
            flags
                .into_iter()
                .filter(|(_, on)| *on)
                .map(|(k, _)| (k.to_owned(), json!(true))),
        );
    }
    out
}

impl Server<'_> {
    /// What a running thread does now, and for how long it has been at it.
    fn doing(&self, id: i64, facts: &Facts, now: i64) -> Result<Value> {
        let tools = self.store.running_tools(id)?;
        let last = tools.as_ref().and_then(|(_, list)| list.last());
        let tool = last.map(|t| format!("{} {}", t.name, t.detail));
        let seconds = facts
            .started
            .map(|at| now.saturating_sub(at.div_euclid(1000)).max(0));
        Ok(json!({
            "running_seconds": seconds,
            "tool_calls": tools.as_ref().map(|(count, _)| count),
            "last_tool": tool.map(|t| shorten(t.trim(), 160)),
        }))
    }

    fn names(&self) -> Result<BTreeMap<i64, String>> {
        let projects = self.store.snapshot()?.projects;
        Ok(projects.into_iter().map(|p| (p.id, p.name)).collect())
    }

    pub(super) fn status(&self) -> Result<Value> {
        let (snapshot, facts, now) = (self.store.snapshot()?, self.store.sidebar()?, now());
        let none = Facts::default();
        let fact = |id: i64| facts.threads.get(&id).unwrap_or(&none);
        let mut running = Vec::new();
        for t in snapshot.threads.iter().filter(|t| t.status == "running") {
            let mut line = row(t, fact(t.id), now);
            if let (Some(map), Value::Object(doing)) =
                (line.as_object_mut(), self.doing(t.id, fact(t.id), now)?)
            {
                map.extend(doing);
            }
            running.push(line);
        }
        let count = |state: State| {
            let holds = |t: &&crate::Thread| state.holds(t.status == "running", fact(t.id), now);
            snapshot.threads.iter().filter(holds).count()
        };
        let here = self
            .here
            .and_then(|id| snapshot.threads.iter().find(|t| t.id == id));
        let project = here.and_then(|t| snapshot.projects.iter().find(|p| p.id == t.project));
        Ok(json!({
            "this_thread": here.map(|t| row(t, fact(t.id), now)),
            "this_project": project,
            "running": running,
            "open_in_window": self.store.layout()?,
            "counts": {
                "threads": snapshot.threads.len(), "open": count(State::Open),
                "waiting": count(State::Waiting), "unread": count(State::Unread),
                "projects": snapshot.projects.len(),
            },
            "agents_may_do": match self.reach()? {
                crate::Reach::Project => "project only",
                crate::Reach::Computer => "everything, and root commands once the person says yes",
                crate::Reach::Sudo => "everything, root included",
            },
        }))
    }

    pub(super) fn list_threads(&self, args: &List) -> Result<Value> {
        let (snapshot, facts, now) = (self.store.snapshot()?, self.store.sidebar()?, now());
        let groups = self.store.groups()?;
        let query = args
            .query
            .as_deref()
            .map(str::trim)
            .filter(|q| !q.is_empty());
        let found = query.map(|q| self.store.find_threads(q)).transpose()?;
        let most = args.limit.unwrap_or(60).clamp(1, 500);
        let none = Facts::default();
        let mut rows = Vec::new();
        let mut left = 0usize;
        for t in &snapshot.threads {
            let fact = facts.threads.get(&t.id).unwrap_or(&none);
            let wanted = args.project.is_none_or(|p| p == t.project)
                && found.as_ref().is_none_or(|ids| ids.contains(&t.id))
                && args.state.holds(t.status == "running", fact, now);
            if !wanted {
                continue;
            }
            if rows.len() >= most {
                left = left.saturating_add(1);
                continue;
            }
            let mut line = row(t, fact, now);
            if let Some(map) = line.as_object_mut() {
                if let Some(group) = groups.get(&t.id) {
                    map.insert("group".into(), json!(group));
                }
                if args.with_first_message {
                    map.insert("began_with".into(), json!(self.began(t.id)?));
                }
            }
            rows.push(line);
        }
        let projects: Vec<Value> = snapshot
            .projects
            .iter()
            .map(|p| json!({"project": p.id, "name": p.name, "folders": p.roots}))
            .collect();
        Ok(json!({"threads": rows, "not_shown": left, "projects": projects}))
    }

    fn began(&self, thread: i64) -> Result<Option<String>> {
        let text: Option<String> = self.store.db()?.query_row(
            "SELECT (SELECT substr(body,1,240) FROM messages WHERE thread=? AND role='user'
              ORDER BY id LIMIT 1)",
            [thread],
            |r| r.get(0),
        )?;
        Ok(text.map(|t| t.split_whitespace().collect::<Vec<_>>().join(" ")))
    }

    pub(super) fn read_thread(&self, args: &Read) -> Result<Value> {
        let id = self.thread(args.thread)?;
        let thread = self.store.thread_by_id(id)?;
        let longest = args.longest.unwrap_or(4_000).clamp(100, 60_000);
        let messages = self.store.messages_before(id, args.before)?;
        let rows: Vec<Value> = messages
            .iter()
            .map(|m| json!({"message": m.id, "role": m.role, "text": shorten(&m.body, longest)}))
            .collect();
        let side: Vec<Value> = self
            .store
            .children(id, None)?
            .iter()
            .map(|c| json!({"thread": c.thread, "provider": c.provider, "status": c.status}))
            .collect();
        Ok(json!({
            "thread": id, "title": thread.title, "status": thread.status,
            "project": self.names()?.get(&thread.project), "messages": rows,
            "side_threads": side, "earlier": messages.first().map(|m| m.id),
        }))
    }

    /// Titles and groups go in as one change that can be undone, where the
    /// thread is idle. A running one is changed by itself.
    pub(super) fn update_threads(&self, edits: Edits) -> Result<Value> {
        let count = edits.changes.len();
        check((1..=MAX_CHANGES).contains(&count), "Give 1 to 200 changes")?;
        let groups = self.store.groups()?;
        let mut plan = Vec::new();
        let mut rows = Vec::new();
        for edit in edits.changes {
            let id = self.thread(edit.thread)?;
            let thread = self.store.thread_by_id(id)?;
            let before = groups.get(&id).cloned().unwrap_or_default();
            let title = edit.title.as_deref().map_or(&*thread.title, str::trim);
            let group = edit.group.as_deref().map_or(&*before, str::trim);
            let labels = title != thread.title || group != before;
            let one =
                thread.status != "running" && !group.is_empty() && title.chars().count() <= 80;
            if labels && one && edit.project.is_none_or(|p| p == thread.project) {
                plan.push(Proposal {
                    id,
                    project: thread.project,
                    before: thread.title.clone(),
                    previous: before.clone(),
                    title: title.to_owned(),
                    group: group.to_owned(),
                });
                rows.push(self.place(&thread, &edit, (None, None))?);
            } else {
                let title = edit.title.as_deref().filter(|t| *t != thread.title);
                let group = edit.group.as_deref();
                rows.push(self.place(&thread, &edit, (title, group))?);
            }
        }
        let undo = !plan.is_empty();
        if undo {
            self.store.organize_apply(&plan)?;
        }
        Ok(json!({"changed": rows, "titles_and_groups_can_be_undone": undo}))
    }

    fn place(
        &self,
        thread: &crate::Thread,
        edit: &Edit,
        (title, group): (Option<&str>, Option<&str>),
    ) -> Result<Value> {
        let id = thread.id;
        let mut out = json!({"thread": id});
        if let Some(title) = title {
            self.store.rename_thread(id, title)?;
        }
        if let Some(project) = edit.project.filter(|p| *p != thread.project) {
            let moved = self.store.move_thread(id, project)?;
            let when = match moved {
                Moved::Now => "now",
                Moved::WhenDone => "when its agent finishes this turn",
            };
            if let Some(map) = out.as_object_mut() {
                map.insert("moves".into(), json!(when));
            }
        }
        if let Some(group) = group {
            let group = Some(group.trim()).filter(|g| !g.is_empty());
            self.store.group_thread(id, group)?;
        }
        self.model(thread, edit)?;
        self.marks(id, edit)?;
        Ok(out)
    }

    fn model(&self, thread: &crate::Thread, edit: &Edit) -> Result<()> {
        let provider = edit.provider.as_deref().unwrap_or(&thread.provider);
        let target = Target {
            project: thread.project,
            thread: Some(thread.id),
            parent: thread.parent,
        };
        if edit.provider.is_some() || edit.model.is_some() || edit.effort.is_some() {
            let kept = |new: &Option<String>, old: &Option<String>| {
                let same = provider == thread.provider;
                new.clone().or_else(|| old.clone().filter(|_| same))
            };
            let model = kept(&edit.model, &thread.model);
            // An effort belongs to its model.
            let effort = if edit.model.is_some() {
                edit.effort.clone()
            } else {
                kept(&edit.effort, &thread.effort)
            };
            self.store
                .configure_model(target, provider, model.as_deref(), effort.as_deref())?;
        }
        if let Some(fast) = edit.fast {
            self.store.set_speed(target, provider, fast)?;
        }
        Ok(())
    }

    fn marks(&self, id: i64, edit: &Edit) -> Result<()> {
        let mut marks = Vec::new();
        marks.extend(edit.settled.map(Mark::Settle));
        marks.extend(edit.pinned.map(Mark::Pin));
        marks.extend(edit.archived.map(Mark::Archive));
        marks.extend(edit.unread.map(Mark::Unread));
        if let Some(hours) = edit.snooze_hours {
            check((0. ..=8_760.).contains(&hours), "Snooze for up to a year")?;
            let seconds = std::time::Duration::from_secs_f64(hours * 3600.).as_secs();
            let at = now().saturating_add(i64::try_from(seconds).unwrap_or(0));
            marks.push(if seconds == 0 {
                Mark::Wake
            } else {
                Mark::Snooze(Some(at))
            });
        }
        for mark in marks {
            self.store.mark_thread(id, mark)?;
        }
        Ok(())
    }

    /// The title has to match, so a wrong number never deletes a conversation.
    pub(super) fn delete_thread(&self, args: &Delete) -> Result<Value> {
        let thread = self.store.thread_by_id(args.thread)?;
        check(
            thread.title == args.title,
            "The title does not match that thread. Read it first: deleting cannot be undone.",
        )?;
        self.store.delete_thread(args.thread)?;
        Ok(json!({"deleted": args.thread, "title": thread.title}))
    }
}
