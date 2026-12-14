//! Copy reference and Copy link in the Conversations list, as T3 Code's thread menu offers
//! them: the reference is the linked pull request when there is one, otherwise the thread
//! link. The terminal copies with OSC 52, which the next paint writes.

use super::{Action, Desk};
use anyhow::{Context, Result, bail};
use omarchycode::thread_link::{self, Reference};

/// The list's note that a conversation has a pull request, which Copy reference copies.
pub(super) fn pull(url: &str) -> String {
    format!("   {}", thread_link::pull_label(url))
}

impl Desk {
    /// Copies the selected conversation's reference, or its link when `link` is set, and
    /// closes the list.
    pub(super) fn copy_thread(&mut self, link: bool) -> Result<()> {
        let menu = self.picker.as_ref().context("Closed menu")?;
        let Action::Open(id) = menu.selected()? else {
            bail!("Select a conversation");
        };
        let reference = if link {
            Reference::Thread(self.store.thread_link(id)?)
        } else {
            self.store.thread_reference(id)?
        };
        self.clipboard = Some(reference.text());
        self.notice = format!(" {}", reference.copied());
        self.picker = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
