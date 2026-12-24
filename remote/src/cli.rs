use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, bail, ensure};

use crate::{
    access::{Access, read_key},
    sync::{Peer, Resolve},
};

pub const USAGE: &str =
    "Usage: boocode remote KEY_FILE [--control [--stop-local] [--review-tools]] [--sync] [--port PORT]
       boocode remote invite KEY_FILE sync|view|control LAN_URL QR.svg [FALLBACK_URL]
       boocode remote pair PROFILE    Read a scanned sync invitation from stdin
       boocode remote phone view|control    Make a link that pairs one phone
       boocode remote devices | revoke ID
       boocode remote links offer DEVICE_ID THREAD
       boocode remote links available PROFILE
       boocode remote links join PROFILE THREAD CODE
       boocode remote links list | stop CODE
       boocode remote links sync PROFILE [THREAD]
       boocode remote sync PROFILE [--prefer-local|--prefer-remote]
       boocode remote pull KEY_FILE https://computer
       boocode remote sync KEY_FILE https://computer [--prefer-local|--prefer-remote]";

pub enum Command {
    Help,
    Serve(Access),
    Pair(Vec<OsString>),
    Paired(PathBuf, Resolve),
    Pull(Peer),
    Sync(Peer, Resolve),
}

impl Command {
    /// # Errors
    /// Rejects unknown options, incompatible grant flags and unreadable key files.
    pub fn parse(args: impl Iterator<Item = OsString>) -> Result<Self> {
        let args: Vec<_> = args.take(8).collect();
        ensure!(args.len() <= 7, USAGE);
        let (first, rest) = args.split_first().context(USAGE)?;
        if matches!(
            first.to_str(),
            Some("invite" | "pair" | "devices" | "revoke" | "links" | "phone")
        ) {
            return Ok(Self::Pair(args));
        }
        if first == "sync"
            && let [path, flags @ ..] = rest
            && (flags.is_empty()
                || flags
                    .first()
                    .is_some_and(|f| f.to_string_lossy().starts_with("--")))
        {
            return Ok(Self::Paired(path.into(), policy(flags)?));
        }
        if first == "sync" || first == "pull" {
            let [key, origin, flags @ ..] = rest else {
                bail!(USAGE)
            };
            let peer = Peer::new(origin.to_str().context(USAGE)?, &read_key(Path::new(key))?)?;
            if first == "pull" {
                ensure!(flags.is_empty(), USAGE);
                return Ok(Self::Pull(peer));
            }
            return Ok(Self::Sync(peer, policy(flags)?));
        }
        if first == "--help" || first == "-h" {
            return Ok(Self::Help);
        }
        let mut access = Access::from_file(Path::new(first))?;
        let mut params = rest.iter();
        for _ in 0..5 {
            let Some(arg) = params.next() else { break };
            match arg.to_str() {
                Some("--control") => access.control = true,
                Some("--stop-local") => access.stop_local = true,
                Some("--review-tools") => access.review = crate::access::ReviewScope::GatewayRuns,
                Some("--sync") => access.sync = true,
                Some("--port") => {
                    access.port = params
                        .next()
                        .and_then(|x| x.to_str()?.parse().ok())
                        .context(USAGE)?;
                }
                _ => bail!(USAGE),
            }
        }
        ensure!(params.next().is_none(), USAGE);
        ensure!(
            !access.stop_local || access.control,
            "--stop-local requires --control"
        );
        ensure!(
            !access.review_tools() || access.control,
            "--review-tools requires --control"
        );
        Ok(Self::Serve(access))
    }
}

fn policy(flags: &[OsString]) -> Result<Resolve> {
    match flags {
        [] => Ok(Resolve::Stop),
        [flag] if flag == "--prefer-local" => Ok(Resolve::Local),
        [flag] if flag == "--prefer-remote" => Ok(Resolve::Remote),
        _ => bail!(USAGE),
    }
}
