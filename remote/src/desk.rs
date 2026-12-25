//! What the phone app shows besides conversations: where threads stand, usage,
//! pull requests, task lists and models.
use crate::{
    Shared,
    api::{blocking, ours},
    pocket::{
        Act, Choose, Desk, Fact, Flag, Limits, Model, Organize, Pull, Pulls, Quota, Share, Speed,
        Spend, Task, TaskChange, TaskEdit, Usage,
    },
};
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use omarchycode::{
    Profile, Result, Snapshot, Store, Target,
    choices::{self, Choice},
    github::forge::{Item, Kind, Phase, Rollup, Scope, Verdict},
    quota,
    statistics::Range,
    tasks::{By, Edit, New, Place, State as Progress},
    threads::Mark,
};
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::Mutex,
    time::{Duration, Instant, SystemTime},
};

type Reply<T> = std::result::Result<Json<T>, StatusCode>;

/// Models are listed by running the provider's tool, so a list is kept a while.
const KEPT: Duration = Duration::from_mins(10);
/// How long the phone waits for a slow provider before it sees the others.
const PATIENCE: Duration = Duration::from_secs(3);

fn now() -> i64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .ok()
        .and_then(|t| i64::try_from(t.as_secs()).ok())
        .unwrap_or_default()
}

fn first_line(body: &str) -> String {
    let line = body.lines().find(|l| !l.trim().is_empty());
    line.unwrap_or_default().trim().chars().take(160).collect()
}

fn fact(f: omarchycode::threads::Facts, now: i64) -> Fact {
    let flags = [
        (Flag::Settled, f.settled.is_some()),
        (Flag::Archived, f.archived.is_some()),
        (Flag::Asleep, f.asleep(now)),
        (Flag::Unread, f.unread),
        (Flag::Approval, f.approval),
        (Flag::Blank, f.blank),
    ];
    Fact {
        flags: flags
            .into_iter()
            .filter(|(_, on)| *on)
            .map(|(f, _)| f)
            .collect(),
        active: f.active,
        issues: f.issues,
        pull: f.pull,
        ..Fact::default()
    }
}

fn facts(store: &Store, data: &Snapshot, now: i64) -> Result<BTreeMap<i64, Fact>> {
    let bar = store.sidebar()?;
    // A copy is for the person at this computer, not for its phones.
    let copies = store.copies()?.threads;
    let all = bar.threads.into_iter();
    let all = all.filter(|(id, _)| !copies.contains_key(id));
    let mut facts: BTreeMap<i64, Fact> = all.map(|(id, f)| (id, fact(f, now))).collect();
    for (id, body) in store.troubles()? {
        if let Some(fact) = facts.get_mut(&id) {
            if omarchycode::fallback::limit(&body, now).is_some() {
                fact.flags.insert(Flag::Limited);
            }
            fact.trouble = Some(first_line(&body));
        }
    }
    for (id, list) in store.task_lists()? {
        if let Some(fact) = facts.get_mut(&id) {
            let done = list.iter().filter(|t| t.state == Progress::Done).count();
            fact.done = u32::try_from(done).unwrap_or(u32::MAX);
            fact.tasks = u32::try_from(list.len()).unwrap_or(u32::MAX);
        }
    }
    let roots: BTreeMap<i64, &String> = data
        .projects
        .iter()
        .filter_map(|p| Some((p.id, p.roots.first()?)))
        .collect();
    for thread in &data.threads {
        let Some(fact) = facts.get_mut(&thread.id) else {
            continue;
        };
        fact.model = thread.model.as_deref().map(omarchycode::names::model_name);
        let folder = thread.folder.as_ref();
        fact.branch = folder
            .or(roots.get(&thread.project).copied())
            .and_then(|root| bar.places.get(root))
            .map(|place| place.branch.chars().take(120).collect());
    }
    Ok(facts)
}

