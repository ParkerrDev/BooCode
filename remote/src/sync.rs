mod alerts;
pub(crate) mod back;
mod catalog;
pub(crate) mod drafts;
mod interface;
pub(crate) mod links;
pub(crate) mod receipt;
mod settings;
mod state;
pub(crate) mod threads;

use anyhow::{Result, bail, ensure};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, State},
    http::StatusCode,
    routing::{get, post},
};
use omarchycode::{Settings, Store};
use reqwest::{Client, ClientBuilder, RequestBuilder, Url, header, redirect};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::time::Duration;

use crate::{Shared, api::blocking};
use catalog::{Exchange, Page, Receipt};
pub use settings::{Conflict, Resolve};
use settings::{Hello, Proposal};
use state::Checkpoint;
pub(crate) use state::identity;

const SYNC: &str = "/v2/sync";
const PROMPTS: &str = "/v2/sync/prompts";
pub const PULL: &str = "/v1/sync";

pub fn routes() -> Router<Shared> {
    Router::new()
        .route(SYNC, get(hello).post(preferences))
        .route(receipt::PATH, post(receipt::settle))
        .route(PROMPTS, post(exchange))
        .route(drafts::PATH, post(drafts::exchange))
        .route(alerts::PATH, post(alerts::exchange))
        .route(threads::PATH, post(threads::exchange))
        .route(back::PATH, post(back::meet))
        .route(links::PATH, get(links::offers).post(links::exchange))
        .layer(DefaultBodyLimit::max(catalog::REQUEST_LIMIT))
}

async fn hello(
    State(s): State<Shared>,
    headers: axum::http::HeaderMap,
) -> Result<Json<Hello>, StatusCode> {
    blocking(&s, move |store| {
        Ok::<_, anyhow::Error>(Hello {
            receipts: headers
                .get("x-p3-settings-receipts")
                .filter(|v| *v == "1")
                .map(|_| 1),
            draft_versions: headers
                .get("x-p3-draft-versions")
                .filter(|v| *v == "1")
                .map(|_| 1),
            draft_projects: headers
                .get("x-p3-drafts")
                .filter(|v| *v == "1")
                .map(|_| store.draft_projects())
                .transpose()?,
            interface: headers
                .get("x-tasto-preferences")
                .filter(|value| *value == "1")
                .map(|_| store.interface())
                .transpose()?,
            alert_receipts: headers.contains_key("x-pbraincode-alerts").then_some(1),
            threads: headers.contains_key("x-boocode-threads").then_some(1),
            id: identity(&store)?,
            settings: store.settings()?,
        })
    })
    .await
    .map(Json)
}

async fn preferences(
    State(s): State<Shared>,
    Json(p): Json<Proposal>,
) -> Result<Json<bool>, StatusCode> {
    blocking(&s, move |store| {
        ensure!(identity(&store)? == p.id, "Different workspace");
        p.apply(&store)
    })
    .await
    .map(Json)
}

