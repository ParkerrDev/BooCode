use crate::{Access, Jobs, Router, Store, grants, link::Scope, qr, router};
use anyhow::{Result, ensure};
use base64::prelude::{BASE64_URL_SAFE_NO_PAD, Engine as _};
use hyper_util::{rt::TokioIo, service::TowerToHyperService};
use std::{
    net::{Ipv4Addr, SocketAddr, TcpListener, UdpSocket},
    sync::Arc,
    time::Duration,
};
use tokio::{sync::oneshot, task::JoinSet, time::timeout};
use tokio_rustls::TlsAcceptor;

/// Dropping this handle ends only the phone session launched from this window.
pub struct Direct {
    shutdown: oneshot::Sender<()>,
}

impl Direct {
    #[must_use]
    pub fn active(&self) -> bool {
        !self.shutdown.is_closed()
    }
}

fn local_ip() -> Result<Ipv4Addr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
    // Ask the OS for its default local source address. No datagram is sent.
    socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9))?;
    let SocketAddr::V4(addr) = socket.local_addr()? else {
        anyhow::bail!("Connect this computer to a private IPv4 network.")
    };
    ensure!(
        addr.ip().is_private(),
        "Use a private LAN or configure the HTTPS gateway."
    );
    Ok(*addr.ip())
}

/// Start one temporary HTTPS listener on this computer's private address.
/// # Errors
/// Returns an error if a local address, TLS identity or invitation is unavailable.
pub fn direct_phone(store: &Store, scope: &str) -> Result<(Direct, qr::Code)> {
    let (session, link, scope) = start(store, local_ip()?, Scope::parse(scope)?)?;
    Ok((session, qr::render(&link, scope)?))
}

fn certificate(ip: Ipv4Addr) -> Result<(TlsAcceptor, String)> {
    let pair = rcgen::generate_simple_self_signed(vec![ip.to_string()])?;
    let der = pair.cert.der();
    let key = rustls::pki_types::PrivatePkcs8KeyDer::from(pair.signing_key.serialize_der());
    let config =
        rustls::ServerConfig::builder_with_provider(crate::link::tls()?.crypto_provider().clone())
            .with_safe_default_protocol_versions()?
            .with_no_client_auth()
            .with_single_cert(vec![der.clone()], key.into())?;
    Ok((
        TlsAcceptor::from(Arc::new(config)),
        BASE64_URL_SAFE_NO_PAD.encode(der),
    ))
}

fn start(store: &Store, ip: Ipv4Addr, scope: Scope) -> Result<(Direct, String, Scope)> {
    ensure!(scope != Scope::Sync, "Choose phone access.");
    let socket = TcpListener::bind((ip, 0))?;
    socket.set_nonblocking(true)?;
    let (tls, cert) = certificate(ip)?;
    let mut access = Access::new(
        format!("Bearer {}", grants::random()?),
        scope == Scope::Control,
    );
    if access.control {
        access.review = crate::access::ReviewScope::GatewayRuns;
    }
    let issuer = access.issuer();
    let secret = grants::random()?;
    let link = format!(
        "p3code://pair#2~{}~{}~{secret}~https://{}~{cert}",
        scope.name(),
        grants::workspace(store)?,
        socket.local_addr()?
    );
    crate::link::Link::parse(&link, cfg!(test))?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let listener = {
        let _context = runtime.enter();
        tokio::net::TcpListener::from_std(socket)?
    };
    let (shutdown, stop) = oneshot::channel();
    let workspace = store.clone();
    let jobs = Arc::new(Jobs::default());
    let app = router(store.clone(), access, jobs.clone());
    grants::issue(store, &issuer, scope, &secret)?;
    let key = issuer.clone();
    let spawn = std::thread::Builder::new()
        .name("phone-lan".into())
        .spawn(move || {
            runtime.block_on(async {
                tokio::select! {
                    _ = stop => (),
                    () = serve(listener, tls, app) => (),
                    () = expiry(&workspace, &key) => (),
                }
            });
            let _cancelled = jobs.stop_all();
            runtime.shutdown_timeout(Duration::from_secs(5));
            let _cleaned = grants::end_phone(&workspace, &key);
        });
    if let Err(error) = spawn {
        grants::end_phone(store, &issuer)?;
        return Err(error.into());
    }
    Ok((Direct { shutdown }, link, scope))
}

