use std::{
    collections::BTreeMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

use axum::http::StatusCode;
use tokio::{sync::oneshot, task};

use crate::{Shared, live::Activity};

const MAX_JOBS: usize = 4;

struct Job {
    cancel: Arc<AtomicBool>,
    turn: Option<String>,
    activity: Activity,
}

#[derive(Default)]
pub struct Jobs(Mutex<BTreeMap<i64, Job>>);

impl Jobs {
    fn reserve(&self, id: i64) -> Result<Arc<AtomicBool>, StatusCode> {
        let mut jobs = self
            .0
            .lock()
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        if jobs.contains_key(&id) {
            return Err(StatusCode::CONFLICT);
        }
        if jobs.len() >= MAX_JOBS {
            return Err(StatusCode::TOO_MANY_REQUESTS);
        }
        let cancel = Arc::new(AtomicBool::new(false));
        jobs.insert(
            id,
            Job {
                cancel: cancel.clone(),
                turn: None,
                activity: Activity::default(),
            },
        );
        Ok(cancel)
    }

    pub(crate) fn owns(&self, id: i64, turn: &str) -> Result<bool, StatusCode> {
        let jobs = self
            .0
            .lock()
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        Ok(jobs.get(&id).and_then(|job| job.turn.as_deref()) == Some(turn))
    }

    pub(crate) fn activity(&self, id: i64, turn: &str) -> Result<Option<Activity>, StatusCode> {
        let jobs = self
            .0
            .lock()
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        Ok(jobs
            .get(&id)
            .filter(|j| j.turn.as_deref() == Some(turn))
            .map(|j| j.activity.clone()))
    }

    pub(crate) fn reviews(&self) -> Result<Vec<i64>, StatusCode> {
        let jobs = self
            .0
            .lock()
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        Ok(jobs
            .iter()
            .take(MAX_JOBS)
            .filter(|(_, job)| job.activity.review.is_some())
            .map(|(id, _)| *id)
            .collect())
    }

    pub(crate) fn answered(&self, id: i64, ticket: &str) {
        if let Ok(mut jobs) = self.0.lock()
            && let Some(job) = jobs.get_mut(&id)
            && job
                .activity
                .review
                .as_ref()
                .is_some_and(|r| r.ticket == ticket)
        {
            job.activity.review = None;
            job.activity.waiting = false;
        }
    }

    pub(super) fn observe(&self, id: i64, event: omarchycode::Output<'_>, review_tools: bool) {
        if let Ok(mut jobs) = self.0.lock()
            && let Some(job) = jobs.get_mut(&id)
        {
            job.activity.observe(event, review_tools);
        }
    }

    /// # Errors
    /// Signals a poisoned job registry during shutdown.
    pub fn stop_all(&self) -> std::io::Result<()> {
        let jobs = self
            .0
            .lock()
            .map_err(|_| std::io::Error::other("Cannot stop active runs"))?;
        for job in jobs.values().take(MAX_JOBS) {
            job.cancel.store(true, Ordering::Release);
        }
        Ok(())
    }
}

pub(super) enum Files {
    Drafts(Vec<omarchycode::DraftFile>),
    Uploads(Vec<(String, axum::body::Bytes)>),
}

pub(super) async fn start(
    state: Shared,
    id: i64,
    body: String,
    files: Files,
    delivery: Option<omarchycode::DeliveryTarget>,
) -> Result<Option<omarchycode::DeliveryTarget>, StatusCode> {
    let cancel = state.jobs.reserve(id)?;
    let (ack, saved) = oneshot::channel();
    // Losing the phone after commit must not cancel the provider or replay the prompt.
    drop(task::spawn_blocking(move || {
        let notify = |turn: String| {
            let mut next = delivery.clone();
            if let Some(target) = &mut next {
                target.follow(None, &turn);
            }
            if let Ok(mut jobs) = state.jobs.0.lock()
                && let Some(job) = jobs.get_mut(&id)
            {
                job.turn = Some(turn);
            }
            let _disconnected = ack.send(next);
        };
        let observe = |event: omarchycode::Output<'_>| {
            state.jobs.observe(id, event, state.access.review_tools());
        };
        let outcome = match files {
            Files::Drafts(files) => state.store.run_for(
                (id, delivery.as_ref()),
                (&body, &files, &[]),
                &cancel,
                (notify, observe),
            ),
            Files::Uploads(files) => match delivery.as_ref() {
                Some(target) => state.store.run_uploaded(
                    (id, target),
                    (&body, files),
                    &cancel,
                    (notify, observe),
                ),
                None => Err(omarchycode::Error::Invalid(
                    "Missing attachment destination".into(),
                )),
            },
        };
        if let Ok(mut jobs) = state.jobs.0.lock() {
            jobs.remove(&id);
        }
        // The store publishes provider errors in the transcript after commit.
        outcome
    }));
    saved.await.map_err(|_| StatusCode::CONFLICT)
}
