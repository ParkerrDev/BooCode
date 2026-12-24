//! The door a paired phone comes through. It has one certificate, one port
//! and one key for good, so a phone is paired once and finds this computer
//! again after either side restarts. Whichever `BooCode` process gets the port
//! serves it, and another takes over when that one ends.
use crate::{
    Access, Jobs, Router, Store, grants,
    home::{ADDRESSES, Home, NAME, private},
    link::Scope,
    qr, router,
};
use anyhow::{Context, Result, ensure};
use base64::prelude::{BASE64_URL_SAFE_NO_PAD, Engine as _};
use hyper_util::{rt::TokioIo, service::TowerToHyperService};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpStream},
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{
    net::TcpListener,
    sync::{Notify, oneshot},
    task::JoinSet,
    time::{sleep, timeout},
};
use tokio_rustls::TlsAcceptor;

/// Tried first. Another free one is kept if something else has it.
const PORT: u16 = 47_128;
/// How often the saved setting is read, and the port tried again.
const LOOK: Duration = Duration::from_secs(4);
const LIMIT: u64 = 16 * 1024;

/// Who this computer is to its phones. The file never leaves it.
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
struct Identity {
    on: bool,
    port: u16,
    secret: String,
    key: String,
    certificate: String,
    /// The person let phones through the firewall for this port.
    #[serde(default)]
    passed: bool,
}

fn file(store: &Store) -> PathBuf {
    store.directory().join("phone.json")
}

fn read(store: &Store) -> Result<Option<Identity>> {
    let path = file(store);
    let Ok(meta) = path.symlink_metadata() else {
        return Ok(None);
    };
    ensure!(
        meta.is_file() && meta.len() <= LIMIT,
        "The phone settings are damaged"
    );
    let mut body = Vec::new();
    fs::File::open(path)?.take(LIMIT).read_to_end(&mut body)?;
    Ok(Some(serde_json::from_slice(&body)?))
}

fn save(store: &Store, identity: &Identity) -> Result<()> {
    // Temporary files are private to their owner, and so is this one.
    let mut next = tempfile::NamedTempFile::new_in(store.directory())?;
    next.write_all(&serde_json::to_vec(identity)?)?;
    next.as_file().sync_all()?;
    next.persist(file(store))?;
    Ok(())
}

fn fresh() -> Result<Identity> {
    let pair = rcgen::generate_simple_self_signed(vec![NAME.to_owned()])?;
    // Nothing is kept open here: the port is only looked at.
    let taken = std::net::TcpListener::bind((Ipv4Addr::UNSPECIFIED, PORT)).is_err();
    let port = if taken {
        std::net::TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0))?
            .local_addr()?
            .port()
    } else {
        PORT
    };
    Ok(Identity {
        on: true,
        port,
        secret: grants::random()?,
        key: BASE64_URL_SAFE_NO_PAD.encode(pair.signing_key.serialize_der()),
        certificate: BASE64_URL_SAFE_NO_PAD.encode(pair.cert.der()),
        passed: false,
    })
}

impl Identity {
    fn issuer(&self) -> String {
        grants::fingerprint(&format!("Bearer {}", self.secret))
    }

    fn acceptor(&self) -> Result<TlsAcceptor> {
        let key = BASE64_URL_SAFE_NO_PAD.decode(&self.key)?;
        let certificate = BASE64_URL_SAFE_NO_PAD.decode(&self.certificate)?;
        let config = rustls::ServerConfig::builder_with_provider(
            crate::link::tls()?.crypto_provider().clone(),
        )
        .with_safe_default_protocol_versions()?
        .with_no_client_auth()
        .with_single_cert(
            vec![certificate.into()],
            rustls::pki_types::PrivatePkcs8KeyDer::from(key).into(),
        )?;
        Ok(TlsAcceptor::from(Arc::new(config)))
    }

    fn answers(&self) -> bool {
        let at = SocketAddr::from((Ipv4Addr::LOCALHOST, self.port));
        TcpStream::connect_timeout(&at, Duration::from_millis(300)).is_ok()
    }
}

/// Networks between this computer and its own guests. No phone is on them.
fn inner(interface: &str) -> bool {
    [
        "docker", "br-", "virbr", "veth", "vmnet", "vmenet", "bridge", "podman", "lxc",
    ]
    .iter()
    .any(|name| interface.starts_with(name))
}

