//! How far a message got on its way to another computer. Sending one twice is
//! worse than asking the person, so what nobody can tell is said.
use axum::http::StatusCode;
use std::sync::{
    Arc,
    atomic::{AtomicU8, Ordering},
};

const WAITING: u8 = 0;
const SENDING: u8 = 1;
const ARRIVED: u8 = 2;
const HERE: u8 = 3;

/// Where a message is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stand {
    /// It did not leave yet.
    Waiting,
    /// It left, and nothing is known since.
    Sending,
    Arrived,
    /// It was not taken there, or will not leave.
    Here,
}

/// One message's way, shared between who sends it and who waits for it.
#[derive(Clone, Debug, Default)]
pub struct Way(Arc<AtomicU8>);

impl Way {
    #[must_use]
    pub fn stand(&self) -> Stand {
        match self.0.load(Ordering::Acquire) {
            WAITING => Stand::Waiting,
            SENDING => Stand::Sending,
            ARRIVED => Stand::Arrived,
            _ => Stand::Here,
        }
    }

    fn leave_waiting(&self, to: u8) -> bool {
        let (done, seen) = (Ordering::AcqRel, Ordering::Acquire);
        self.0.compare_exchange(WAITING, to, done, seen).is_ok()
    }

    /// Keep a message here that did not leave yet. False once it did.
    #[must_use]
    pub fn hold(&self) -> bool {
        self.leave_waiting(HERE) || self.stand() == Stand::Here
    }

    pub(super) fn start(&self) -> bool {
        self.leave_waiting(SENDING)
    }

    pub(super) fn arrived(&self) {
        self.0.store(ARRIVED, Ordering::Release);
    }

    pub(super) fn refused(&self) {
        self.0.store(HERE, Ordering::Release);
    }
}

/// The message may be there or not.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{why}")]
pub struct Unsure {
    /// The newest message there before it was sent.
    pub after: i64,
    pub why: String,
}

/// Why a request has no good answer.
#[derive(Clone, Copy, Debug, thiserror::Error)]
pub(super) enum Miss {
    #[error("{1}")]
    Refused(StatusCode, &'static str),
    /// Says whether it may have been heard.
    #[error("It could not be reached. Check that it is on and connected.")]
    Lost(bool),
    #[error("The answer is too long")]
    Long,
}

impl Miss {
    /// Whether it surely was not taken. A computer that gives up waiting for
    /// itself may still finish.
    pub(super) fn never_arrived(error: &anyhow::Error) -> bool {
        match error.downcast_ref::<Self>() {
            Some(Self::Refused(status, _)) => {
                status.is_client_error() && *status != StatusCode::REQUEST_TIMEOUT
            }
            Some(Self::Lost(heard)) => !heard,
            Some(Self::Long) => false,
            // The answer broke off, unless it never got that far.
            None => !error.is::<reqwest::Error>(),
        }
    }
}