async fn exchange(
    State(s): State<Shared>,
    Json(page): Json<Exchange>,
) -> Result<Json<Receipt>, StatusCode> {
    blocking(&s, move |store| {
        ensure!(identity(&store)? == page.id, "Different workspace");
        page.apply(&store)
    })
    .await
    .map(Json)
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bundle {
    settings: Settings,
    prompts: Vec<String>,
    truncated: bool,
}

pub async fn export(State(s): State<Shared>) -> Result<Json<Bundle>, StatusCode> {
    blocking(&s, |store| Bundle::export(&store)).await.map(Json)
}

impl Bundle {
    fn export(store: &Store) -> omarchycode::Result<Self> {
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
}

pub struct Peer {
    client: Client,
    origin: Url,
    auth: header::HeaderValue,
    pub expected: Option<String>,
}

#[derive(Default)]
pub struct Report {
    pub legacy: bool,
    pub imported: usize,
    pub exported: usize,
    pub incomplete: bool,
    pub provider_skipped: bool,
    pub link_lists: usize,
    pub missing_links: usize,
}

impl Peer {
    pub fn new(server: &str, bearer: &str) -> Result<Self> {
        let client = Client::builder().use_preconfigured_tls(crate::link::tls()?);
        Self::over(client, server, bearer)
    }

    /// A computer known by its own certificate, at the address it answers.
    pub fn at_home(home: &crate::home::Home, near: bool) -> Result<Self> {
        let client = Client::builder()
            .use_preconfigured_tls(home.tls()?)
            .resolve(crate::home::NAME, home.reach(near)?);
        Self::over(client, &home.origin(), &format!("Bearer {}", home.secret))
    }

    fn over(client: ClientBuilder, server: &str, bearer: &str) -> Result<Self> {
        let origin = Url::parse(server)?;
        ensure!(
            origin.host_str().is_some()
                && origin.username().is_empty()
                && origin.password().is_none()
                && origin.query().is_none()
                && origin.fragment().is_none()
                && origin.path() == "/",
            "Enter only the server origin"
        );
        ensure!(
            origin.scheme() == "https"
                || (origin.scheme() == "http" && origin.host_str() == Some("127.0.0.1")),
            "Use HTTPS or a local tunnel"
        );
        let client = client
            .retry(reqwest::retry::never())
            .no_proxy()
            .redirect(redirect::Policy::none())
            .timeout(Duration::from_secs(30))
            .build()?;
        let mut auth = header::HeaderValue::from_str(bearer)?;
        auth.set_sensitive(true);
        Ok(Self {
            client,
            origin,
            auth,
            expected: None,
        })
    }

    async fn request<T: DeserializeOwned>(
        &self,
        request: RequestBuilder,
        limit: usize,
    ) -> Result<T> {
        let mut response = request
            .header(header::AUTHORIZATION, self.auth.clone())
            .send()
            .await?;
        match response.status() {
            StatusCode::OK => (),
            StatusCode::UNAUTHORIZED => bail!("The computer rejected this key"),
            StatusCode::FORBIDDEN => bail!("Start the gateway with --sync to permit two-way sync"),
            StatusCode::CONFLICT => bail!(
                "The workspace changed or rejected the update. Review both settings and retry."
            ),
            status => bail!("Server returned {status}"),
        }
        let mut data = Vec::new();
        for _ in 0..=limit {
            let Some(chunk) = response.chunk().await? else {
                return Ok(serde_json::from_slice(&data)?);
            };
            ensure!(
                data.len().saturating_add(chunk.len()) <= limit,
                "Sync response too large"
            );
            data.try_reserve(chunk.len())?;
            data.extend_from_slice(&chunk);
        }
        bail!("Too many sync response chunks")
    }

    /// A request with this computer's key on it.
    pub(crate) fn open(&self, path: &str, body: Option<(&str, Vec<u8>)>) -> Result<RequestBuilder> {
        let at = self.origin.join(path)?;
        let request = match body {
            Some((mime, data)) => self
                .client
                .post(at)
                .header(header::CONTENT_TYPE, mime)
                .body(data),
            None => self.client.get(at),
        };
        Ok(request.header(header::AUTHORIZATION, self.auth.clone()))
    }

    pub(crate) async fn post<T: DeserializeOwned>(
        &self,
        path: &str,
        body: &impl Serialize,
    ) -> Result<T> {
        let request = self
            .client
            .post(self.origin.join(path)?)
            .header(header::CONTENT_TYPE, "application/json")
            .body(serde_json::to_vec(body)?);
        self.request(request, catalog::REQUEST_LIMIT).await
    }

    /// Trade a code for a key and say which computer this one is.
    pub(crate) async fn introduce(
        &self,
        claim: &crate::link::Claim,
        own: &str,
    ) -> Result<crate::link::Grant> {
        let request = self
            .client
            .post(self.origin.join(crate::link::PAIR)?)
            .header(header::CONTENT_TYPE, "application/json")
            .header(crate::grants::COMPUTER, own)
            .body(serde_json::to_vec(claim)?);
        self.request(request, catalog::REQUEST_LIMIT).await
    }

    pub async fn pull(&self, store: &Store) -> Result<Report> {
        let local = store.settings()?;
        let request = self.client.get(self.origin.join(PULL)?);
        let mut bundle: Bundle = self.request(request, 25 * 1024 * 1024).await?;
        let provider_skipped = !settings::available(store, &bundle.settings)?;
        if provider_skipped {
            bundle.settings.provider = None;
        }
        ensure!(bundle.prompts.len() <= 500, "Unexpected number of prompts");
        for body in &bundle.prompts {
            omarchycode::validate_body(body)?;
        }
        ensure!(
            store.compare_exchange_settings(&local, &bundle.settings)?,
            "Local settings changed during pull"
        );
        Ok(Report {
            imported: store.import_prompts(&bundle.prompts)?,
            incomplete: bundle.truncated,
            provider_skipped,
            ..Report::default()
        })
    }

    pub(crate) async fn handshake(&self) -> Result<Hello> {
        let hello: Hello = self
            .request(
                self.client
                    .get(self.origin.join(SYNC)?)
                    .header("x-pbraincode-alerts", "1")
                    .header("x-boocode-threads", "1")
                    .header("x-p3-drafts", "1")
                    .header("x-p3-draft-versions", "1")
                    .header("x-p3-settings-receipts", "1")
                    .header("x-tasto-preferences", "1"),
                catalog::REQUEST_LIMIT,
            )
            .await?;
        let id = hello.id;
        ensure!(
            self.expected
                .as_ref()
                .is_none_or(|value| *value == format!("{:032x}", u128::from_be_bytes(id))),
            "Different paired workspace"
        );
        Ok(hello)
    }

    pub async fn sync(&self, store: &Store, resolve: Resolve) -> Result<Report> {
        let mut hello = self.handshake().await?;
        let id = hello.id;
        let mut checkpoint = Checkpoint::open(store, id)?;
        if self.recover(store, &mut checkpoint, &hello).await? {
            hello = self.handshake().await?;
            ensure!(
                id == hello.id,
                "Different workspace after settings recovery"
            );
        }
        let projects = hello.draft_projects.take();
        let versions = hello.draft_versions == Some(1);
        if hello.threads == Some(1) {
            self.sync_threads(store, id).await?;
        }
        if hello.alert_receipts == Some(1) {
            self.sync_alerts(store, id, &checkpoint).await?;
        }
        let legacy = hello.interface.is_none();
        let shared = self
            .preferences(store, &mut checkpoint, hello, resolve)
            .await?;
        if let Some(projects) = projects {
            self.sync_drafts(store, id, &checkpoint, (&projects, versions))
                .await?;
        }
        let mut report = Report {
            legacy,
            provider_skipped: !shared,
            ..Report::default()
        };
        if self.expected.is_some() {
            self.sync_links(store, &mut report, None).await?;
        }
        self.sync_catalog(store, checkpoint, id, report).await
    }

    async fn sync_catalog(
        &self,
        store: &Store,
        mut checkpoint: Checkpoint,
        id: state::Identity,
        mut report: Report,
    ) -> Result<Report> {
        for _ in 0..128 {
            let pos = &mut checkpoint.position;
            let mut local = Page::read(store, pos.sent)?;
            let uploaded = local.prompts.len();
            let request = Exchange {
                id,
                after: pos.received,
                prompts: local.prompts,
            };
            let Receipt { page, imported } = self.post(PROMPTS, &request).await?;
            ensure!(
                imported <= uploaded && page.next >= pos.received,
                "Invalid sync receipt"
            );
            ensure!(
                page.next > pos.received || (!page.more && page.prompts.is_empty()),
                "Invalid sync cursor"
            );
            let added = catalog::receive(store, &page.prompts, &mut local.next)?;
            if pos.sent != local.next || pos.received != page.next {
                pos.sent = local.next;
                pos.received = page.next;
                checkpoint.save()?;
            }
            report.exported = report.exported.saturating_add(imported);
            report.imported = report.imported.saturating_add(added);
            if !local.more && !page.more {
                return Ok(report);
            }
        }
        report.incomplete = true;
        Ok(report)
    }
}