/// Home networks first, then Tailscale, which works from anywhere. A route
/// would only show one of them, and with an exit node the wrong one.
fn sorted(all: impl Iterator<Item = (String, Ipv4Addr)>) -> Vec<String> {
    let mut found: Vec<Ipv4Addr> = all
        .filter(|(name, ip)| !inner(name) && private((*ip).into()))
        .map(|(_, ip)| ip)
        .collect();
    found.sort_by_key(|ip| (!ip.is_private(), *ip));
    found.dedup();
    // The name below needs a place too.
    found.truncate(ADDRESSES.saturating_sub(1));
    found.iter().map(ToString::to_string).collect()
}

/// Where a phone can find this computer now: on its own network, over
/// Tailscale from anywhere, and by name when the address changed.
pub(crate) fn addresses() -> Vec<String> {
    if cfg!(test) {
        return vec![Ipv4Addr::LOCALHOST.to_string()];
    }
    let all = nix::ifaddrs::getifaddrs().into_iter().flatten();
    let mut found = sorted(all.filter_map(|at| {
        let up = at.flags.contains(nix::net::if_::InterfaceFlags::IFF_UP);
        let ip = at.address?.as_sockaddr_in()?.ip();
        up.then_some((at.interface_name, ip))
    }));
    if let Ok(name) = computer() {
        found.push(format!("{name}.local"));
    }
    found
}

pub(crate) fn computer() -> Result<String> {
    Ok(qr::local_name()?
        .trim_start_matches("https://")
        .trim_end_matches(".local")
        .to_owned())
}

/// Whether phones may connect, and the port they come in on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Door {
    pub on: bool,
    pub port: u16,
    /// Some process answers on the port.
    pub open: bool,
    /// A firewall is on, which usually keeps phones on the network out.
    pub walled: bool,
}

/// How phone access stands on this computer.
/// # Errors
/// Reports a damaged settings file.
pub fn door(store: &Store) -> Result<Door> {
    let Some(identity) = read(store)? else {
        return Ok(Door::default());
    };
    Ok(Door {
        on: identity.on,
        port: identity.port,
        open: identity.on && identity.answers(),
        walled: !identity.passed && walled(),
    })
}

/// `ufw` says so in a file anyone may read. Its rules are private.
fn walled() -> bool {
    fs::read_to_string("/etc/ufw/ufw.conf")
        .is_ok_and(|text| text.lines().any(|l| l.trim() == "ENABLED=yes"))
}

/// Let phones connect or keep them out. Paired phones stay paired.
/// # Errors
/// Reports settings that cannot be saved.
pub fn set_door(store: &Store, on: bool) -> Result<()> {
    let identity = match read(store)? {
        Some(identity) => Identity { on, ..identity },
        None if on => fresh()?,
        None => return Ok(()),
    };
    save(store, &identity)
}

/// Serves phones for as long as it is kept.
pub struct Phones {
    stop: Option<oneshot::Sender<()>>,
    nudge: Arc<Notify>,
}

impl Phones {
    /// Serve paired phones whenever the setting is on.
    /// # Errors
    /// Reports a thread or runtime that cannot start.
    pub fn start(store: &Store) -> Result<Self> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let (stop, ended) = oneshot::channel();
        let nudge = Arc::new(Notify::new());
        let (store, wake) = (store.clone(), nudge.clone());
        std::thread::Builder::new()
            .name("phones".into())
            .spawn(move || {
                let jobs = Arc::new(Jobs::default());
                runtime.block_on(async {
                    tokio::select! {
                        _ = ended => (),
                        () = watch(&store, &jobs, &wake) => (),
                    }
                });
                let _cancelled = jobs.stop_all();
                runtime.shutdown_timeout(Duration::from_secs(5));
            })?;
        Ok(Self {
            stop: Some(stop),
            nudge,
        })
    }

    /// Read the setting now instead of in a few seconds.
    pub fn nudge(&self) {
        self.nudge.notify_one();
    }

    #[must_use]
    pub fn handle(&self) -> Arc<Notify> {
        self.nudge.clone()
    }
}

impl Drop for Phones {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ended = stop.send(());
        }
    }
}

async fn changed(store: &Store, now: &Identity, nudge: &Notify) {
    // The setting is a small file: reading it is all this waits on.
    loop {
        let _woken = timeout(LOOK, nudge.notified()).await;
        if !matches!(read(store), Ok(Some(next)) if next == *now) {
            return;
        }
    }
}

