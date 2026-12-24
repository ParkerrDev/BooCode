//! Start over: everything is put aside, and the app comes back as it is on
//! the day it is installed. The core moves the files. This asks first, closes
//! the app and starts it again, because nothing may be open meanwhile.
use crate::{
    Action, Panel, Studio,
    clock::moment,
    controls::{BODY, LABEL, button, primary},
    settings::{OptionInput as Input, rows::Line},
    storage::size,
};
use omarchycode::setup::{self, Earlier, KEPT};
use rune::{El, Tx, col, el, row, text};
use std::ffi::OsStr;

const OVER: &str = "--start-over";
const BACK: &str = "--bring-back";

/// How the app is started to begin from nothing, or to take that back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    Over,
    /// The setup that was put aside at this moment.
    Back(u64),
}

impl Turn {
    pub fn words(self) -> Vec<String> {
        match self {
            Self::Over => vec![OVER.into()],
            Self::Back(moment) => vec![BACK.into(), moment.to_string()],
        }
    }
}

/// Do what the app was started for, before anything is open. What went wrong
/// comes back in words.
pub fn begin() -> Option<String> {
    let mut words = std::env::args_os().skip(1);
    let word = words.next()?;
    if word == OsStr::new(OVER) {
        let error = setup::reset().err()?;
        return Some(format!("Nothing was reset. {error}."));
    }
    if word == OsStr::new(BACK) {
        let moment = words.next().and_then(|w| w.to_str()?.parse().ok());
        let error = setup::undo(moment).err()?;
        return Some(format!("Nothing came back. {error}."));
    }
    None
}

fn count(all: usize, one: &str) -> String {
    format!("{all} {one}{}", if all == 1 { "" } else { "s" })
}

fn sum(all: &[Earlier]) -> String {
    size(all.iter().fold(0, |sum, e| sum.saturating_add(e.bytes)))
}

impl Studio {
    pub fn read_earlier(&mut self) {
        let Some(store) = &self.store else { return };
        self.update.earlier = store.earlier();
        self.update.untouched = !self.update.earlier.is_empty() && store.untouched();
    }

    fn fresh_button(&self, key: &str, title: &str, word: &str, action: Action) -> El {
        let c = self.data.colors;
        button(key, title, c, action)
            .h(30.)
            .px(10.)
            .center()
            .border(1., c.line)
            .child(text(word.to_owned()).font(LABEL).color(c.text))
    }

    /// The reset, and the ways back while nothing new would be lost.
    pub fn fresh_rows(&self) -> Vec<El> {
        let c = self.data.colors;
        let show = Action::Show(Panel::Fresh);
        let reset = self.fresh_button("factory-reset", "Factory reset", "Reset…", show);
        let words = "Start again as a new person would. Your threads are kept in backups.";
        let mut rows = vec![Line::new("fresh", "Factory reset", words).show(c, reset)];
        let earlier = &self.update.earlier;
        if earlier.is_empty() {
            return rows;
        }
        let mut kept = format!(
            "{}, {}. {KEPT} at most. Delete old ones from the backups folder.",
            count(earlier.len(), "setup"),
            sum(earlier)
        );
        if !self.update.untouched {
            kept.push_str(" Reset first to bring one back.");
        }
        let open = Action::Option(Input::Reveal);
        let open = self.fresh_button("open-backups", "Open the workspace folder", "Open", open);
        rows.push(Line::new("kept", "Before earlier resets", &kept).show(c, open));
        if self.update.untouched {
            rows.extend(earlier.iter().map(|e| self.back_row(*e)));
        }
        rows
    }

    fn back_row(&self, e: Earlier) -> El {
        let title = format!("Undo the reset of {}", moment(e.at));
        let words = format!(
            "Brings back {}, {}.",
            count(e.threads, "thread"),
            size(e.bytes)
        );
        let key = format!("undo-reset-{}", e.moment);
        let back = Action::Turn(Turn::Back(e.moment));
        Line::new(&key, &title, &words).show(
            self.data.colors,
            self.fresh_button(&key, &title, "Undo", back),
        )
    }

