//! Settings, Passwords: what is saved, what got out, and the check on messages.
use super::{Editing, Input, Studio, ask::trust_line};
use crate::{
    Action,
    controls::{CAPTION, Icon, LABEL, TITLE, primary, small},
    settings::rows::{Line, card, entry, heading, outline, section, toggle},
    theme::Colors,
};
use omarchycode::keep::{Exposure, Item};
use rune::{El, TextEdit, col, el, row, text, text_input};

const SHOWN: usize = 500;

/// "Ends in 3h", for a password that is not kept for good.
pub(super) fn ends(expires: u64, now: i64) -> String {
    let left = i64::try_from(expires)
        .unwrap_or(i64::MAX)
        .saturating_sub(now);
    match left {
        ..60 => "Ends in a minute".into(),
        60..3_600 => format!("Ends in {}m", left / 60),
        3_600..86_400 => format!("Ends in {}h", left / 3_600),
        _ => format!("Ends in {}d", left / 86_400),
    }
}

/// What a password is for, in one line.
fn about(item: &Item, now: i64) -> String {
    let mut parts = Vec::new();
    if !item.username.is_empty() {
        parts.push(item.username.clone());
    }
    if !item.domains.is_empty() {
        parts.push(item.domains.join(", "));
    }
    parts.push(
        if item.asks_each_use {
            "Asks before each use"
        } else {
            "Agents use it without asking"
        }
        .into(),
    );
    parts.extend(item.expires.map(|at| ends(at, now)));
    parts.join("  ·  ")
}

fn matches(item: &Item, query: &str) -> bool {
    let query = query.trim().to_lowercase();
    [&item.name, &item.label, &item.username, &item.note]
        .into_iter()
        .chain(&item.domains)
        .any(|text| text.to_lowercase().contains(&query))
}

impl Studio {
    pub fn passwords_page(&self, list: El) -> El {
        let c = self.data.colors;
        if !self.keep.ready {
            let detail = if self.keep.saved.is_none() {
                "Looking for keep…"
            } else {
                "keep is the password manager agents ask through. Install it with ./install.sh in its folder, or update it if you already have it. This page fills in by itself."
            };
            return list.child(section(
                c,
                "Passwords",
                [Line::new("no-keep", "keep is not ready", detail).show(c, row())],
            ));
        }
        list.child(self.check_section())
            .children(self.exposed_section())
            .child(self.password_section())
            .children(self.keep_cards())
    }

    fn check_section(&self) -> El {
        let c = self.data.colors;
        let on = self.keep.checked;
        let detail = if on {
            "Your messages and replies carry a saved password's name instead of the password, and a file with one in it is not sent. Tool results are cleaned before the model reads them in Codex, Claude Code and OpenCode. Other agents have no such step, so there you are told afterwards. Nothing is sent when the check cannot run."
        } else {
            "Off. A saved password in a message or a tool result can reach a model."
        };
        let title = "Keep passwords from models";
        section(
            c,
            "Protection",
            [Line::new("password-check", title, detail)
                .reset(!on, || Action::Keep(Input::Check(true)))
                .show(
                    c,
                    toggle(
                        "password-check",
                        title,
                        on,
                        c,
                        Action::Keep(Input::Check(!on)),
                    ),
                )],
        )
    }

    /// One line for each password that turned up somewhere, the ones a model
    /// read first.
    fn exposed_section(&self) -> Option<El> {
        let c = self.data.colors;
        let all = &self.keep.saved.as_ref()?.exposures;
        let mut latest: Vec<&Exposure> = Vec::new();
        for row in all.iter().rev().take(SHOWN) {
            match latest.iter_mut().find(|r| r.name == row.name) {
                Some(kept) if row.reached && !kept.reached => *kept = row,
                Some(_) => (),
                None => latest.push(row),
            }
        }
        latest.sort_by_key(|r| !r.reached);
        let rows: Vec<El> = latest.into_iter().map(|r| self.exposed_line(r)).collect();
        (!rows.is_empty()).then(|| section(c, "Exposed", rows))
    }

