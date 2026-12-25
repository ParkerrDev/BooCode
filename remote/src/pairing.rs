use crate::{
    access::read_key,
    cli::USAGE,
    grants,
    home::{Home, PREFIX},
    link::{Claim, Grant, Link, Scope, UNPAIR},
    sync::{Peer, Report, Resolve},
};
use anyhow::{Context, Result, bail, ensure};
use omarchycode::Store;
use serde::{Deserialize, Serialize};
use std::{
    ffi::OsString,
    fs::File,
    io::{self, Read, Write},
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::Path,
};
use tempfile::NamedTempFile;

/// The largest pairing file.
const LIMIT: u64 = 4096;

fn create(path: &Path, body: &[u8]) -> Result<()> {
    let mut output = File::options()
        .write(true)
        .mode(0o600)
        .create_new(true)
        .open(path)?;
    output.write_all(body)?;
    output.sync_all()?;
    Ok(())
}

fn invite(store: &Store, args: &[OsString]) -> Result<()> {
    let [key, scope, origin, output, rest @ ..] = args else {
        bail!(USAGE)
    };
    let issuer = grants::fingerprint(&read_key(Path::new(key))?);
    let fallback = match rest {
        [] => None,
        [second] => Some(second.to_str().context(USAGE)?.to_owned()),
        _ => bail!(USAGE),
    };
    let link = Link {
        certificate: None,
        scope: Scope::parse(scope.to_str().context(USAGE)?)?,
        local: origin.to_str().context(USAGE)?.into(),
        workspace: grants::workspace(store)?,
        secret: grants::random()?,
        fallback,
    };
    link.validate(true)?;
    let raw = encode(&link);
    let code = qrcode::QrCode::new(raw.as_bytes())?;
    let image = code
        .render::<qrcode::render::svg::Color>()
        .min_dimensions(720, 720)
        .build();
    create(Path::new(output), image.as_bytes())?;
    grants::issue(store, &issuer, link.scope, &link.secret)?;
    writeln!(
        io::stdout(),
        "Created a single-use {} invitation valid for five minutes.",
        link.scope.name()
    )?;
    Ok(())
}

/// # Errors
/// Reports invalid pairing requests, connection or storage errors.
pub async fn command(args: &[OsString]) -> Result<()> {
    let store = Store::open()?;
    match args {
        [op, tail @ ..] if op == "links" => link_command(&store, tail).await,
        [op, tail @ ..] if op == "invite" => invite(&store, tail),
        [op, profile] if op == "pair" => pair(&store, Path::new(profile), io::stdin()).await,
        [op] if op == "devices" => {
            for (id, scope, created) in grants::devices(&store)? {
                writeln!(io::stdout(), "{id}\t{scope}\t{created}")?;
            }
            Ok(())
        }
        [op, scope] if op == "phone" => {
            let scope = scope.to_str().context(USAGE)?.to_owned();
            let link =
                tokio::task::spawn_blocking(move || crate::phone::phone_link(&store, &scope));
            writeln!(io::stdout(), "{}", link.await??)?;
            Ok(())
        }
        [op, id] if op == "revoke" => grants::revoke(&store, id.to_str().context(USAGE)?.parse()?),
        _ => bail!(USAGE),
    }
}

async fn link_command(store: &Store, args: &[OsString]) -> Result<()> {
    let text = |value: &OsString| value.to_str().map(str::to_owned).context(USAGE);
    let result = match args {
        [op] if op == "list" => serde_json::to_value(store.link_shares(None)?)?,
        [op, device, thread] if op == "offer" => {
            let code = grants::offer_links(store, text(device)?.parse()?, text(thread)?.parse()?)?;
            serde_json::json!({"code":code})
        }
        [op, code] if op == "stop" => {
            store.stop_links(&text(code)?)?;
            serde_json::json!({"stopped":true})
        }
        [op, profile] if op == "available" => {
            let peer = paired(load(Path::new(profile))?.0).await?;
            serde_json::to_value(peer.channels().await?)?
        }
        [op, profile, thread, code] if op == "join" => {
            let peer = paired(load(Path::new(profile))?.0).await?;
            peer.join(store, text(thread)?.parse()?, &text(code)?)
                .await?;
            serde_json::json!({"joined":true})
        }
        [op, profile, tail @ ..] if op == "sync" && tail.len() <= 1 => {
            let thread = tail
                .first()
                .map(|id| text(id)?.parse::<i64>().context(USAGE))
                .transpose()?;
            let peer = paired(load(Path::new(profile))?.0).await?;
            let mut report = Report::default();
            peer.sync_links(store, &mut report, thread).await?;
            serde_json::json!({"synced":report.link_lists,"missing":report.missing_links})
        }
        _ => bail!(USAGE),
    };
    writeln!(io::stdout(), "{}", serde_json::to_string_pretty(&result)?)?;
    Ok(())
}

