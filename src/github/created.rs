//! Verify creation events without blocking the provider's output or steering channel.
mod command;
pub(crate) use command::{Candidate, Intent};

use super::{
    Query, Section, fetch,
    links::{Location, remember, snapshot},
};
use crate::{Output, Result, alerts, turn::Watch};
use rusqlite::params;
use std::time::Duration;
use tokio::task::JoinSet;

struct Verified {
    pr: Location,
    title: String,
    status: String,
}

#[derive(Default)]
pub(crate) struct Checks(JoinSet<Option<Verified>>);

impl Checks {
    pub(crate) fn verify(
        &mut self,
        watch: &Watch,
        candidate: Candidate,
        emit: &mut impl FnMut(Output<'_>),
    ) {
        if self.submit(watch, candidate).is_err() {
            emit(Output::Progress(
                "Could not check a pull request. Link its URL in GitHub.",
            ));
        }
    }

    fn submit(&mut self, watch: &Watch, Candidate { id, pr }: Candidate) -> Result<()> {
        let url = pr.url();
        let saved = watch.change(
            "INSERT OR IGNORE INTO github_creations(turn,item,url)
             SELECT turn,?3,?4 FROM live_turns WHERE thread=?1 AND turn=?2 AND stopping=0
             AND (SELECT count(*) FROM github_creations WHERE turn=?2)<16
             AND NOT EXISTS(SELECT 1 FROM github_links WHERE thread=?1 AND url=?4)",
            params![watch.id, watch.turn, id.to_hex().as_str(), url],
        )?;
        if saved == 1 {
            self.0.spawn(async move {
                for _ in 0..2 {
                    let request = fetch(
                        pr.repo.clone(),
                        Query {
                            section: Section::Pr,
                            number: pr.number,
                            ..Query::default()
                        },
                    );
                    if let Ok(Ok(page)) =
                        tokio::time::timeout(Duration::from_secs(2), request).await
                        && page.entries.first().is_some_and(|e| e.head.is_some())
                        && let Ok((title, status)) = snapshot(&page)
                    {
                        return Some(Verified {
                            pr,
                            title,
                            status: status.to_owned(),
                        });
                    }
                }
                None
            });
        }
        Ok(())
    }

    pub(crate) async fn finish(&mut self, watch: &Watch, emit: &mut impl FnMut(Output<'_>)) {
        for _ in 0..16 {
            if !self.pending() {
                break;
            }
            self.next(watch, emit).await;
        }
    }

    pub(crate) fn pending(&self) -> bool {
        !self.0.is_empty()
    }

    pub(crate) async fn next(&mut self, watch: &Watch, emit: &mut impl FnMut(Output<'_>)) {
        let Some(Ok(Some(result))) = self.0.join_next().await else {
            emit(Output::Progress(
                "Could not verify a created pull request. Link its URL in GitHub.",
            ));
            return;
        };
        match result.record(watch) {
            Ok(true) => emit(Output::Progress(&format!(
                "Linked {} #{}",
                result.pr.repo, result.pr.number
            ))),
            Ok(false) => (),
            Err(_) => emit(Output::Progress(
                "Could not save a pull request. Check Linked items.",
            )),
        }
    }
}

impl Verified {
    fn record(&self, watch: &Watch) -> Result<bool> {
        watch.write(|tx| {
            let url = self.pr.url();
            let n = tx.execute(
                "INSERT OR IGNORE INTO github_links(thread,url,title)
             SELECT thread,url,?4 FROM github_creations JOIN live_turns USING(turn)
             WHERE thread=?1 AND turn=?2 AND url=?3 AND stopping=0 AND withdrawn=0
             AND (SELECT count(*) FROM github_links WHERE thread=?1)<256",
                params![watch.id, watch.turn, url, self.title],
            )?;
            if n == 0 {
                return Ok(false);
            }
            remember(tx, watch.id, &url, &self.status)?;
            if watch.inbox.as_ref().is_some_and(|i| i.tag.is_some()) {
                alerts::claim_created(tx, watch.id, &self.pr.repo, self.pr.number)?;
            }
            Ok(true)
        })
    }
}