async fn expiry(store: &Store, issuer: &str) {
    tokio::time::sleep(Duration::from_mins(5)).await;
    if grants::phone_connected(store, issuer).unwrap_or(false) {
        tokio::time::sleep(Duration::from_hours(24)).await;
    }
}

async fn serve(listener: tokio::net::TcpListener, tls: TlsAcceptor, app: Router) {
    let mut connections = JoinSet::new();
    // This accept loop is the gateway event loop, cancelled by its owner.
    loop {
        tokio::select! {
            _ = connections.join_next(), if !connections.is_empty() => (),
            accepted = listener.accept(), if connections.len() < 16 => {
                let Ok((socket, peer)) = accepted else { return };
                if !matches!(peer, SocketAddr::V4(a) if a.ip().is_private() || (cfg!(test) && a.ip().is_loopback())) {
                    continue;
                }
                let acceptor = tls.clone();
                let service = TowerToHyperService::new(app.clone());
                connections.spawn(async move {
                    let Ok(Ok(stream)) = timeout(Duration::from_secs(5), acceptor.accept(socket)).await else { return };
                    let mut http = hyper::server::conn::http1::Builder::new();
                    let connection = http.keep_alive(false).serve_connection(TokioIo::new(stream), service);
                    // The file route permits up to 90 seconds to read the request.
                    let _closed = timeout(Duration::from_secs(110), connection).await;
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::{Grant, Link, PAIR};
    use reqwest::{Client, StatusCode};
    use std::time::Instant;

    fn client(link: &Link) -> Result<Client> {
        Ok(Client::builder()
            .use_preconfigured_tls(link.phone_tls()?)
            .no_proxy()
            .timeout(Duration::from_secs(3))
            .build()?)
    }

    #[tokio::test]
    async fn direct_qr_has_private_trust_and_one_use() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let store = Store::at(temp.path())?;
        let (host, raw, _) = start(&store, Ipv4Addr::LOCALHOST, Scope::View)?;
        assert!(Link::parse(&raw, false).is_err());
        let invite = Link::parse(&raw, true)?;
        let phone = client(&invite)?;
        let url = format!("{}{PAIR}", invite.local);
        let open = || {
            phone
                .post(&url)
                .bearer_auth(&invite.secret)
                .header("content-type", "application/json")
                .body(serde_json::to_vec(&invite.claim()).unwrap_or_default())
        };
        let mut other = invite.clone();
        other.certificate = Some(certificate(Ipv4Addr::LOCALHOST)?.1);
        assert!(client(&other)?.get(&url).send().await.is_err());
        let reply = open().send().await?.error_for_status()?;
        let grant: Grant = serde_json::from_slice(&reply.bytes().await?)?;
        assert_eq!(open().send().await?.status(), StatusCode::UNAUTHORIZED);
        let list = || {
            phone
                .get(format!("{}/v1/workspace", invite.local))
                .bearer_auth(&grant.key)
        };
        assert_eq!(list().send().await?.status(), StatusCode::OK);
        assert_eq!(
            phone
                .post(format!("{}/v1/thread", invite.local))
                .bearer_auth(&grant.key)
                .send()
                .await?
                .status(),
            StatusCode::UNAUTHORIZED
        );
        drop(host);
        let started = Instant::now();
        for _ in 0..100 {
            if grants::devices(&store)?.is_empty() || started.elapsed() > Duration::from_secs(5) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(grants::devices(&store)?, Vec::<(i64, String, i64)>::new());
        assert!(list().send().await.is_err());
        Ok(())
    }
}