/// How the other computer is reached: through its phone port, which has its
/// own certificate, or through an HTTPS gateway somebody set up.
#[derive(Serialize, Deserialize, Clone)]
#[serde(untagged)]
enum Route {
    Home(Home),
    Gateway(Link),
}

/// Tests meet on this same computer.
const NEAR: bool = cfg!(test);

impl Route {
    fn parse(raw: &str) -> Result<Self> {
        let raw = raw.trim();
        let route = if raw.starts_with(PREFIX) {
            Self::Home(Home::parse(raw, NEAR)?)
        } else {
            ensure!(raw.len() <= 1100, "Invalid invitation");
            Self::Gateway(Link::parse(raw, true)?)
        };
        ensure!(
            route.scope() == Scope::Sync,
            "Scan another computer's sync invitation"
        );
        Ok(route)
    }

    fn validate(&self) -> Result<()> {
        match self {
            Self::Home(home) => home.validate(NEAR)?,
            Self::Gateway(link) => link.validate(true)?,
        }
        ensure!(self.scope() == Scope::Sync, "Choose a sync profile");
        Ok(())
    }

    fn scope(&self) -> Scope {
        match self {
            Self::Home(home) => home.scope,
            Self::Gateway(link) => link.scope,
        }
    }

    fn workspace(&self) -> &str {
        match self {
            Self::Home(home) => &home.workspace,
            Self::Gateway(link) => &link.workspace,
        }
    }

    fn claim(&self) -> Claim {
        match self {
            Self::Home(home) => home.claim(),
            Self::Gateway(link) => link.claim(),
        }
    }

    fn accept(&mut self, grant: Grant) -> Result<()> {
        match self {
            Self::Home(home) => home.accept(grant),
            Self::Gateway(link) => link.accept(grant),
        }
    }

    /// The local address people read, and the fallback.
    fn addresses(&self) -> (String, Option<String>) {
        match self {
            Self::Home(home) => (format!("https://{}.local", home.name), None),
            Self::Gateway(link) => (link.local.clone(), link.fallback.clone()),
        }
    }

    /// Finds the computer. Says whether it is at its local address.
    async fn connect(&self) -> Result<(Peer, bool)> {
        let route = self.clone();
        tokio::task::spawn_blocking(move || match route {
            Self::Home(home) => Ok((Peer::at_home(&home, NEAR)?, true)),
            Self::Gateway(link) => {
                let address = link.route(true)?;
                let peer = Peer::new(address, &format!("Bearer {}", link.secret))?;
                Ok((peer, address == link.local))
            }
        })
        .await?
    }
}

/// A code from another device only leads to a computer in a private network
/// that has the certificate in it. A gateway is for the person to choose.
pub(crate) fn home(code: &str) -> Result<Home> {
    match Route::parse(code)? {
        Route::Home(home) => Ok(home),
        Route::Gateway(_) => bail!("This code is not from a computer nearby"),
    }
}

fn reserve_profile(profile: &Path) -> Result<NamedTempFile> {
    match profile.symlink_metadata() {
        Err(err) if err.kind() == io::ErrorKind::NotFound => (),
        Err(err) => return Err(err.into()),
        Ok(_) => bail!("Choose a new device profile"),
    }
    let dir = profile
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    NamedTempFile::new_in(dir).context("Cannot write a private profile in this directory")
}

