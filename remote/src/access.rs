use std::{
    fs::File, io::Read, os::unix::fs::PermissionsExt, path::Path, sync::Arc, time::Duration,
};

use anyhow::{Result, ensure};
use axum::{
    extract::{Request, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};
use subtle::ConstantTimeEq;
use tokio::{sync::Semaphore, time::timeout};

use crate::Shared;

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum ReviewScope {
    ComputerOnly,
    GatewayRuns,
    /// The person's own phone answers for every run on this computer.
    Everything,
}

pub struct Access {
    bearer: String,
    pub port: u16,
    pub control: bool,
    pub stop_local: bool,
    pub(crate) review: ReviewScope,
    pub sync: bool,
    slots: Arc<Semaphore>,
}

impl Access {
    pub(crate) fn from_file(path: &Path) -> Result<Self> {
        Ok(Self::new(read_key(path)?, false))
    }

    pub(super) fn new(bearer: String, control: bool) -> Self {
        Self {
            bearer,
            control,
            stop_local: false,
            review: ReviewScope::ComputerOnly,
            sync: false,
            port: 7127,
            slots: Arc::new(Semaphore::new(16)),
        }
    }

    pub(crate) fn review_tools(&self) -> bool {
        self.review != ReviewScope::ComputerOnly
    }

    pub(crate) fn review_everything(&self) -> bool {
        self.review == ReviewScope::Everything
    }

    /// What a phone paired for control may do: stop and answer any run here.
    pub(crate) fn own_phone(&mut self) {
        self.stop_local = true;
        self.review = ReviewScope::Everything;
    }

    pub(crate) fn issuer(&self) -> String {
        crate::grants::fingerprint(&self.bearer)
    }
    fn valid(&self, headers: &HeaderMap) -> bool {
        let mut auth = headers.get_all(header::AUTHORIZATION).iter();
        let Some(value) = auth.next() else {
            return false;
        };
        auth.next().is_none() && bool::from(self.bearer.as_bytes().ct_eq(value.as_bytes()))
    }
}

pub fn read_key(path: &Path) -> Result<String> {
    ensure!(
        path.symlink_metadata()?.is_file(),
        "Expected a private key file"
    );
    let file = File::open(path)?;
    let metadata = file.metadata()?;
    ensure!(
        metadata.is_file() && matches!(metadata.permissions().mode() & 0o777, 0o400 | 0o600),
        "Only the owner may access the key file"
    );
    let mut raw = String::new();
    file.take(66).read_to_string(&mut raw)?;
    let token = raw.strip_suffix('\n').unwrap_or(&raw);
    ensure!(
        token.len() == 64 && token.bytes().all(|b| b.is_ascii_hexdigit()),
        "Expected a 32-byte key encoded as 64 hex digits"
    );
    Ok(format!("Bearer {token}"))
}

pub async fn authorize(State(state): State<Shared>, mut request: Request, next: Next) -> Response {
    let access = &state.access;
    let Ok(_slot) = access.slots.clone().try_acquire_owned() else {
        return StatusCode::TOO_MANY_REQUESTS.into_response();
    };
    if request.uri().path() != crate::link::PAIR && !access.valid(request.headers()) {
        let Ok(scope) = crate::grants::scope(&state, request.headers(), request.uri().path()).await
        else {
            return StatusCode::UNAUTHORIZED.into_response();
        };
        request.extensions_mut().insert(scope);
    }
    let mut response = timeout(Duration::from_secs(15), next.run(request))
        .await
        .unwrap_or_else(|_| StatusCode::REQUEST_TIMEOUT.into_response());
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}