    fn exposed_line(&self, row_: &Exposure) -> El {
        let c = self.data.colors;
        let label = if row_.label.is_empty() {
            &row_.name
        } else {
            &row_.label
        };
        let detail = if row_.reached {
            format!(
                "A model has read it, in {}. Change it where you use it, then save the new one here.",
                row_.place
            )
        } else {
            format!("Taken out of {} before a model saw it.", row_.place)
        };
        let mut buttons = row().gap(6.).center_y().shrink_by(0.);
        if row_.reached {
            buttons = buttons.child(outline(
                format!("exposed-new-{}", row_.name),
                "Save a new one",
                c,
                Action::Keep(Input::Edit(row_.name.clone())),
            ));
        }
        buttons = buttons.child(outline(
            format!("exposed-ok-{}", row_.name),
            "Dismiss",
            c,
            Action::Keep(Input::Settle(row_.name.clone())),
        ));
        let mark = if row_.reached { c.error } else { c.muted };
        row()
            .center_y()
            .pl(16.)
            .child(Icon::Alert.draw(15., mark))
            .child(
                Line::new(&format!("exposed-{}", row_.name), label, &detail)
                    .show(c, buttons)
                    .grow(1.)
                    .shrink()
                    .min_w(0.),
            )
    }

    fn password_section(&self) -> El {
        let c = self.data.colors;
        let items = self
            .keep
            .saved
            .as_ref()
            .map_or_default(|s| s.items.as_slice());
        let mut block = col()
            .w_full()
            .gap(10.)
            .pb(20.)
            .child(self.password_bar(items.len()));
        if self.keep.form.editing != Editing::Nothing {
            block = block.child(self.password_form());
        }
        let note = |words: String| text(words).font(LABEL).color(c.muted).wrap().px(16.);
        if let Some(why) = &self.keep.problem {
            return block.child(note(format!("Your passwords could not be read. {why}")));
        }
        let query = &self.keep.filter.text;
        let rows: Vec<El> = items
            .iter()
            .filter(|item| matches(item, query))
            .take(SHOWN)
            .map(|item| self.password_line(item))
            .collect();
        if !rows.is_empty() {
            return block.child(card(c, rows));
        }
        block.child(note(if items.is_empty() {
            "Nothing saved yet. Add a password, or let an agent ask you for one.".into()
        } else {
            "No matching passwords.".into()
        }))
    }

    fn password_bar(&self, count: usize) -> El {
        let c = self.data.colors;
        let edit = &self.keep.filter;
        row()
            .px(16.)
            .gap(12.)
            .center_y()
            .child(heading(c, &format!("Passwords  {count}")))
            .child(el().grow(1.))
            .child(
                row()
                    .w(200.)
                    .h(30.)
                    .px(10.)
                    .center_y()
                    .gap(7.)
                    .radius(c.round(8.))
                    .border(1., if edit.focused { c.signal } else { c.line })
                    .child(Icon::Search.draw(13., c.muted))
                    .child(
                        text_input(edit, LABEL)
                            .key("password-filter")
                            .label("Search passwords")
                            .placeholder("Search passwords", c.muted)
                            .single_line()
                            .color(c.text)
                            .grow(1.)
                            .shrink()
                            .min_w(0.)
                            .on_edit(|s: &mut Self| &mut s.keep.filter),
                    ),
            )
            .child(outline("password-new", "Add", c, Action::Keep(Input::New)))
    }