fn save_profile(mut temp: NamedTempFile, profile: &Path, link: &Route) -> Result<()> {
    temp.write_all(&serde_json::to_vec(link)?)?;
    temp.as_file().sync_all()?;
    temp.persist_noclobber(profile)?;
    Ok(())
}

/// Pair with the computer that made `invitation` and keep the grant in `profile`.
/// # Errors
/// Rejects used, expired and foreign invitations, and an existing profile.
pub fn join(store: &Store, invitation: &str, profile: &Path) -> Result<SyncProfile> {
    runtime()?.block_on(accept(store, profile, invitation.as_bytes()))?;
    SyncProfile::inspect(profile)
}

async fn pair(store: &Store, profile: &Path, input: impl Read) -> Result<()> {
    accept(store, profile, input).await?;
    writeln!(
        io::stdout(),
        "Paired. Run sync with this profile to exchange data."
    )?;
    Ok(())
}

async fn accept(store: &Store, profile: &Path, input: impl Read) -> Result<()> {
    let temp = reserve_profile(profile)?;
    let mut raw = String::new();
    input.take(2049).read_to_string(&mut raw)?;
    let mut link = Route::parse(&raw)?;
    let own = grants::workspace(store)?;
    ensure!(
        link.workspace() != own,
        "Scan another computer's sync invitation"
    );
    let (peer, _) = link.connect().await?;
    let grant: Grant = peer.introduce(&link.claim(), &own).await?;
    link.accept(grant)?;
    if let Err(err) = save_profile(temp, profile, &link) {
        let (paired, _) = link.connect().await?;
        let released: Result<()> = paired.post(UNPAIR, &()).await;
        if released.is_err() {
            return Err(err).context("Profile failed. Revoke the unused device on the host");
        }
        return Err(err).context("Profile failed. The unused device was revoked");
    }
    Ok(())
}

fn load(profile: &Path) -> Result<(Route, blake3::Hash)> {
    ensure!(
        profile.symlink_metadata()?.is_file(),
        "Expected a private profile"
    );
    let file = File::open(profile)?;
    let meta = file.metadata()?;
    ensure!(
        meta.is_file()
            && meta.len() <= LIMIT
            && matches!(meta.permissions().mode() & 0o777, 0o600 | 0o400),
        "Expected an owner-only profile"
    );
    let mut bytes = Vec::new();
    file.take(LIMIT).read_to_end(&mut bytes)?;
    let link: Route = serde_json::from_slice(&bytes).context("Invalid sync profile")?;
    link.validate()?;
    Ok((link, blake3::hash(&bytes)))
}

pub struct SyncProfile {
    path: std::path::PathBuf,
    digest: blake3::Hash,
    local: String,
    fallback: Option<String>,
    workspace: String,
}

impl SyncProfile {
    /// Inspect a paired file without making a connection or keeping the device key in memory.
    /// # Errors
    /// Rejects invalid profiles, non-private files and other grants.
    pub fn inspect(path: &Path) -> Result<Self> {
        let (link, digest) = load(path)?;
        let (local, fallback) = link.addresses();
        Ok(Self {
            path: path.to_owned(),
            digest,
            local,
            fallback,
            workspace: link.workspace().to_owned(),
        })
    }

    #[must_use]
    pub fn routes(&self) -> (&str, Option<&str>) {
        (&self.local, self.fallback.as_deref())
    }

    #[must_use]
    pub fn workspace(&self) -> &str {
        &self.workspace
    }

    fn reviewed(&self) -> Result<Route> {
        let (link, digest) = load(&self.path)?;
        ensure!(
            digest == self.digest,
            "The profile changed. Choose it again to review the addresses."
        );
        Ok(link)
    }

    /// List codes offered to this paired device without disclosing any local links.
    /// # Errors
    /// Rejects changed profiles and inaccessible or mismatched workspaces.
    pub fn link_offers(&self) -> Result<Vec<crate::Channel>> {
        runtime()?.block_on(async { paired(self.reviewed()?).await?.channels().await })
    }