    pub fn fresh_view(&self) -> El {
        let c = self.data.colors;
        let busy = !self.jobs.is_empty();
        let earlier = &self.update.earlier;
        let full = earlier.len() >= KEPT;
        let words = if busy {
            "Agents are still working here. Stop them first.".into()
        } else if full {
            format!(
                "{KEPT} earlier setups are kept, {}. Delete some from the backups folder first.",
                sum(earlier)
            )
        } else {
            "BooCode restarts on its welcome page. Threads, accounts, settings and paired devices move to backups. Settings can bring them back.".to_owned()
        };
        col()
            .gap(20.)
            .child(text(words).font(BODY).color(c.muted).wrap())
            .child(
                row()
                    .w_full()
                    .gap(12.)
                    .child(el().grow(1.))
                    .child(
                        button("cancel", "Cancel", c, Action::Dismiss)
                            .child(text("Cancel").font(LABEL).color(c.text)),
                    )
                    .child(
                        primary(
                            "start-over",
                            "Reset and restart",
                            c,
                            Action::Turn(Turn::Over),
                        )
                        .disabled(busy || full),
                    ),
            )
    }

    /// Close, and come back from nothing or from before that.
    pub fn turn(&mut self, turn: Turn, tx: &mut Tx) {
        if !self.jobs.is_empty() || self.pending.write {
            self.note = Some("Wait for the agents to finish, or stop them.".into());
            return;
        }
        if turn == Turn::Over && self.update.earlier.len() >= KEPT {
            self.note = Some(format!(
                "{KEPT} earlier setups are kept. Delete some first."
            ));
            return;
        }
        self.panel = None;
        self.update.turn = Some(turn);
        self.finish_quit(tx);
        // A layout that could not be saved is no reason to stay.
        if self.panel == Some(Panel::Discard) {
            self.finish_quit(tx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::{act, click, open};
    use anyhow::Result;
    use omarchycode::Store;

    fn keep(dir: &tempfile::TempDir, name: &str, body: &str) -> Result<()> {
        let folder = dir.path().join("backups").join(name);
        std::fs::create_dir_all(&folder)?;
        Ok(std::fs::write(folder.join("state.db"), body)?)
    }

    #[test]
    fn a_reset_asks_first_and_each_earlier_setup_can_come_back() -> Result<()> {
        let dir = tempfile::tempdir()?;
        for (name, body) in [
            ("setup-20261201-090000", ""),
            ("setup-20261203-090000", "x"),
        ] {
            keep(&dir, name, body)?;
        }
        let mut rt = open(&dir, (1420., 1600.))?;
        let page = |rt: &mut rune::Runtime<Studio>| {
            act(rt, Action::Show(Panel::Settings));
            rt.update(|s, _| {
                s.section = crate::settings::Page::Diagnostics;
                s.read_page_data();
            });
            rt.frame(0.);
        };
        page(&mut rt);
        let fresh = Store::at(dir.path())?.untouched();
        let undo = "undo-reset-20261203090000";
        assert_eq!(rt.find(undo).is_some(), fresh);
        rt.update(|s, _| s.update.untouched = !fresh);
        rt.frame(0.);
        assert_eq!(rt.find(undo).is_some(), !fresh);
        assert!(rt.find("open-backups").is_some());

        click(&mut rt, "factory-reset")?;
        assert_eq!(rt.state.panel, Some(Panel::Fresh));
        assert_eq!(rt.state.update.turn, None);
        click(&mut rt, "cancel")?;
        assert_eq!(rt.state.panel, Some(Panel::Settings));
        assert_eq!(rt.state.update.turn, None);
        // No more than are kept.
        for n in 2..KEPT {
            keep(&dir, &format!("setup-20261204-{n:06}"), "")?;
        }
        rt.update(|s, _| s.read_earlier());
        click(&mut rt, "factory-reset")?;
        assert_eq!(rt.state.update.earlier.len(), KEPT);
        click(&mut rt, "start-over")?;
        assert_eq!(rt.state.update.turn, None);
        Ok(())
    }

    #[test]
    fn the_app_is_started_again_with_what_to_do() {
        assert_eq!(Turn::Over.words(), ["--start-over"]);
        let back = Turn::Back(20_261_203_090_000).words();
        assert_eq!(back, ["--bring-back", "20261203090000"]);
    }
}
