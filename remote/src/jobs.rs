use std::{
    collections::BTreeMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

use axum::http::StatusCode;
use tokio::{sync::oneshot, task};

use crate::Shared;

const MAX_JOBS: usize = 4;

struct Job {
    cancel: Arc<AtomicBool>,
    turn: Option<String>,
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
            },
        );
        Ok(cancel)
    }

    pub fn owns(&self, id: i64, turn: &str) -> Result<bool, StatusCode> {
        let jobs = self
            .0
            .lock()
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        Ok(jobs.get(&id).and_then(|job| job.turn.as_deref()) == Some(turn))
    }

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

pub async fn start(state: Shared, id: i64, body: String) -> Result<(), StatusCode> {
    let cancel = state.jobs.reserve(id)?;
    let (ack, saved) = oneshot::channel();
    // Losing the phone after commit must not cancel the provider or replay the prompt.
    drop(task::spawn_blocking(move || {
        let notify = |turn| {
            if let Ok(mut jobs) = state.jobs.0.lock()
                && let Some(job) = jobs.get_mut(&id)
            {
                job.turn = Some(turn);
            }
            let _disconnected = ack.send(());
        };
        let outcome = state
            .store
            .run_notified(id, &body, &cancel, (notify, |_| {}));
        if let Ok(mut jobs) = state.jobs.0.lock() {
            jobs.remove(&id);
        }
        // The store publishes provider errors in the transcript after commit.
        outcome
    }));
    saved.await.map_err(|_| StatusCode::CONFLICT)
}
