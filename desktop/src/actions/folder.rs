use super::{Response, Use};
use crate::{
    Action, Event, Studio,
    controls::{LABEL, TITLE, button},
};
use rune::{El, col, row, text};

impl Studio {
    /// Why the list could not load. A replaced folder comes with its way out.
    pub(super) fn action_error(&self, error: &str) -> El {
        let c = self.data.colors;
        if !error.contains(omarchycode::REPLACED) {
            return text(format!("Could not load project actions. {error}"))
                .font(LABEL)
                .color(c.error)
                .wrap();
        }
        col()
            .min_w(0.)
            .gap(8.)
            .child(
                text("This project’s folder was replaced")
                    .font(TITLE)
                    .color(c.text)
                    .wrap(),
            )
            .child(
                text(format!(
                    "{} is not the folder BooCode used before. Check what is in it first.",
                    self.library.root
                ))
                .font(LABEL)
                .color(c.muted)
                .wrap(),
            )
            .child(
                row().child(
                    button(
                        "accept-folder",
                        "Use this folder",
                        c,
                        Action::Use(Use::Reconnect),
                    )
                    .fill(c.tint)
                    .child(text("Use this folder").font(LABEL).color(c.text)),
                ),
            )
    }

    pub(super) fn accept_folder(&mut self) {
        let replaced = self
            .library
            .error
            .as_deref()
            .is_some_and(|e| e.contains(omarchycode::REPLACED));
        let Some(worker) = &self.worker else { return };
        if !replaced || self.library.loading {
            return;
        }
        let generation = self.library.generation.saturating_add(1);
        self.library.generation = generation;
        self.library.loading = true;
        self.library.error = None;
        let (project, root) = (self.active.target.project, self.library.root.clone());
        let job = worker.task(move |store| {
            let result = store.reconnect(project, &root).map_err(|e| e.to_string());
            Event::Actions(Box::new(Response::Reconnected(generation, result)))
        });
        if let Err(error) = job {
            self.action_result(Response::Reconnected(generation, Err(error.to_string())));
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{check::click, tests::workspace};
    use anyhow::Result;

    #[test]
    fn only_a_replaced_folder_offers_to_use_it() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut rt = workspace(&dir, 1)?;
        click(&mut rt, "pane-1/actions")?;
        for (error, offered) in [
            ("Folder unavailable or moved: /work".to_owned(), false),
            (format!("{}: /work", omarchycode::REPLACED), true),
        ] {
            rt.update(|s, tx| {
                s.library.loading = false;
                s.library.error = Some(error);
                tx.settle();
            });
            rt.frame(0.);
            assert_eq!(rt.find("accept-folder").is_some(), offered);
        }
        Ok(())
    }
}
