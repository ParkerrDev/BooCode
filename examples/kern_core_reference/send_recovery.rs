// The fixture compiler places this module inside the desktop fixture so
// the original snapshot method can inspect its private queue and job.
mod recovery {
    use super::{Citation, Pane, Queue, Studio, Submission, Worker, destination};
    use anyhow::{Context, Result, ensure};
    use omarchycode::{Client, DeliveryTarget, Session, Store};
    use serde::{Deserialize, Serialize};
    use std::{fmt::Write, fs, path::Path};

    #[derive(Serialize, Deserialize)]
    struct SavedPane {
        draft: String,
        queue: Queue,
        quotes: Vec<Citation>,
        files: Vec<omarchycode::DraftFile>,
        organizer: bool,
    }

    impl From<&Pane> for SavedPane {
        fn from(pane: &Pane) -> Self {
            Self {
                draft: pane.draft.text.clone(),
                queue: pane.queue.clone(),
                quotes: pane.quotes.clone(),
                files: pane.files.clone(),
                organizer: pane.organizer,
            }
        }
    }

    impl Submission {
        fn original_prompt(&self) -> &str {
            &self.prompt
        }
    }

    impl SavedPane {
        // @snapshot@
    }

    fn digest(bytes: &[u8; 32]) -> Result<String> {
        let mut value = String::with_capacity(64);
        for byte in bytes {
            write!(value, "{byte:02x}")?;
        }
        Ok(value)
    }

    fn target(value: Option<&DeliveryTarget>) -> Result<String> {
        match value {
            None => Ok("- -".into()),
            Some(DeliveryTarget::Bound { route, after }) => Ok(format!(
                "{} {}",
                digest(route)?,
                after
                    .as_ref()
                    .map(digest)
                    .transpose()?
                    .unwrap_or_else(|| "-".into())
            )),
            Some(DeliveryTarget::Legacy(_)) => anyhow::bail!("legacy target"),
        }
    }

    fn checkpoint(root: &Path, store: &Store, app: &Studio, name: &str) -> Result<()> {
        let session = Session::reserve(store, Client::Desktop)?;
        let expected = SavedPane::snapshot(app, &app.active, None)?;
        session.save(&expected)?;
        drop(session);
        let saved = Session::reserve(store, Client::Desktop)?
            .load::<SavedPane>()?
            .context("private pane")?;
        saved.queue.validate(Some(41))?;
        ensure!(!saved.queue.running && saved.draft == expected.draft);
        let mut traced = format!(
            "{} {}\n{}",
            saved.queue.items.len(),
            saved.draft.len(),
            saved.draft
        );
        for item in saved.queue.items.iter().take(9) {
            ensure!(item.awaiting.is_none());
            write!(
                traced,
                "{} {}\n{}",
                target(item.delivery.as_ref())?,
                item.prompt.len(),
                item.prompt
            )?;
        }
        fs::write(root.join(format!("restart-{name}.out")), traced)?;
        Ok(())
    }

    pub(super) fn freeze(root: &Path) -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path())?;
        let mut app = Studio {
            worker: Some(Worker),
            store: Some(super::Store(0)),
            ..Studio::default()
        };
        app.active.number = 1;
        app.active.target.thread = Some(41);
        let first = "夏🦀\rline\ne\u{301}\tend";
        app.action("edit", first, 0)?;
        app.action("start", "", 0)?;
        checkpoint(root, &store, &app, "first")?;
        app.action("edit", "typing", 0)?;
        checkpoint(root, &store, &app, "collision")?;
        app.action("edit", "", 0)?;
        app.action("release", "", 0)?;
        for text in ["next אב", "last"] {
            app.action("edit", text, 0)?;
            app.action("start", "", 0)?;
        }
        app.action("ack", "", 0)?;
        app.action("edit", "newer\n", 0)?;
        checkpoint(root, &store, &app, "accepted")?;
        app.action("done", "", 0)?;
        checkpoint(root, &store, &app, "follow")?;
        app.action("amend", "changed\t🦀", 0)?;
        checkpoint(root, &store, &app, "amended")?;
        fs::write(root.join("destination.out"), target(Some(&destination(1)))?)?;
        Ok(())
    }
}
