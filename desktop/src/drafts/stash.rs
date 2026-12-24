use super::Input;
use crate::{
    Action, Pane, Panel, Studio,
    controls::{CAPTION, Icon, LABEL, button, over_row, scroll, small},
};
use omarchycode::drafts::{Draft, DraftOp, PAGE};
use rune::{Align, El, Side, col, el, row, text};

/// The longest a saved prompt runs on its row, as in T3 Code.
const SNIPPET: usize = 90;
/// How much of a prompt the larger view shows.
const LINES: usize = 5;

impl Studio {
    /// Reads the saved prompts of a project once it becomes the active one.
    pub fn sync_stash(&mut self) {
        let project = self.active.target.project;
        if self.worker.is_none() || self.shelf.pending || self.shelf.asked == project {
            return;
        }
        self.shelf.asked = project;
        self.shelf.open = None;
        self.run_draft(project, None, 0, DraftOp::List { before: 0 });
    }

    fn stashed(&self) -> &[Draft] {
        if self.shelf.project == self.active.target.project {
            &self.shelf.rows
        } else {
            &[]
        }
    }

    /// The tab on the composer's shoulder. It saves what is typed, and shows
    /// how many prompts are saved. With neither, there is no tab.
    pub fn stash_tab(&self, pane: &Pane, multiple: bool) -> Option<El> {
        let c = self.data.colors;
        let n = pane.number;
        let count = self.stashed().len();
        let typed = !pane.draft.text.trim().is_empty() && !pane.organizing();
        if !typed && (count == 0 || n != self.active.number) {
            return None;
        }
        let mut tab = c
            .frost(row())
            .key(format!("pane-{n}/stash"))
            .center_y()
            .h(26.)
            .px(3.)
            .gap(1.)
            .radius(c.round(12.).min(13.))
            .border(1., c.text.alpha(if c.dark() { 0.06 } else { 0.09 }));
        if typed {
            tab = tab.child(
                Self::tab_button(
                    button(
                        format!("pane-{n}/save-draft"),
                        "Stash this prompt",
                        c,
                        Action::Drafts(Input::Save(n)),
                    ),
                    "Save this prompt for later  Ctrl S",
                )
                .disabled(self.shelf.pending || self.pending.write)
                .child(Icon::Bookmark.draw(13., c.muted))
                .child(text("Stash").font(CAPTION).color(c.muted)),
            );
        }
        if count > 0 {
            let open = self.shelf.open == Some(n);
            let mut saved = Self::tab_button(
                button(
                    format!("pane-{n}/stashed"),
                    format!("Stashed prompts: {count}"),
                    c,
                    Action::Drafts(Input::Menu((!open).then_some(n))),
                ),
                "Saved prompts",
            );
            if !typed {
                saved = saved
                    .child(Icon::Bookmark.draw(13., c.muted))
                    .child(text("Stash").font(CAPTION).color(c.muted));
            }
            tab = tab.child(saved.child(text(count.to_string()).font(CAPTION).color(c.text)));
        }
        Some(
            row()
                .w_full()
                .max_w(self.column_width())
                .pr(12.)
                .pb(if multiple { 3. } else { 5. })
                .child(el().grow(1.))
                .child(tab),
        )
    }

    fn tab_button(item: El, help: &'static str) -> El {
        item.h(20.).px(7.).gap(5.).radius(9.).help(help)
    }

    /// The saved prompts, one line each, over the tab that opened them.
    pub fn stash_menu(&self) -> Option<El> {
        let n = self.shelf.open?;
        let rows = self.stashed();
        if rows.is_empty() || self.panel.is_some() {
            return None;
        }
        let c = self.data.colors;
        let mut list = scroll("stash-list").gap(1.);
        for (index, draft) in rows.iter().enumerate() {
            list = list.child(self.stash_row(draft, index));
        }
        let height = f32::from(u16::try_from(rows.len()).unwrap_or(u16::MAX))
            .mul_add(31., 38.)
            .min(286.);
        Some(
            self.attach(
                c.popover(col().key("stash-menu").w(380.).h(height).padding(4.))
                    .modal_tx(true, |s: &mut Self, tx| {
                        s.shelf.open = None;
                        s.focus_editor(tx);
                    })
                    .child(self.stash_head(rows.len()))
                    .child(list),
                format!("pane-{n}/stash"),
                (Side::Top, Align::End, 4.),
            ),
        )
    }

