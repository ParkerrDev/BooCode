//! The phone's half of [`Home`]: reading a code, taking the key it is given
//! and finding the computer again.
use crate::{
    home::{ADDRESSES, Home, NAME, PREFIX, address, hex},
    link::{Claim, Grant, Scope},
};
use anyhow::{Context, Result, bail, ensure};
use std::{
    net::{SocketAddr, TcpStream, ToSocketAddrs},
    sync::mpsc,
    time::Duration,
};

const PATIENCE: Duration = Duration::from_millis(2500);

impl Home {
    /// `near` also takes this same computer, for tests and the simulator.
    pub fn parse(raw: &str, near: bool) -> Result<Self> {
        let raw = raw.trim();
        ensure!(raw.len() <= 2048, "This code is too long");
        let fields: Vec<&str> = raw
            .strip_prefix(PREFIX)
            .context("This is not a BooCode code")?
            .split('~')
            .take(8)
            .collect();
        let [scope, workspace, secret, port, certificate, name, addresses] = fields.as_slice()
        else {
            bail!("This code is incomplete")
        };
        let home = Self {
            scope: Scope::parse(scope)?,
            workspace: (*workspace).into(),
            secret: (*secret).into(),
            port: port.parse()?,
            certificate: (*certificate).into(),
            name: (*name).into(),
            addresses: addresses.split(',').take(9).map(Into::into).collect(),
        };
        home.validate(near)?;
        Ok(home)
    }

    /// Take the addresses the computer has now. Anything odd is ignored.
    pub fn moved(&mut self, addresses: &[String], near: bool) -> bool {
        let mut next = self.clone();
        next.addresses = addresses.to_vec();
        if next.addresses == self.addresses || next.check_addresses(near).is_err() {
            return false;
        }
        *self = next;
        true
    }

    pub fn origin(&self) -> String {
        format!("https://{NAME}:{}", self.port)
    }

    pub fn claim(&self) -> Claim {
        Claim {
            scope: self.scope,
            workspace: self.workspace.clone(),
        }
    }

    pub fn accept(&mut self, grant: Grant) -> Result<()> {
        ensure!(
            grant.claim.workspace == self.workspace
                && grant.claim.scope == self.scope
                && grant.key != self.secret
                && hex(&grant.key, 64),
            "Unexpected pairing response"
        );
        self.secret = grant.key;
        Ok(())
    }

    /// The first address that answers. All are tried at once, because a phone
    /// away from home waits long for one it cannot reach.
    pub fn reach(&self, near: bool) -> Result<SocketAddr> {
        let (found, answer) = mpsc::channel();
        for host in self.addresses.iter().take(ADDRESSES) {
            let (host, found, port) = (host.clone(), found.clone(), self.port);
            std::thread::Builder::new()
                .name("reach".into())
                .spawn(move || {
                    let Ok(all) = (host.as_str(), port).to_socket_addrs() else {
                        return;
                    };
                    for at in all.take(4).filter(|a| address(&a.ip().to_string(), near)) {
                        if TcpStream::connect_timeout(&at, PATIENCE).is_ok() {
                            let _first = found.send(at);
                            return;
                        }
                    }
                })?;
        }
        drop(found);
        answer
            .recv_timeout(PATIENCE.saturating_mul(2))
            .ok()
            .context("Your computer does not answer")
    }
}