/// Where every thread stands, for the list on the phone's first page.
pub(crate) fn desk(store: &Store, data: &Snapshot) -> Result<Desk> {
    let now = now();
    let commands = store
        .profiles()?
        .into_iter()
        .map(|p| {
            let command = if p.web_chat() { "codex" } else { &p.command };
            let tool = command.rsplit('/').next().unwrap_or_default().to_owned();
            (p.name, tool)
        })
        .collect();
    let loose = data.projects.iter().find(|p| store.is_scratch(p));
    Ok(Desk {
        computer: crate::phone::computer().unwrap_or_default(),
        addresses: crate::phone::addresses(),
        now,
        threads: facts(store, data, now)?,
        commands,
        loose: loose.map(|p| p.id),
        chats: store.loose_projects(&data.projects),
    })
}

fn quota(pool: &quota::Pool<'_>, now: i64) -> Quota {
    let evens: Vec<f64> = pool
        .members
        .iter()
        .filter_map(|m| quota::even_left(m.window, now))
        .collect();
    let count = u32::try_from(evens.len()).unwrap_or(u32::MAX);
    let all = f64::from(u32::try_from(pool.members.len()).unwrap_or(1).max(1));
    // The account whose window ends first gives its spent part back.
    let returns = pool
        .members
        .iter()
        .filter(|m| m.window.used > 0.)
        .filter_map(|m| Some((quota::seconds_left(m.window, now)?, m)))
        .min_by_key(|(seconds, _)| *seconds)
        .and_then(|(_, m)| {
            let gain = (m.window.used / all).round();
            Some((gain, quota::resets_in(m.window, now)?))
        });
    Quota {
        label: pool.label.to_owned(),
        left: pool.remaining(),
        even: (count > 0).then(|| (evens.iter().sum::<f64>() / f64::from(count)).round()),
        speed: pool.pace(now).map(|p| match p {
            quota::Pace::Ahead => Speed::Ahead,
            quota::Pace::On => Speed::Even,
            quota::Pace::Under => Speed::Under,
        }),
        returns,
        accounts: pool
            .members
            .iter()
            .map(|m| Share {
                name: m.account.name.clone(),
                left: quota::left(m.window).round(),
                resets: quota::resets_in(m.window, now),
            })
            .collect(),
    }
}

fn limits(store: &Store, now: i64) -> Result<Vec<Limits>> {
    let (chatgpt, others) = (store.codex_usage()?, store.other_usage()?);
    let groups = quota::groups(
        (&chatgpt, &others),
        &store.snapshot()?.providers,
        &store.profiles()?,
    );
    Ok(groups
        .iter()
        .map(|group| Limits {
            title: group.title.clone(),
            command: group.accounts.first().map_or_default(|a| a.command.clone()),
            note: group.accounts.first().map_or_default(|a| a.status.clone()),
            credits: group.credits(),
            quotas: quota::pools(&group.accounts)
                .iter()
                .map(|p| quota(p, now))
                .collect(),
        })
        .collect())
}

fn spending(store: &Store, range: Range, now: i64) -> Result<Usage> {
    let report = store.usage_statistics(range, now)?;
    let mut usage = Usage {
        limits: limits(store, now)?,
        threads: report.threads,
        replies: report.replies,
        ..Usage::default()
    };
    for p in &report.providers {
        usage.fresh = usage.fresh.saturating_add(p.tokens.uncached);
        usage.cached = usage.cached.saturating_add(p.tokens.cached);
        usage.output = usage.output.saturating_add(p.tokens.output);
        usage.unpriced = usage.unpriced.saturating_add(p.unpriced);
        usage.spend.push(Spend {
            command: p.harness.clone(),
            threads: p.threads,
            tokens: p.tokens.processed(),
            cost: p.cost_usd,
            series: p.series.iter().map(|x| (x.tokens, x.cost_usd)).collect(),
        });
    }
    usage.periods = report.periods;
    Ok(usage)
}

pub async fn usage(State(state): State<Shared>, Path(range): Path<String>) -> Reply<Usage> {
    let range = match range.as_str() {
        "day" => Range::Day,
        "week" => Range::Week,
        "month" => Range::Month,
        "quarter" => Range::Quarter,
        _ => return Err(StatusCode::NOT_FOUND),
    };
    blocking(&state, move |store| spending(&store, range, now()))
        .await
        .map(Json)
}

