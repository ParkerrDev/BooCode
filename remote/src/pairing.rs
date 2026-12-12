use crate::{
    access::read_key,
    cli::USAGE,
    grants,
    link::{Grant, Link, Scope},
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
        [op, profile] if op == "pair" => pair(&store, Path::new(profile)).await,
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

async fn pair(store: &Store, profile: &Path) -> Result<()> {
    ensure!(!profile.try_exists()?, "Choose a new device profile");
    let mut raw = String::new();
    io::stdin().take(1101).read_to_string(&mut raw)?;
    ensure!(raw.len() <= 1100, "Invalid invitation");
    let mut link = Link::parse(&raw, true)?;
    ensure!(
        link.scope == Scope::Sync && link.workspace != grants::workspace(store)?,
        "Scan another computer's sync invitation"
    );
    let peer = Peer::new(&endpoint(&link).await?, &format!("Bearer {}", link.secret))?;
    let grant: Grant = peer.post(grants::PAIR, &link.claim()).await?;
    link.accept(grant)?;
    create(profile, &serde_json::to_vec(&link)?)?;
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