    /// Select a paired link list. Transfer starts at the next sync.
    /// # Errors
    /// Rejects a changed profile, a missing offer or an already paired thread.
    pub fn join_links(&self, store: &Store, thread: i64, code: &str) -> Result<()> {
        runtime()?.block_on(async {
            paired(self.reviewed()?)
                .await?
                .join(store, thread, code)
                .await
        })
    }

    /// Sync one thread's GitHub links without exchanging preferences or prompts.
    /// # Errors
    /// Rejects stale profiles, unknown shares and failed transfers.
    pub fn sync_thread_links(&self, store: &Store, thread: i64) -> Result<()> {
        runtime()?.block_on(async {
            let mut report = Report::default();
            paired(self.reviewed()?)
                .await?
                .sync_links(store, &mut report, Some(thread))
                .await?;
            ensure!(
                report.link_lists == 1,
                "This offer is no longer available on the paired device"
            );
            Ok(())
        })
    }

    /// Ask the computer whether it still answers and accepts this device. Says
    /// whether it was reached at its local address.
    /// # Errors
    /// Fails when neither address answers in time, or the grant was revoked.
    pub fn reach(&self) -> Result<bool> {
        let link = self.reviewed()?;
        runtime()?.block_on(async {
            tokio::time::timeout(std::time::Duration::from_secs(8), async {
                let (mut peer, local) = link.connect().await?;
                peer.expected = Some(link.workspace().to_owned());
                peer.handshake().await?;
                Ok(local)
            })
            .await
            .context("It did not answer in time")?
        })
    }

    /// Ask whether the computer lets this one use its threads. Its answer is
    /// yes or no; none in time is an error.
    pub(crate) fn admits(&self) -> Result<bool> {
        #[derive(serde::Deserialize)]
        struct Said {
            control: bool,
        }
        let link = self.reviewed()?;
        runtime()?.block_on(async {
            tokio::time::timeout(std::time::Duration::from_secs(6), async {
                let peer = paired(link).await?;
                let (status, data) = peer.answer("v1/workspace", None, crate::far::LIMIT).await?;
                let said = serde_json::from_slice::<Said>(&data);
                Ok(status.is_success() && said.is_ok_and(|s| s.control))
            })
            .await
            .context("It did not answer in time")?
        })
    }

    /// A computer that was forgotten while it answered stays forgotten.
    fn unless_forgotten(&self, store: &Store) -> Result<()> {
        if self.path.exists() {
            return Ok(());
        }
        crate::forget_elsewhere(store, &self.workspace)
    }

    /// Reach the other computer to use its threads from here.
    /// # Errors
    /// Fails when it does not answer or no longer knows this computer.
    pub fn visit(&self) -> Result<crate::Far> {
        let link = self.reviewed()?;
        crate::Far::new(runtime()?, |rt| rt.block_on(paired(link)))
    }

    /// Tell the other computer what this one works on and hear the same. It
    /// is a small part of a sync that can happen often.
    /// # Errors
    /// Fails when it does not answer in time.
    pub fn trade_lists(&self, store: &Store) -> Result<()> {
        let link = self.reviewed()?;
        let id = u128::from_str_radix(link.workspace(), 16)?.to_be_bytes();
        runtime()?.block_on(async {
            let trade = async { paired(link).await?.sync_threads(store, id).await };
            tokio::time::timeout(std::time::Duration::from_secs(8), trade)
                .await
                .context("It did not answer in time")?
        })?;
        self.unless_forgotten(store)
    }

    /// Let the other computer reach this one too, so both can use each
    /// other's threads. This turns on the door phones come through, and turns
    /// it off again when nothing came of it.
    /// # Errors
    /// Says in words for a person why the other computer has no way here.
    pub fn invite_back(&self, store: &Store) -> Result<()> {
        let before = crate::phone::door(store)?.on;
        let addresses = crate::phone::addresses();
        let made = crate::phone::invitation(store, Scope::Sync, addresses, None);
        let done = made.and_then(|(home, _)| {
            let asked = self.hand_over(&home.encode());
            if asked.is_err() {
                grants::withdraw(store, &home.secret)?;
            }
            asked
        });
        if done.is_err() && !before {
            crate::phone::set_door(store, false)?;
        }
        done
    }

