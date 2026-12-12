use super::{Incident, Result, Store, check, params};
use crate::{alerts::get, github::file_issue, rpc::invalid};
use serde::Deserialize;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Destination {
    Omarchy,
    Code,
}

impl Destination {
    #[must_use]
    pub const fn repo(self) -> &'static str {
        match self {
            Self::Omarchy => "omacom/omarchy",
            Self::Code => "ParkerrDev/pBrainCode",
        }
    }
}

#[derive(Debug)]
pub struct Preview {
    report: Incident,
    repo: &'static str,
    owner: String,
    title: String,
    body: String,
    similar: String,
}

impl Preview {
    #[must_use]
    pub fn display(&self) -> String {
        format!(
            "{} as @{}\n\n{}\n\n{}\n\n{}",
            self.repo, self.owner, self.title, self.body, self.similar
        )
    }

    /// Publish exactly the reviewed issue, consuming this approval.
    /// # Errors
    /// Refuses changed credentials, changed incidents and repeat submissions.
    pub fn approve(self, store: &Store) -> Result<String> {
        let rt = runtime()?;
        check(
            rt.block_on(login())? == self.owner,
            "GitHub account changed. Review again.",
        )?;
        let id = self.report.id;
        let repo = self.repo;
        store.write(|db|check(db.execute(
            "UPDATE incidents SET status='submitting',repository=? WHERE id=? AND occurrences=? AND status='open'
            AND component=? AND symptom=? AND last_seen=? AND source=?",
            params![repo,id,self.report.occurrences,self.report.component,self.report.symptom,self.report.last_seen,self.report.source])? == 1,
            "This report changed. Reopen it before publishing."))?;
        let reply = rt.block_on(file_issue(repo, self.title, self.body));
        let state = if reply.is_ok() {
            "published"
        } else {
            "unconfirmed"
        };
        store.write(|db| {
            check(
                db.execute(
                    "UPDATE incidents SET status=?,issue=? WHERE id=? AND status='submitting'",
                    params![state, reply.as_ref().ok(), id],
                )? == 1,
                "Could not save the receipt. Check GitHub.",
            )
        })?;
        let number = reply.map_err(|_| {
            invalid("Delivery unconfirmed. Check GitHub before taking further action.")
        })?;
        Ok(format!("https://github.com/{repo}/issues/{number}"))
    }
}

fn runtime() -> Result<tokio::runtime::Runtime> {
    Ok(tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?)
}

async fn login() -> Result<String> {
    let mut auth = tokio::process::Command::new("gh");
    auth.args(["auth", "status", "--active", "--hostname", "github.com"])
        .env("GH_PROMPT_DISABLED", "1")
        .env("GH_NO_UPDATE_NOTIFIER", "1");
    crate::rpc::exchange(auth, None)
        .await
        .map_err(|_| invalid("Check gh auth status before preparing a public issue."))?;
    let value = get("user", "{login}")
        .await
        .map_err(|_| invalid("Check your GitHub connection and gh auth status."))?;
    let login = crate::rpc::string(&value, "login")?;
    check(
        login.len() <= 64
            && !login.is_empty()
            && login
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-'),
        "Invalid GitHub login",
    )?;
    Ok(login.to_owned())
}

#[derive(Deserialize)]
struct Matches {
    incomplete_results: bool,
    total_count: usize,
    items: Vec<Similar>,
}

#[derive(Deserialize)]
struct Similar {
    number: u64,
    repository_url: String,
    state: String,
    title: String,
}

async fn duplicates(repo: &str, component: &str, title: &str) -> Result<String> {
    use std::fmt::Write;
    let mut query = String::new();
    for b in component.bytes().take(256) {
        write!(query, "%{b:02X}").map_err(|_| invalid("Invalid component"))?;
    }
    let path = format!(
        "search/issues?q=repo%3A{repo}%20is%3Aissue%20in%3Atitle%20%22{query}%22&per_page=20"
    );
    let result: Matches = serde_json::from_value(
        get(
            &path,
            "{incomplete_results,total_count,items:[.items[]|{number,repository_url,state,title}]}",
        )
        .await?,
    )?;
    check(
        !result.incomplete_results
            && result.items.len() <= 20
            && result.items.len() == result.total_count.min(20),
        "Incomplete GitHub search. Try again.",
    )?;
    let mut lines = vec![format!(
        "Open and closed issues matching {component} · {} of {}",
        result.items.len(),
        result.total_count
    )];
    for item in result.items {
        check(
            item.number > 0
                && matches!(item.state.as_str(), "open" | "closed")
                && item
                    .repository_url
                    .eq_ignore_ascii_case(&format!("https://api.github.com/repos/{repo}")),
            "Unexpected search result",
        )?;
        check(
            !item.title.trim().eq_ignore_ascii_case(title),
            &format!("Issue #{} has this title. Check it on GitHub.", item.number),
        )?;
        lines.push(format!(
            "#{} · {} · {}",
            item.number,
            item.state,
            super::label(&item.title)
        ));
    }
    Ok(lines.join("\n"))
}

fn visible(value: &str) -> bool {
    !value.chars().any(|c| {
        (c.is_control() && c != '\n')
            || matches!(c,'\u{202A}'..='\u{202E}'|'\u{2066}'..='\u{2069}'|'\u{200B}'..='\u{200F}')
    })
}

fn system() -> String {
    let mut details = format!(
        "{} {} · pBrainCode {}",
        std::env::consts::OS,
        std::env::consts::ARCH,
        env!("CARGO_PKG_VERSION")
    );
    if let Ok(version) = std::fs::read_to_string("/usr/share/omarchy/version") {
        details.push_str(" · Omarchy ");
        details.push_str(&super::label(&version));
    }
    details
}

impl Incident {
    /// Check open and closed issues before showing a read-only publication preview.
    /// # Errors
    /// Rejects missing evidence, duplicate titles and invalid responses.
    pub fn preview(&self, target: Destination, title: &str, evidence: &str) -> Result<Preview> {
        let title = title.trim();
        let evidence = evidence.trim();
        check(self.status == "open", "Reopen the reports inbox.")?;
        check(
            !title.is_empty() && title.len() <= 256 && !title.contains('\n') && visible(title),
            "Enter a short, single-line title.",
        )?;
        check(
            !evidence.is_empty() && evidence.len() <= 8192 && visible(evidence),
            "Enter reproduction steps and evidence in up to 8 KiB.",
        )?;
        let repo = target.repo();
        let rt = runtime()?;
        let owner = rt.block_on(login())?;
        let similar = rt.block_on(duplicates(repo, &self.component, title))?;
        let body = format!(
            "## System details\n\n{}\n\n## What happened\n\n{} ({})\n\n## Reproduction and evidence\n\n{evidence}",
            system(),
            self.title(),
            self.frequency()
        );
        Ok(Preview {
            report: self.clone(),
            repo,
            owner,
            title: title.into(),
            body,
            similar,
        })
    }
}
