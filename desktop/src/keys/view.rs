use super::{COMMANDS, Command, FIXED, Input, parts};
use crate::{
    Action, Studio,
    controls::{CAPTION, Icon, LABEL, button, small},
    settings::rows::{Line, card, outline, section, toggle},
    theme::Colors,
};
use rune::{El, row, text, text_input};

const GROUPS: [&str; 5] = ["General", "Threads", "Composer", "Panes", "Project"];

pub fn caps(chord: &str, c: Colors) -> El {
    let mut line = row().center_y().gap(3.);
    for part in parts(chord) {
        line = line.child(
            row()
                .h(22.)
                .min_w(22.)
                .px(6.)
                .center()
                .radius(c.soft(5.))
                .fill(c.text.alpha(0.07))
                .border(1., c.line.alpha(0.7))
                .child(text(part).font(CAPTION).color(c.text)),
        );
    }
    line
}

impl Studio {
    /// T3 Code's Keybindings page.
    pub fn keybindings_page(&self, mut list: El) -> El {
        let c = self.data.colors;
        let query = self.keys.query.text.trim().to_lowercase();
        list = list.child(self.keys_bar());
        let mut found = false;
        for group in GROUPS {
            let rows: Vec<El> = COMMANDS
                .iter()
                .filter(|k| k.group == group && self.key_matches(k, &query))
                .map(|k| self.key_row(k))
                .collect();
            if !rows.is_empty() {
                found = true;
                list = list.child(section(c, group, rows));
            }
        }
        let mut fixed: Vec<El> = FIXED
            .iter()
            .filter(|(title, _, keys)| {
                query.is_empty()
                    || title.to_lowercase().contains(&query)
                    || keys.contains(query.as_str())
            })
            .map(|(title, _, keys)| Line::new(title, title, "").show(c, caps(keys, c)))
            .collect();
        if query.is_empty() || "cite selection mod+shift+e".contains(&query) {
            fixed.insert(0, self.cite_row());
        }
        if !fixed.is_empty() {
            found = true;
            list = list.child(section(c, "Fixed", fixed));
        }
        if !found {
            list = list.child(card(
                c,
                [row().center().h(96.).child(
                    text("No keybindings match your search.")
                        .font(LABEL)
                        .color(c.muted),
                )],
            ));
        }
        list
    }

    fn keys_bar(&self) -> El {
        let c = self.data.colors;
        let field = text_input(&self.keys.query, LABEL)
            .key("keys-filter")
            .label("Search keybindings")
            .placeholder("Search keybindings", c.muted)
            .single_line()
            .color(c.text)
            .grow(1.)
            .min_w(0.)
            .on_edit(|s: &mut Self| &mut s.keys.query);
        let search = row()
            .h(32.)
            .grow(1.)
            .min_w(0.)
            .center_y()
            .gap(8.)
            .px(10.)
            .radius(c.soft(8.))
            .fill(c.text.alpha(0.05))
            .border(1., c.line.alpha(0.6))
            .child(Icon::Search.draw(14., c.muted))
            .child(field);
        let mut bar = row().center_y().gap(8.).pb(12.).child(search);
        if !self.keys.changed.is_empty() {
            bar = bar.child(outline(
                "keys-reset",
                "Reset all",
                c,
                Action::Keys(Input::ResetAll),
            ));
        }
        bar.child(
            small(
                "keys-file",
                "Open keybindings.json",
                Icon::Edit,
                c,
                Action::Keys(Input::OpenFile),
            )
            .w(32.)
            .h(32.)
            .border(1., c.line),
        )
    }

    /// Off until chosen, since other apps on the desktop may use the keys.
    fn cite_row(&self) -> El {
        let c = self.data.colors;
        let on = self.citing.shortcut;
        Line::new(
            "cite",
            "Cite selection",
            "Quote the selected text in the prompt.",
        )
        .show(
            c,
            row()
                .center_y()
                .gap(12.)
                .child(caps("mod+shift+e", c))
                .child(toggle(
                    "cite-key",
                    "Cite selection",
                    on,
                    c,
                    Action::Citation(crate::citations::Input::Shortcut(!on)),
                )),
        )
    }

    fn key_matches(&self, command: &Command, query: &str) -> bool {
        query.is_empty()
            || command.title.to_lowercase().contains(query)
            || self
                .keys
                .of(command)
                .iter()
                .any(|k| k.contains(query) || parts(k).join(" ").to_lowercase().contains(query))
    }

    fn key_row(&self, command: &Command) -> El {
        let c = self.data.colors;
        let id = command.id;
        let recording = self.keys.recording == Some(id);
        let keys = self.keys.of(command);
        let conflicts = self.keys.conflicts(command);
        let detail = if recording {
            self.keys
                .problem
                .clone()
                .unwrap_or_else(|| "Press a shortcut, or Esc to cancel.".into())
        } else if keys.is_empty() {
            "No keyboard shortcut assigned.".into()
        } else if conflicts.is_empty() {
            String::new()
        } else {
            format!("Conflicts with {}.", conflicts.join(", "))
        };
        let changed = self.keys.changed.contains_key(id);
        let mut pill = button(
            format!("key-{id}"),
            format!("Keybinding for {}", command.title),
            c,
            Action::Keys(Input::Record((!recording).then_some(id))),
        )
        .h(30.)
        .px(6.)
        .gap(8.)
        .border(
            1.,
            if recording {
                c.signal
            } else {
                c.line.alpha(0.)
            },
        );
        if recording {
            pill = pill.child(text("Press shortcut").font(LABEL).color(c.muted));
        } else if keys.is_empty() {
            pill = pill.child(text("Unassigned").font(LABEL).color(c.muted));
        }
        for keys in keys.iter().filter(|_| !recording) {
            pill = pill.child(caps(keys, c));
        }
        let mut control = row().center_y().gap(2.).child(pill);
        if !keys.is_empty() && !recording {
            control = control.child(
                small(
                    format!("key-clear-{id}"),
                    "Remove shortcut",
                    Icon::X,
                    c,
                    Action::Keys(Input::Clear(id)),
                )
                .w(24.)
                .h(24.),
            );
        }
        Line::new(id, command.title, &detail)
            .reset(changed, || Action::Keys(Input::Reset(id)))
            .show(c, control)
    }

    pub(super) fn send_keys(&self) -> (&'static str, &'static str) {
        if self.display.chat.command_send || self.options.now.send_multiline {
            ("mod+enter", "enter")
        } else {
            ("enter", "shift+enter")
        }
    }
}
