//! How a phone finds the computer it is paired with, again and again. The
//! certificate stays the same and only it is trusted, so the computer may
//! answer at any of its private addresses.
use crate::link::{Scope, pinned};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::net::IpAddr;

/// The name in the computer's certificate. It is never looked up.
pub const NAME: &str = "computer.boocode.internal";
pub const PREFIX: &str = "boocode://pair#3~";
pub const ADDRESSES: usize = 6;
/// Ask for a code another computer can pair with, by its workspace.
pub const INTRODUCE: &str = "/v1/introduce";
/// Hand that code over.
pub const MEET: &str = "/v1/meet";

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct Home {
    pub scope: Scope,
    pub workspace: String,
    pub secret: String,
    pub port: u16,
    pub certificate: String,
    /// What the computer calls itself.
    pub name: String,
    /// Private addresses and `.local` names, the likeliest first.
    pub addresses: Vec<String>,
}

pub fn hex(value: &str, size: usize) -> bool {
    value.len() == size && value.bytes().all(|b| b.is_ascii_hexdigit())
}

/// A private network, or the range Tailscale and similar networks hand out.
pub fn private(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => {
            let [first, second, ..] = a.octets();
            a.is_private() || (first == 100 && (64..128).contains(&second))
        }
        IpAddr::V6(a) => a.to_ipv4_mapped().is_some_and(|a| private(a.into())),
    }
}

pub fn address(value: &str, near: bool) -> bool {
    if let Ok(ip) = value.parse::<IpAddr>() {
        return private(ip) || (near && ip.is_loopback());
    }
    value.strip_suffix(".local").is_some_and(|host| {
        (1..=63).contains(&host.len())
            && host.bytes().all(|b| b == b'-' || b.is_ascii_alphanumeric())
    })
}

impl Home {
    pub fn encode(&self) -> String {
        let fields = [
            self.scope.name(),
            &self.workspace,
            &self.secret,
            &self.port.to_string(),
            &self.certificate,
            &self.name,
            &self.addresses.join(","),
        ];
        format!("{PREFIX}{}", fields.join("~"))
    }

    pub fn validate(&self, near: bool) -> Result<()> {
        ensure!(
            hex(&self.workspace, 32)
                && hex(&self.secret, 64)
                && self.port >= 1024
                && (1..=64).contains(&self.name.len())
                && self
                    .name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b)),
            "This code is damaged"
        );
        self.check_addresses(near)?;
        self.tls().map(drop)
    }

    pub fn check_addresses(&self, near: bool) -> Result<()> {
        ensure!(
            (1..=ADDRESSES).contains(&self.addresses.len())
                && self.addresses.iter().all(|a| address(a, near)),
            "Connect both devices to one private network"
        );
        Ok(())
    }

    pub fn tls(&self) -> Result<rustls::ClientConfig> {
        pinned(&self.certificate)
    }
}

#[cfg(test)]
mod home_tests {
    use super::*;

    #[test]
    fn only_private_addresses_are_ever_dialed() {
        for good in ["192.168.1.20", "10.0.0.4", "100.101.9.3", "strixy.local"] {
            assert!(address(good, false), "{good}");
        }
        for bad in [
            "8.8.8.8",
            "127.0.0.1",
            "100.128.0.1",
            "example.com",
            ".local",
            "a b.local",
            "169.254.1.1",
        ] {
            assert!(!address(bad, false), "{bad}");
        }
        assert!(address("127.0.0.1", true));
    }
}