async fn watch(store: &Store, jobs: &Arc<Jobs>, nudge: &Notify) {
    // The accept loop of this thread, ended by its owner.
    loop {
        if let Ok(Some(identity)) = read(store)
            && identity.on
            && let Ok(tls) = identity.acceptor()
            && let Ok(listener) = TcpListener::bind((Ipv4Addr::UNSPECIFIED, identity.port)).await
        {
            let mut access = Access::new(format!("Bearer {}", identity.secret), true);
            access.own_phone();
            access.sync = true;
            let app = router(store.clone(), access, jobs.clone());
            tokio::select! {
                () = serve(listener, tls, app) => sleep(LOOK).await,
                () = changed(store, &identity, nudge) => (),
            }
            continue;
        }
        let _woken = timeout(LOOK, nudge.notified()).await;
    }
}

fn welcome(peer: SocketAddr) -> bool {
    private(peer.ip()) || (cfg!(test) && peer.ip().is_loopback())
}

async fn serve(listener: TcpListener, tls: TlsAcceptor, app: Router) {
    let mut connections = JoinSet::new();
    loop {
        tokio::select! {
            _ = connections.join_next(), if !connections.is_empty() => (),
            accepted = listener.accept(), if connections.len() < 16 => {
                let Ok((socket, peer)) = accepted else { return };
                if !welcome(peer) {
                    continue;
                }
                let acceptor = tls.clone();
                let service = TowerToHyperService::new(app.clone());
                connections.spawn(async move {
                    let handshake = timeout(Duration::from_secs(5), acceptor.accept(socket));
                    let Ok(Ok(stream)) = handshake.await else { return };
                    let mut http = hyper::server::conn::http1::Builder::new();
                    let connection = http
                        .keep_alive(false)
                        .serve_connection(TokioIo::new(stream), service);
                    // The file route permits up to 90 seconds to read the request.
                    let _closed = timeout(Duration::from_secs(110), connection).await;
                });
            }
        }
    }
}

/// Turn phone access on and make a code that pairs one phone, or one computer
/// for `sync`, once, within five minutes. `nudge` wakes this process's own [`Phones`].
/// # Errors
/// Reports a computer without a private address and a port that stays closed.
pub fn invite_phone(store: &Store, scope: &str, nudge: Option<&Notify>) -> Result<qr::Code> {
    let (home, scope) = invitation(store, Scope::parse(scope)?, addresses(), nudge)?;
    qr::render(&home.encode(), scope)
}

/// The same code as a link, for a terminal.
/// # Errors
/// Reports what [`invite_phone`] does.
pub fn phone_link(store: &Store, scope: &str) -> Result<String> {
    let (home, _) = invitation(store, Scope::parse(scope)?, addresses(), None)?;
    Ok(home.encode())
}

pub(crate) fn invitation(
    store: &Store,
    scope: Scope,
    addresses: Vec<String>,
    nudge: Option<&Notify>,
) -> Result<(Home, Scope)> {
    set_door(store, true)?;
    let identity = read(store)?.context("The phone settings are missing")?;
    if let Some(nudge) = nudge {
        nudge.notify_one();
    }
    let started = Instant::now();
    while !identity.answers() {
        ensure!(
            started.elapsed() < Duration::from_secs(10),
            "Port {} did not open. Restart BooCode and try again.",
            identity.port
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    let home = Home {
        scope,
        workspace: grants::workspace(store)?,
        secret: grants::random()?,
        port: identity.port,
        certificate: identity.certificate.clone(),
        name: computer()?,
        addresses,
    };
    home.validate(cfg!(test))?;
    grants::issue(store, &identity.issuer(), scope, &home.secret)?;
    Ok((home, scope))
}

/// The command that lets phones on private networks through `ufw`.
fn passage(port: u16) -> [String; 4] {
    let rule = format!(
        "for net in 10.0.0.0/8 172.16.0.0/12 192.168.0.0/16; do ufw allow proto tcp from \"$net\" to any port {port} comment 'BooCode phone' || exit 1; done"
    );
    ["pkexec", "sh", "-c", &rule].map(str::to_owned)
}

/// Let phones on private networks through the firewall. The system asks the
/// person for permission in its own window, so call this only for a click.
/// # Errors
/// Reports a refusal and a firewall that takes no rule.
pub fn open_wall(store: &Store) -> Result<()> {
    let identity = read(store)?.context("Turn phone access on first")?;
    let [program, args @ ..] = passage(identity.port);
    let done = std::process::Command::new(program)
        .args(args)
        .stdin(std::process::Stdio::null())
        .output()?;
    ensure!(done.status.success(), "The port was not opened.");
    save(
        store,
        &Identity {
            passed: true,
            ..identity
        },
    )
}

#[cfg(test)]
pub(crate) mod tests;
