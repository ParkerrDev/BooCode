use crate::{
    Shared,
    access::read_key,
    grants,
    link::{self, Link, Scope},
};
use anyhow::{Context, Result, ensure};
use axum::{
    extract::{Path, State},
    http::StatusCode,
};
use omarchycode::Store;
use std::{path::PathBuf, time::Duration};
use subtle::ConstantTimeEq;

pub(super) fn proof(issuer: &str, workspace: &str, scope: Scope, challenge: &str) -> String {
    let key = blake3::derive_key("P3 Code gateway check v1", issuer.as_bytes());
    let msg = format!("{}:{workspace}:{challenge}", scope.name());
    blake3::keyed_hash(&key, msg.as_bytes())
        .to_hex()
        .to_string()
}

pub(super) async fn check_gateway(
    State(s): State<Shared>,
    Path((scope, challenge)): Path<(String, String)>,
) -> Result<String, StatusCode> {
    let scope = Scope::parse(&scope).map_err(|_| StatusCode::BAD_REQUEST)?;
    if challenge.len() != 64 || !challenge.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err(StatusCode::BAD_REQUEST);
    }
    if (scope == Scope::Sync && !s.access.sync) || (scope == Scope::Control && !s.access.control) {
        return Err(StatusCode::FORBIDDEN);
    }
    let ws = grants::workspace(&s.store).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    Ok(proof(&s.access.issuer(), &ws, scope, &challenge))
}

async fn verify(issuer: &str, link: &Link) -> Result<()> {
    let nonce = grants::random()?;
    let url = format!(
        "{}/v2/pairing-check/{}/{nonce}",
        link.local,
        link.scope.name()
    );
    let mut reply = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(5))
        .use_preconfigured_tls(link::tls()?)
        .build()?
        .get(url)
        .send()
        .await?
        .error_for_status()?;
    let mut received = Vec::new();
    for _ in 0..=64 {
        let Some(chunk) = reply.chunk().await? else {
            break;
        };
        ensure!(
            received.len().saturating_add(chunk.len()) <= 64,
            "Invalid gateway reply"
        );
        received.extend_from_slice(&chunk);
    }
    let expected = proof(issuer, &link.workspace, link.scope, &nonce);
    ensure!(
        bool::from(expected.as_bytes().ct_eq(&received)),
        "The gateway belongs to another workspace"
    );
    Ok(())
}

/// A short-lived invitation rendered without writing a secret to disk.
pub struct Code {
    pub side: usize,
    pub pixels: Vec<bool>,
    pub scope: &'static str,
    /// The invitation itself, for a computer that cannot scan it.
    pub text: String,
}

/// Check addresses for pairing codes without contacting them.
/// # Errors
/// Explains what a local address and its fallback have to look like.
pub fn check_addresses(local: &str, fallback: Option<&str>) -> Result<()> {
    Link {
        certificate: None,
        scope: Scope::Sync,
        local: local.to_owned(),
        fallback: fallback.map(str::to_owned),
        workspace: "0".repeat(32),
        secret: "0".repeat(64),
    }
    .validate(true)
}

/// The address codes use when nothing else is set.
/// # Errors
/// Fails when this computer's name cannot be read or used.
pub fn local_name() -> Result<String> {
    let output = std::process::Command::new("hostname").output()?;
    ensure!(output.status.success(), "Cannot read the computer name");
    let host = std::str::from_utf8(&output.stdout)?
        .trim()
        .split('.')
        .next()
        .context("Missing host name")?;
    ensure!(
        !host.is_empty()
            && host.len() <= 63
            && host.bytes().all(|v| v == b'-' || v.is_ascii_alphanumeric()),
        "Invalid host name"
    );
    Ok(format!("https://{host}.local"))
}

/// Issue a single-use invitation only after checking ownership of the LAN gateway.
/// # Errors
/// Reports missing credentials, unreachable hosts and unsupported access levels.
/// `address` and `fallback` replace this computer's own name when set.
pub fn invitation(
    store: &Store,
    kind: &str,
    address: Option<String>,
    fallback: Option<String>,
) -> Result<Code> {
    let home = PathBuf::from(std::env::var_os("HOME").context("Missing home folder")?);
    let key = home.join(".config/omarchycode/remote.key");
    let local = match address.or_else(|| std::env::var("P3CODE_LAN").ok()) {
        Some(address) => address,
        None => local_name()?,
    };
    let fallback = fallback.or_else(|| std::env::var("P3CODE_FALLBACK").ok());
    invitation_from(store, kind, &key, (local, fallback))
}

/// `invitation` for a gateway that uses `key` and answers at these addresses:
/// the local one, then an optional fallback.
/// # Errors
/// As `invitation`. A loopback address works for computers over a tunnel only.
pub fn invitation_from(
    store: &Store,
    kind: &str,
    key: &std::path::Path,
    (local, fallback): (String, Option<String>),
) -> Result<Code> {
    let issuer = grants::fingerprint(
        &read_key(key).context("Set up this computer’s private gateway first.")?,
    );
    let link = Link {
        certificate: None,
        scope: Scope::parse(kind)?,
        local,
        fallback,
        workspace: grants::workspace(store)?,
        secret: grants::random()?,
    };
    link.validate(link.scope == Scope::Sync)?;
    tokio::runtime::Builder::new_current_thread().enable_all().build()?.block_on(verify(&issuer,&link))
        .context("Could not verify this computer’s private HTTPS gateway. Check the gateway and its sharing permissions.")?;
    let raw = super::pairing::encode(&link);
    let code = render(&raw, link.scope)?;
    grants::issue(store, &issuer, link.scope, &link.secret)?;
    Ok(code)
}

impl Code {
    /// Draw a pairing code. A screen needs little error correction, and less
    /// of it makes larger squares.
    /// # Errors
    /// Rejects a text too long for a code.
    pub fn draw(raw: &str) -> Result<Self> {
        let scope = raw.split('~').nth(1).context("Not a pairing code")?;
        render(raw, Scope::parse(scope)?)
    }
}

pub(super) fn render(raw: &str, scope: Scope) -> Result<Code> {
    let code = qrcode::QrCode::with_error_correction_level(raw.as_bytes(), qrcode::EcLevel::L)?;
    Ok(Code {
        text: raw.to_owned(),
        scope: scope.name(),
        side: code.width(),
        pixels: code
            .to_colors()
            .iter()
            .map(|v| *v == qrcode::Color::Dark)
            .collect(),
    })
}
