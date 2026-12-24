use anyhow::{Context, Result, bail, ensure};
use base64::prelude::{BASE64_URL_SAFE_NO_PAD, Engine as _};
use reqwest::Url;
use rustls_platform_verifier::ConfigVerifierExt;
use serde::{Deserialize, Serialize};
use std::{
    net::{IpAddr, TcpStream, ToSocketAddrs},
    time::Duration,
};

pub const PAIR: &str = "/v2/pair";
pub const UNPAIR: &str = "/v2/unpair";

pub fn tls() -> Result<rustls::ClientConfig> {
    Ok(rustls::ClientConfig::with_platform_verifier()?)
}

/// Trust one certificate and nothing else.
pub fn pinned(certificate: &str) -> Result<rustls::ClientConfig> {
    ensure!(certificate.len() <= 850, "Invalid pairing certificate");
    let mut roots = rustls::RootCertStore::empty();
    roots.add(BASE64_URL_SAFE_NO_PAD.decode(certificate)?.into())?;
    Ok(
        rustls::ClientConfig::builder_with_provider(tls()?.crypto_provider().clone())
            .with_safe_default_protocol_versions()?
            .with_root_certificates(roots)
            .with_no_client_auth(),
    )
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    Sync,
    View,
    Control,
}

impl Scope {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Sync => "sync",
            Self::View => "view",
            Self::Control => "control",
        }
    }
    pub fn parse(value: &str) -> Result<Self> {
        match value {
            "sync" => Ok(Self::Sync),
            "view" => Ok(Self::View),
            "control" => Ok(Self::Control),
            _ => bail!("Choose sync, view or control"),
        }
    }
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Link {
    pub scope: Scope,
    pub workspace: String,
    pub secret: String,
    pub local: String,
    pub fallback: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub certificate: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Claim {
    pub scope: Scope,
    pub workspace: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Grant {
    pub claim: Claim,
    pub key: String,
}

fn local_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => a.is_private() || a.is_loopback() || a.is_link_local(),
        IpAddr::V6(a) => a.is_unique_local() || a.is_loopback() || a.is_unicast_link_local(),
    }
}

fn origin(value: &str, local: bool, tunnel: bool) -> Result<Url> {
    ensure!(
        value.len() <= 320 && value.bytes().all(|b| b.is_ascii_graphic() && b != b'~'),
        "Invalid pairing address"
    );
    let url = Url::parse(value)?;
    let host = url.host_str().context("Missing server")?;
    ensure!(
        url.path() == "/"
            && url.username().is_empty()
            && url.password().is_none()
            && url.fragment().is_none()
            && url.query().is_none()
            && (url.scheme() == "https"
                || (tunnel && url.scheme() == "http" && host == "127.0.0.1")),
        "Use an HTTPS origin or a loopback tunnel"
    );
    if local {
        let ip = host.trim_matches(['[', ']']).parse::<IpAddr>();
        ensure!(
            host.rsplit_once('.')
                .is_some_and(|(host, tld)| !host.is_empty() && tld.eq_ignore_ascii_case("local"))
                || ip.is_ok_and(local_ip),
            "Choose a LAN address or a .local hostname first"
        );
    }
    Ok(url)
}

impl Link {
    pub fn parse(raw: &str, tunnel: bool) -> Result<Self> {
        let raw = raw.trim();
        let direct = raw.strip_prefix("p3code://pair#2~");
        let input = raw
            .strip_prefix("tasto://pair#1~")
            .or_else(|| raw.strip_prefix("pbraincode://pair#1~"))
            .or(direct)
            .context("Expected a BooCode invitation")?;
        ensure!(input.len() <= 1024, "Oversized invitation");
        let fields = input.split('~').take(6).collect::<Vec<_>>();
        let [scope, workspace, secret, local, wan] = fields.as_slice() else {
            bail!("Invalid invitation")
        };
        let result = Self {
            scope: Scope::parse(scope)?,
            workspace: (*workspace).into(),
            secret: (*secret).into(),
            local: (*local).into(),
            fallback: (direct.is_none() && !wan.is_empty()).then(|| (*wan).into()),
            certificate: direct.map(|_| (*wan).into()),
        };
        result.validate(tunnel)?;
        Ok(result)
    }

    pub fn validate(&self, tunnel: bool) -> Result<()> {
        ensure!(
            self.workspace.len() == 32
                && self.workspace.bytes().all(|c| c.is_ascii_hexdigit())
                && self.secret.len() == 64
                && self.secret.bytes().all(|c| c.is_ascii_hexdigit()),
            "Invalid pairing data"
        );
        let first = origin(&self.local, true, tunnel)?;
        if self.certificate.is_some() {
            ensure!(
                self.scope != Scope::Sync
                    && self.fallback.is_none()
                    && first.scheme() == "https"
                    && first
                        .host_str()
                        .and_then(|v| v.parse::<std::net::Ipv4Addr>().ok())
                        .is_some_and(|ip| ip.is_private() || (tunnel && ip.is_loopback())),
                "Invalid direct phone address"
            );
            self.phone_tls()?;
        }
        if let Some(second) = &self.fallback {
            ensure!(
                first != origin(second, false, tunnel)?,
                "Choose two different addresses"
            );
        }
        Ok(())
    }

    pub fn phone_tls(&self) -> Result<rustls::ClientConfig> {
        self.certificate.as_deref().map_or_else(tls, pinned)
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
                && grant.key.len() == 64
                && grant.key.bytes().all(|c| c.is_ascii_hexdigit()),
            "Unexpected pairing response"
        );
        self.secret = grant.key;
        Ok(())
    }

    // Only a failed local TCP probe can select another route. No HTTP replay.
    pub fn route(&self, tunnel: bool) -> Result<&str> {
        self.validate(tunnel)?;
        let Some(second) = self.fallback.as_deref() else {
            return Ok(&self.local);
        };
        let first = origin(&self.local, true, tunnel)?;
        let host = first
            .host_str()
            .context("Missing server")?
            .trim_matches(['[', ']']);
        let port = first.port_or_known_default().context("Missing port")?;
        if let Ok(addrs) = (host, port).to_socket_addrs() {
            for addr in addrs.take(4) {
                ensure!(local_ip(addr.ip()), "Unexpected LAN address");
                if TcpStream::connect_timeout(&addr, Duration::from_millis(900)).is_ok() {
                    return Ok(&self.local);
                }
            }
        }
        Ok(second)
    }
}