fn pull(item: Item) -> Pull {
    Pull {
        repo: item.repo,
        number: item.number,
        title: item.title,
        url: item.url,
        author: item.author.map_or_default(|a| a.login),
        state: match item.phase {
            Phase::Open => "open",
            Phase::Draft => "draft",
            Phase::Merged => "merged",
            _ => "closed",
        }
        .into(),
        labels: item.labels.into_iter().map(|l| (l.name, l.color)).collect(),
        updated: item.updated,
        added: item.added,
        removed: item.removed,
        checks: item.checks.map(|c| {
            match c {
                Rollup::Passing => "passing",
                Rollup::Failing => "failing",
                Rollup::Pending => "pending",
            }
            .into()
        }),
        verdict: item.verdict.map(|v| {
            match v {
                Verdict::Approved => "approved",
                Verdict::ChangesRequested => "changes",
                Verdict::ReviewRequired => "required",
            }
            .into()
        }),
    }
}

pub async fn pulls(State(state): State<Shared>) -> Reply<Pulls> {
    blocking(&state, |store| {
        Ok::<_, omarchycode::Error>(match store.forge_board(&Scope::new(Kind::Pull), None) {
            Ok(board) => Pulls {
                total: board.total,
                rows: board.rows.into_iter().map(pull).collect(),
                now: now(),
                note: None,
            },
            Err(trouble) => Pulls {
                note: Some(trouble.to_string()),
                ..Pulls::default()
            },
        })
    })
    .await
    .map(Json)
}

fn list(store: &Store, thread: i64) -> Result<Vec<Task>> {
    let all = store.task_lists()?.remove(&thread).unwrap_or_default();
    Ok(all
        .into_iter()
        .map(|t| Task {
            id: t.id,
            title: t.title,
            state: t.state.word().into(),
            detail: t.detail,
        })
        .collect())
}

pub async fn tasks(State(state): State<Shared>, Path(id): Path<i64>) -> Reply<Vec<Task>> {
    ours(&state, id).await?;
    blocking(&state, move |store| list(&store, id))
        .await
        .map(Json)
}

pub async fn change_tasks(
    State(state): State<Shared>,
    Json(input): Json<TaskEdit>,
) -> Reply<Vec<Task>> {
    ours(&state, input.thread).await?;
    blocking(&state, move |store| {
        let edit = |edit: Edit| store.edit_tasks(&[edit], By::Person);
        match input.change {
            TaskChange::Add(title) => {
                let new = New {
                    title,
                    ..New::default()
                };
                store
                    .add_tasks(Place::Thread(input.thread), &[new], By::Person)
                    .map(drop)
            }
            TaskChange::Done(id, done) => edit(Edit {
                id,
                state: Some(if done { Progress::Done } else { Progress::Todo }),
                ..Edit::default()
            }),
            TaskChange::Remove(id) => edit(Edit {
                id,
                remove: true,
                ..Edit::default()
            }),
        }?;
        list(&store, input.thread)
    })
    .await
    .map(Json)
}

pub async fn organize(State(state): State<Shared>, Json(input): Json<Organize>) -> Reply<()> {
    let id = input.id;
    ours(&state, id).await?;
    blocking(&state, move |store| {
        let mark = match input.act {
            Act::Settle(on) => Mark::Settle(on),
            Act::Archive(on) => Mark::Archive(on),
            Act::Unread(on) => Mark::Unread(on),
            Act::Snooze(until) => Mark::Snooze(until),
            Act::Wake => Mark::Wake,
            Act::Rename(title) => return store.rename_thread(id, &title),
            Act::Delete => return store.delete_thread(id),
            Act::Stop => return store.stop_thread(id),
        };
        store.mark_thread(id, mark).map(drop)
    })
    .await
    .map(Json)
}

/// What a provider's tool said last, and when it was asked.
struct Heard {
    asked: Instant,
    list: Option<Vec<Choice>>,
}

type Heards = Mutex<BTreeMap<(PathBuf, String), Heard>>;

static HEARD: Heards = Mutex::new(BTreeMap::new());

