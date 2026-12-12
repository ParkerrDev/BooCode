use crate::{
    access::read_key,
    cli::USAGE,
    grants,
    link::{Grant, Link, PAIR, Scope, UNPAIR},
    sync::{Peer, Report, Resolve},
};
use anyhow::{Context, Result, bail, ensure};
use omarchycode::Store;
use std::{
    ffi::OsString,
    fs::File,
    io::{self, Read, Write},
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::Path,
};
use tempfile::NamedTempFile;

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
        scope: Scope::parse(scope.to_str().context(USAGE)?)?,
        local: origin.to_str().context(USAGE)?.into(),
        workspace: grants::workspace(store)?,
        secret: grants::random()?,
        fallback,
    };
    link.validate(true)?;
    let raw = format!(
        "pbraincode://pair#1~{}~{}~{}~{}~{}",
        link.scope.name(),
        link.workspace,
        link.secret,
        link.local,
        link.fallback.as_deref().unwrap_or_default()
    );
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

pub async fn command(args: &[OsString]) -> Result<()> {
    let store = Store::open()?;
    match args {
        [op, tail @ ..] if op == "invite" => invite(&store, tail),
        [op, profile] if op == "pair" => pair(&store, Path::new(profile), io::stdin()).await,
        [op] if op == "devices" => {
            for (id, scope, created) in grants::devices(&store)? {
                writeln!(io::stdout(), "{id}\t{scope}\t{created}")?;
            }
            Ok(())
        }
        [op, id] if op == "revoke" => grants::revoke(&store, id.to_str().context(USAGE)?.parse()?),
        _ => bail!(USAGE),
    }
}

async fn endpoint(link: &Link) -> Result<String> {
    let routes = link.clone();
    tokio::task::spawn_blocking(move || routes.route(true).map(str::to_owned)).await?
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

fn save_profile(mut temp: NamedTempFile, profile: &Path, link: &Link) -> Result<()> {
    temp.write_all(&serde_json::to_vec(link)?)?;
    temp.as_file().sync_all()?;
    temp.persist_noclobber(profile)?;
    Ok(())
}

async fn pair(store: &Store, profile: &Path, input: impl Read) -> Result<()> {
    let temp = reserve_profile(profile)?;
    let mut raw = String::new();
    input.take(1101).read_to_string(&mut raw)?;
    ensure!(raw.len() <= 1100, "Invalid invitation");
    let mut link = Link::parse(&raw, true)?;
    ensure!(
        link.scope == Scope::Sync && link.workspace != grants::workspace(store)?,
        "Scan another computer's sync invitation"
    );
    let address = endpoint(&link).await?;
    let peer = Peer::new(&address, &format!("Bearer {}", link.secret))?;
    let grant: Grant = peer.post(PAIR, &link.claim()).await?;
    link.accept(grant)?;
    if let Err(err) = save_profile(temp, profile, &link) {
        let paired = Peer::new(&address, &format!("Bearer {}", link.secret))?;
        let released: Result<()> = paired.post(UNPAIR, &()).await;
        if released.is_err() {
            return Err(err).context("Profile failed. Revoke the unused device on the host");
        }
        return Err(err).context("Profile failed. The unused device was revoked");
    }
    writeln!(
        io::stdout(),
        "Paired. Run sync with this profile to exchange data."
    )?;
    Ok(())
}

pub async fn sync(profile: &Path, policy: Resolve) -> Result<Report> {
    ensure!(
        profile.symlink_metadata()?.is_file(),
        "Expected a private profile"
    );
    let file = File::open(profile)?;
    let meta = file.metadata()?;
    ensure!(
        meta.is_file()
            && meta.len() <= 2048
            && matches!(meta.permissions().mode() & 0o777, 0o600 | 0o400),
        "Expected an owner-only profile"
    );
    let link: Link = serde_json::from_reader(file.take(2049))?;
    ensure!(link.scope == Scope::Sync, "Choose a sync profile");
    let mut peer = Peer::new(&endpoint(&link).await?, &format!("Bearer {}", link.secret))?;
    peer.expected = Some(link.workspace);
    peer.sync(&Store::open()?, policy).await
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
            scope: Scope::Sync,
            workspace: "0".repeat(32),
            secret: "a".repeat(64),
            local: "https://desk.local".into(),
            fallback: None,
        };
        let first = reserve_profile(&path)?;
        let second = reserve_profile(&path)?;
        save_profile(first, &path, &link)?;
        let mut other = link.clone();
        other.secret = "b".repeat(64);
        assert!(save_profile(second, &path, &other).is_err());
        assert_eq!(fs::metadata(&path)?.permissions().mode() & 0o777, 0o600);
        let saved: Link = serde_json::from_reader(File::open(path)?)?;
        assert_eq!(saved.secret, link.secret);
        Ok(())
    }
}
