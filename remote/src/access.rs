use std::{
    env, fs::File, io::Read, os::unix::fs::PermissionsExt, path::Path, sync::Arc, time::Duration,
};

use anyhow::{Context, Result, bail, ensure};
use axum::{
    extract::{Request, State},
    http::{HeaderMap, HeaderValue, Method, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};
use subtle::ConstantTimeEq;
use tokio::{sync::Semaphore, time::timeout};

use crate::Shared;

pub const USAGE: &str = "Usage: omarchycode-remote KEY_FILE [--control] [--port PORT]\n       omarchycode-remote pull KEY_FILE https://computer";

pub struct Access {
    bearer: String,
    pub port: u16,
    pub control: bool,
    slots: Arc<Semaphore>,
}

impl Access {
    pub fn load() -> Result<Self> {
        let mut args = env::args_os().skip(1);
        let file = args.next().context(USAGE)?;
        ensure!(file != "--help" && file != "-h", USAGE);
        let mut control = false;
        let mut port = 7127;
        for _ in 0..3 {
            let Some(arg) = args.next() else { break };
            match arg.to_str() {
                Some("--control") => control = true,
                Some("--port") => {
                    port = args
                        .next()
                        .and_then(|x| x.to_str()?.parse().ok())
                        .context(USAGE)?;
                }
                _ => bail!(USAGE),
            }
        }
        ensure!(args.next().is_none(), USAGE);
        Self::from_file(Path::new(&file), control, port)
    }

    pub fn from_file(path: &Path, control: bool, port: u16) -> Result<Self> {
        let bearer = read_key(path)?;
        Ok(Self {
            bearer,
            control,
            port,
            slots: Arc::new(Semaphore::new(16)),
        })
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

pub async fn authorize(State(state): State<Shared>, request: Request, next: Next) -> Response {
    let access = &state.access;
    if !access.valid(request.headers()) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if request.method() != Method::GET && !access.control {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Ok(_slot) = access.slots.clone().try_acquire_owned() else {
        return StatusCode::TOO_MANY_REQUESTS.into_response();
    };
    let mut response = timeout(Duration::from_secs(15), next.run(request))
        .await
        .unwrap_or_else(|_| StatusCode::REQUEST_TIMEOUT.into_response());
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}