/// Ask a provider's tool for its models, unless it was asked lately. The last
/// list stays until the new one is here.
fn listen(key: (PathBuf, String), profile: &Profile) {
    let Ok(mut heard) = HEARD.lock() else { return };
    if heard.get(&key).is_some_and(|h| h.asked.elapsed() < KEPT) {
        return;
    }
    let asked = Instant::now();
    let list = heard.remove(&key).and_then(|h| h.list);
    heard.insert(key.clone(), Heard { asked, list });
    drop(heard);
    let profile = profile.clone();
    std::thread::spawn(move || {
        let found = choices::discover(&profile);
        if let Ok(mut heard) = HEARD.lock()
            && let Some(entry) = heard.get_mut(&key)
        {
            match found {
                Ok(list) => entry.list = Some(list),
                Err(_) => entry.list = Some(entry.list.take().unwrap_or_default()),
            }
        }
    });
}

/// The models of providers whose tool has to run. One that takes too long is
/// left out and is there the next time.
fn heard(store: &Store, profiles: &[&Profile]) -> BTreeMap<String, Vec<Choice>> {
    let key = |p: &Profile| (store.directory().to_owned(), p.name.clone());
    for profile in profiles {
        listen(key(profile), profile);
    }
    let start = Instant::now();
    loop {
        let found: BTreeMap<_, _> = HEARD.lock().map_or_else(
            |_| BTreeMap::new(),
            |heard| {
                let list = |p: &&Profile| Some((p.name.clone(), heard.get(&key(p))?.list.clone()?));
                profiles.iter().copied().filter_map(|p| list(&p)).collect()
            },
        );
        if found.len() >= profiles.len() || start.elapsed() > PATIENCE {
            return found;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}

fn offered(store: &Store) -> Result<Vec<Model>> {
    let profiles = store.profiles()?;
    omarchycode::manifest::load(store.directory());
    let mut lists = choices::read(&profiles);
    let slow: Vec<_> = profiles
        .iter()
        .take(32)
        .filter(|p| !lists.contains_key(&p.name))
        .filter(|p| matches!(p.command.as_str(), "agy" | "grok" | "opencode"))
        .collect();
    lists.extend(heard(store, &slow));
    let prefs = store.interface()?.value.models;
    let mut models = Vec::new();
    for profile in profiles.iter().take(32) {
        let list = lists.remove(&profile.name).unwrap_or_default();
        for m in list.into_iter().take(256) {
            let key = m.key();
            let favorite = prefs.favorites.contains(&key);
            if prefs.hidden.contains(&key) || (m.legacy && !favorite) {
                continue;
            }
            models.push(Model {
                levels: m.options().to_vec(),
                level: m.default.clone(),
                name: m.display().0.to_owned(),
                provider: m.provider,
                id: m.id,
                favorite,
            });
        }
    }
    Ok(models)
}

pub async fn models(State(state): State<Shared>) -> Reply<Vec<Model>> {
    blocking(&state, |store| offered(&store)).await.map(Json)
}

pub async fn choose(State(state): State<Shared>, Json(input): Json<Choose>) -> Reply<i64> {
    if let Some(thread) = input.thread {
        ours(&state, thread).await?;
    }
    blocking(&state, move |store| {
        let target = Target {
            project: input.project,
            thread: input.thread,
            parent: None,
        };
        let model = input.model.as_deref();
        let level = input.level.as_deref();
        // A variant that is part of the model's name travels as the name.
        let known = model.and_then(|id| {
            let profile = store.profiles().ok()?;
            let profile = profile.iter().find(|p| p.name == input.provider)?;
            matches!(profile.command.as_str(), "agy" | "opencode").then(|| {
                let mark = if profile.command == "agy" { '-' } else { '#' };
                level.map_or_else(|| id.to_owned(), |l| format!("{id}{mark}{l}"))
            })
        });
        let (model, level) = match &known {
            Some(id) => (Some(id.as_str()), None),
            None => (model, level),
        };
        store.configure_model(target, &input.provider, model, level)
    })
    .await
    .map(Json)
}
