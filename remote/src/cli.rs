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
    "Usage: omarchycode-remote KEY_FILE [--control [--stop-local]] [--sync] [--port PORT]
       omarchycode-remote invite KEY_FILE sync|view|control LAN_URL QR.svg [FALLBACK_URL]
       omarchycode-remote pair PROFILE    Read a scanned sync invitation from stdin
       omarchycode-remote devices | revoke ID
       omarchycode-remote sync PROFILE [--prefer-local|--prefer-remote]
       omarchycode-remote pull KEY_FILE https://computer
       omarchycode-remote sync KEY_FILE https://computer [--prefer-local|--prefer-remote]";

pub enum Command {
    Help,
    Serve(Access),
    Pair(Vec<OsString>),
    Paired(PathBuf, Resolve),
    Pull(Peer),
    Sync(Peer, Resolve),
}

impl Command {
    pub fn parse(args: impl Iterator<Item = OsString>) -> Result<Self> {
        let args: Vec<_> = args.take(7).collect();
        ensure!(args.len() <= 6, USAGE);
        let (first, rest) = args.split_first().context(USAGE)?;
        if matches!(
            first.to_str(),
            Some("invite" | "pair" | "devices" | "revoke")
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
        for _ in 0..4 {
            let Some(arg) = params.next() else { break };
            match arg.to_str() {
                Some("--control") => access.control = true,
                Some("--stop-local") => access.stop_local = true,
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