    fn stash_head(&self, count: usize) -> El {
        let c = self.data.colors;
        let words = if count == 1 {
            "1 stashed prompt".to_owned()
        } else {
            format!("{count} stashed prompts")
        };
        row()
            .center_y()
            .pl(10.)
            .child(text(words).font(CAPTION).color(c.muted).grow(1.))
            .child(
                small(
                    "stash-expand",
                    "Search and read them in full",
                    Icon::Expand,
                    c,
                    Action::Show(Panel::Stash),
                )
                .w(28.)
                .h(26.),
            )
    }

    /// The larger view: a search, and enough of each prompt to tell it apart.
    pub(crate) fn stash_board(&self) -> El {
        let c = self.data.colors;
        let mut list = scroll("stash-board").gap(6.);
        let mut any = false;
        for (index, draft) in self.matching_drafts() {
            list = list.child(self.stash_card(draft, index));
            any = true;
        }
        if !any {
            let words = if self.stashed().is_empty() {
                "Nothing is stashed in this project. Ctrl S in the prompt keeps it here."
            } else {
                "No matches. Try fewer words."
            };
            list = list.child(text(words).font(LABEL).color(c.muted).wrap().px(6.).py(5.));
        }
        if self.stashed().len() == usize::from(PAGE)
            && let Some(last) = self.stashed().last()
        {
            let older = Action::Drafts(Input::Load(last.seq));
            list = list.child(
                button("stash-older", "Older prompts", c, older)
                    .h(28.)
                    .child(text("Older prompts").font(LABEL).color(c.muted)),
            );
        }
        col()
            .w_full()
            .grow(1.)
            .min_h(0.)
            .padding(8.)
            .gap(8.)
            .child(
                row()
                    .center_y()
                    .gap(2.)
                    .child(self.finder("Search stashed prompts"))
                    .child(small("close-panel", "Close", Icon::X, c, Action::Dismiss)),
            )
            .child(list)
    }

    /// Tall enough for what is stashed, up to most of a small window.
    pub(crate) fn stash_height(&self) -> f32 {
        let cards: f32 = self
            .matching_drafts()
            .map(|(_, d)| card_height(&d.body))
            .sum();
        (cards + 56.).clamp(110., 560.)
    }

    fn stash_card(&self, draft: &Draft, index: usize) -> El {
        let c = self.data.colors;
        let id = || draft.id.clone();
        let open = Action::Drafts(Input::Restore(id()));
        let tool = |key: &str, label, icon, input| {
            small(
                format!("{key}-{index}"),
                label,
                icon,
                c,
                Action::Drafts(input),
            )
            .w(26.)
            .h(26.)
        };
        let tools = row()
            .child(tool("stash-edit", "Edit", Icon::Edit, Input::Edit(id())))
            .child(tool(
                "stash-remove",
                "Delete",
                Icon::Trash,
                Input::Remove(id()),
            ));
        row()
            .key(format!("stash-card-{}", draft.id))
            .hover_group()
            .radius(c.round(9.))
            .fill(c.text.alpha(0.035))
            .hover(c.text.alpha(0.06))
            .child(
                row()
                    .key(format!("stash-open-{index}"))
                    .role("button")
                    .label(snippet(&draft.body))
                    .focusable(true)
                    .radius(c.round(9.))
                    .px(9.)
                    .on_press(move |s: &mut Self, tx: &mut rune::Tx| s.act(open.clone(), tx))
                    .grow(1.)
                    .shrink()
                    .min_w(0.)
                    .help("Put this prompt back in the composer")
                    .child(self.card_words(draft)),
            )
            .child(over_row(tools, false, c))
    }