    fn hand_over(&self, code: &str) -> Result<()> {
        let link = self.reviewed()?;
        let body = serde_json::to_vec(code)?;
        let (status, _) = runtime()?.block_on(async {
            let peer = paired(link).await?;
            let body = Some(("application/json", body));
            peer.answer(crate::sync::back::PATH, body, crate::far::LIMIT)
                .await
        })?;
        match status.as_u16() {
            200 => Ok(()),
            401 | 404 => bail!(
                "It has an older BooCode, so it cannot use the threads here. Update BooCode there and pair again."
            ),
            412 => bail!("It cannot use the threads here yet. Pair the two computers again."),
            403 => bail!("It did not accept a way back, so it cannot use the threads here."),
            _ => bail!(
                "It cannot reach this computer, so it cannot use the threads here. Check the firewall in Settings, Access."
            ),
        }
    }

    /// Give up this device's access on the other computer.
    /// # Errors
    /// Fails when it cannot be reached. The grant then has to be revoked there.
    pub fn leave(&self) -> Result<()> {
        let link = self.reviewed()?;
        runtime()?.block_on(async {
            tokio::time::timeout(std::time::Duration::from_secs(8), async {
                paired(link).await?.post::<()>(UNPAIR, &()).await
            })
            .await
            .context("It did not answer in time")?
        })
    }

    /// Run once on a desktop worker, using the same profile the user reviewed.
    /// # Errors
    /// Fails if the profile changed or the exchange could not complete.
    pub fn exchange(&self, store: &Store, policy: Resolve) -> Result<Report> {
        let report = runtime()?.block_on(exchange(store, self.reviewed()?, policy))?;
        self.unless_forgotten(store)?;
        Ok(report)
    }
}

/// # Errors
/// Fails if the profile is invalid or the exchange could not complete.
pub async fn sync(profile: &Path, policy: Resolve) -> Result<Report> {
    exchange(&Store::open()?, load(profile)?.0, policy).await
}

pub(crate) fn runtime() -> Result<tokio::runtime::Runtime> {
    Ok(tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?)
}

async fn paired(link: Route) -> Result<Peer> {
    let (mut peer, _) = link.connect().await?;
    peer.expected = Some(link.workspace().to_owned());
    Ok(peer)
}

async fn exchange(store: &Store, link: Route, policy: Resolve) -> Result<Report> {
    paired(link).await?.sync(store, policy).await
}

pub(super) fn encode(link: &Link) -> String {
    format!(
        "tasto://pair#1~{}~{}~{}~{}~{}",
        link.scope.name(),
        link.workspace,
        link.secret,
        link.local,
        link.fallback.as_deref().unwrap_or_default()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, io::Cursor, os::unix::fs::symlink};

    #[tokio::test]
    async fn qr_bad_destination_leaves_the_invitation_unread() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path())?;
        let dangling = dir.path().join("link");
        symlink("missing", &dangling)?;
        for path in [dangling, dir.path().join("missing/profile")] {
            let mut input = Cursor::new("single use");
            assert!(pair(&store, &path, &mut input).await.is_err());
            assert_eq!(input.position(), 0);
        }
        Ok(())
    }

    #[test]
    fn qr_profile_is_private_and_survives_a_racing_writer() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("profile");
        let link = Link {
            certificate: None,
            scope: Scope::Sync,
            workspace: "0".repeat(32),
            secret: "a".repeat(64),
            local: "https://desk.local".into(),
            fallback: None,
        };
        let first = reserve_profile(&path)?;
        let second = reserve_profile(&path)?;
        save_profile(first, &path, &Route::Gateway(link.clone()))?;
        let mut other = link.clone();
        other.secret = "b".repeat(64);
        assert!(save_profile(second, &path, &Route::Gateway(other)).is_err());
        assert_eq!(fs::metadata(&path)?.permissions().mode() & 0o777, 0o600);
        let saved: Link = serde_json::from_reader(File::open(path)?)?;
        assert_eq!(saved.secret, link.secret);
        Ok(())
    }
}