    fn password_line(&self, item: &Item) -> El {
        let c = self.data.colors;
        let now = crate::limits::now();
        let act = |input: fn(String) -> Input| Action::Keep(input(item.name.clone()));
        let mut tools = row().gap(2.).center_y().shrink_by(0.);
        if self.keep.leaving.as_ref() == Some(&item.name) {
            tools = tools.child(
                outline(
                    format!("password-gone-{}", item.name),
                    "Delete it",
                    c,
                    act(Input::Remove),
                )
                .border(1., c.error),
            );
        } else {
            for (word, label, icon, action) in [
                ("copy", "Copy", Icon::Copy, act(Input::Copy)),
                ("edit", "Edit", Icon::Edit, act(Input::Edit)),
                ("remove", "Delete", Icon::Trash, act(Input::Remove)),
            ] {
                let key = format!("password-{word}-{}", item.name);
                tools = tools.child(small(key, label, icon, c, action));
            }
        }
        let mut words = col()
            .grow(1.)
            .shrink()
            .min_w(0.)
            .gap(3.)
            .child(name_row(item, c))
            .child(text(about(item, now)).font(CAPTION).color(c.muted).wrap());
        if !item.note.is_empty() {
            words = words.child(
                text(item.note.clone())
                    .font(CAPTION)
                    .color(c.muted)
                    .max_lines(2)
                    .wrap(),
            );
        }
        row()
            .key(format!("password-{}", item.name))
            .w_full()
            .center_y()
            .gap(12.)
            .px(16.)
            .py(10.)
            .child(words)
            .child(tools)
    }

    fn password_form(&self) -> El {
        let c = self.data.colors;
        let form = &self.keep.form;
        let new = form.editing == Editing::New;
        let save = Action::Keep(Input::Save(false));
        let field = |key, label, edit: &TextEdit, of: fn(&mut Self) -> &mut TextEdit| {
            entry((key, label), edit, c, of, save.clone())
        };
        let value = if new {
            "Password or key"
        } else {
            "New password, or leave it empty"
        };
        let pair = || row().gap(8.).w_full();
        col()
            .key("password-form")
            .w_full()
            .padding(16.)
            .gap(10.)
            .radius(c.round(12.).min(16.))
            .border(1., c.line)
            .fill(c.surface.alpha(0.4))
            .child(
                pair()
                    .child(field("password-label", "Name", &form.label, |s| {
                        &mut s.keep.form.label
                    }))
                    .child(field("password-user", "Username", &form.username, |s| {
                        &mut s.keep.form.username
                    })),
            )
            .child(pair().child(self.secret_field(
                ("password-value", value),
                &form.value,
                |s| &mut s.keep.form.value,
                (Input::Show, Input::Save(false)),
            )))
            .child(
                pair()
                    .child(field(
                        "password-domains",
                        "Websites, such as github.com",
                        &form.domains,
                        |s| &mut s.keep.form.domains,
                    ))
                    .child(field("password-note", "What it is for", &form.note, |s| {
                        &mut s.keep.form.note
                    })),
            )
            .child(row().child(self.lives("password-life", form.hours, Input::Life)))
            .child(trust_line(
                "password-trust",
                form.trusted,
                c,
                Input::Trust(!form.trusted),
            ))
            .child(form_buttons(c, new))
    }
}

/// The person's name for it, then the one agents use when that differs.
fn name_row(item: &Item, c: Colors) -> El {
    let title = item.title().to_owned();
    let mut line = row().center_y().gap(8.).child(
        text(title)
            .font(TITLE)
            .color(c.text)
            .min_w(0.)
            .shrink()
            .truncate(),
    );
    if item.title() != item.name {
        line = line.child(
            text(item.name.clone())
                .font(CAPTION.mono())
                .color(c.muted)
                .truncate(),
        );
    }
    line
}

fn form_buttons(c: Colors, new: bool) -> El {
    let random = if new {
        "Make a random one"
    } else {
        "Change to a random one"
    };
    row()
        .gap(8.)
        .child(
            outline(
                "password-random",
                random,
                c,
                Action::Keep(Input::Save(true)),
            )
            .h(32.),
        )
        .child(el().grow(1.))
        .child(
            outline(
                "password-cancel",
                "Cancel",
                c,
                Action::Keep(Input::CloseForm),
            )
            .h(32.),
        )
        .child(primary(
            "password-save",
            "Save",
            c,
            Action::Keep(Input::Save(false)),
        ))
}