    fn card_words(&self, draft: &Draft) -> El {
        let c = self.data.colors;
        let words = draft.body.split_whitespace().count();
        let mut about = match words {
            1 => "1 word".to_owned(),
            n => format!("{n} words"),
        };
        if draft.parallel {
            about.push_str(" · Parallel edit");
        }
        col()
            .grow(1.)
            .min_w(0.)
            .shrink()
            .px(2.)
            .py(8.)
            .gap(5.)
            .child(
                text(preview(&draft.body))
                    .font(LABEL)
                    .color(c.text)
                    .wrap_anywhere()
                    .max_lines(LINES),
            )
            .child(text(about).font(CAPTION).color(c.muted))
    }

    fn stash_row(&self, draft: &Draft, index: usize) -> El {
        let c = self.data.colors;
        let line = snippet(&draft.body);
        row()
            .key(format!("stash-row-{}", draft.id))
            .hover_group()
            .center_y()
            .h(30.)
            .child(
                button(
                    format!("stash-{index}"),
                    line.clone(),
                    c,
                    Action::Drafts(Input::Restore(draft.id.clone())),
                )
                .grow(1.)
                .shrink()
                .min_w(0.)
                .help("Put this prompt back in the composer")
                .child(text(line).font(LABEL).color(c.text).shrink().truncate()),
            )
            .child(over_row(
                row().child(
                    small(
                        format!("unstash-{index}"),
                        "Delete saved prompt",
                        Icon::Trash,
                        c,
                        Action::Drafts(Input::Remove(draft.id.clone())),
                    )
                    .w(26.)
                    .h(24.),
                ),
                false,
                c,
            ))
    }
}

/// The start of a prompt with its own lines, without the blank ones.
fn preview(body: &str) -> String {
    let start: String = body.chars().take(900).collect();
    let lines = start.lines().map(str::trim_end).filter(|l| !l.is_empty());
    lines.take(LINES).collect::<Vec<_>>().join("\n")
}

/// About how tall a prompt's card is, for a popup that fits its cards.
fn card_height(body: &str) -> f32 {
    let lines = preview(body)
        .lines()
        .map(|line| line.chars().count().div_ceil(88).max(1))
        .sum::<usize>()
        .clamp(1, LINES);
    f32::from(u16::try_from(lines).unwrap_or(1)).mul_add(18., 46.)
}

fn snippet(body: &str) -> String {
    let line = body
        .split_whitespace()
        .take(64)
        .collect::<Vec<_>>()
        .join(" ");
    if line.chars().count() <= SNIPPET {
        return line;
    }
    let mut short: String = line.chars().take(SNIPPET).collect();
    short.truncate(short.trim_end().len());
    short.push('…');
    short
}

#[cfg(test)]
mod tests {
    use super::snippet;
    use crate::{
        check::click,
        tests::{pump_until, workspace},
    };
    use anyhow::{Context, Result};

    #[test]
    fn a_saved_prompt_reads_as_one_short_line() {
        assert_eq!(snippet("One\n\n  two"), "One two");
        let long = snippet(&"word ".repeat(60));
        assert!(long.ends_with('…') && long.chars().count() <= 91);
    }

    #[test]
    fn the_tab_shows_only_with_a_prompt_and_restores_what_it_saved() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut rt = workspace(&dir, 1)?;
        rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
        pump_until(&mut rt, |s| !s.shelf.pending)?;
        rt.frame(0.);
        assert!(rt.find("pane-1/stash").is_none());
        rt.paste("Check the parser");
        rt.frame(0.);
        click(&mut rt, "pane-1/save-draft")?;
        pump_until(&mut rt, |s| !s.shelf.pending)?;
        rt.frame(0.);
        assert_eq!(rt.state.active.draft.text, "");
        assert!(rt.find("pane-1/save-draft").is_none());
        click(&mut rt, "pane-1/stashed")?;
        click(&mut rt, "stash-0")?;
        pump_until(&mut rt, |s| !s.shelf.pending)?;
        assert_eq!(rt.state.active.draft.text, "Check the parser");
        assert_eq!(rt.state.shelf.rows.len(), 0);
        rt.state.shelf.undo.as_ref().context("undo kept")?;
        Ok(())
    }
}
