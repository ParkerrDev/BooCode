use crate::access::{USAGE, read_key};
use anyhow::{Context, Result, ensure};
use omarchycode::{Settings, Store};
use reqwest::{Client, Url, header, redirect};
use serde::{Deserialize, Serialize};
use std::{env, path::Path, time::Duration};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bundle {
    settings: Settings,
    prompts: Vec<String>,
    truncated: bool,
}

impl Bundle {
    pub fn export(store: &Store) -> omarchycode::Result<Self> {
        let mut prompts = store.prompts("")?;
        let mut size = 0_usize;
        let original = prompts.len();
        let retain = prompts
            .iter()
            .take_while(|prompt| {
                size = size.saturating_add(prompt.len());
                size <= 4 * 1024 * 1024
            })
            .count();
        prompts.truncate(retain);
        Ok(Self {
            settings: store.settings()?,
            prompts,
            truncated: original > retain || original == 500,
        })
    }

    pub fn save(mut self, store: &Store) -> Result<usize> {
        let profiles = store.profiles()?;
        self.settings.provider = self
            .settings
            .provider
            .filter(|name| profiles.iter().any(|p| p.name == *name));
        ensure!(self.prompts.len() <= 500, "Unexpected number of prompts");
        for body in &self.prompts {
            omarchycode::validate_body(body)?;
        }
        store.save_settings(&self.settings)?;
        store
            .import_prompts(&self.prompts)
            .context("Saved settings but could not import prompts")
    }
}

fn endpoint(origin: &str) -> Result<Url> {
    let mut url = Url::parse(origin)?;
    ensure!(
        url.host_str().is_some()
            && url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none()
            && url.path() == "/",
        "Enter only the server origin"
    );
    ensure!(
        url.scheme() == "https" || (url.scheme() == "http" && url.host_str() == Some("127.0.0.1")),
        "Use HTTPS or a local tunnel"
    );
    url.set_path("/v1/sync");
    Ok(url)
}

pub async fn fetch(origin: &str, auth: String) -> Result<Bundle> {
    let url = endpoint(origin)?;
    let client = Client::builder()
        .no_proxy()
        .redirect(redirect::Policy::none())
        .timeout(Duration::from_secs(30))
        .build()?;
    let mut response = client
        .get(url)
        .header(header::AUTHORIZATION, auth)
        .send()
        .await?;
    ensure!(
        response.status() == reqwest::StatusCode::OK,
        "Server returned {}",
        response.status()
    );
    let mut data = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        ensure!(
            data.len().saturating_add(chunk.len()) <= 25 * 1024 * 1024,
            "Sync response too large"
        );
        data.try_reserve(chunk.len())?;
        data.extend_from_slice(&chunk);
    }
    Ok(serde_json::from_slice(&data)?)
}

pub async fn pull() -> Result<(usize, bool)> {
    let mut args = env::args_os().skip(2);
    let file = args.next().context(USAGE)?;
    let server = args.next().context(USAGE)?;
    ensure!(args.next().is_none(), USAGE);
    let auth = read_key(Path::new(&file))?;
    let bundle = fetch(server.to_str().context(USAGE)?, auth).await?;
    let capped = bundle.truncated;
    Ok((bundle.save(&Store::open()?)?, capped))
}

#[cfg(test)]
mod tests {
    use super::endpoint;

    #[test]
    fn refuses_insecure_hosts_and_credentials_in_urls() {
        assert!(endpoint("https://computer.example").is_ok());
        assert!(endpoint("http://127.0.0.1:7127").is_ok());
        for bad in [
            "http://computer.example",
            "file:///tmp",
            "https://user@example.org",
            "https://computer.example?token=1",
            "https://computer.example/path",
        ] {
            assert!(endpoint(bad).is_err());
        }
    }
}
