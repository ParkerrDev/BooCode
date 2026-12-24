//! Settings, Environments: this computer, the computers it syncs with, and
//! adding one. Wording and layout follow T3 Code's Environments page.
use super::{
    computers::{Act, Computer, Reach, act, ago, now},
    links,
    status::{dot, sharing_line, state_line, tone},
};
use crate::{
    Action, Studio,
    controls::{CAPTION, Icon, LABEL, TITLE, button, folding, primary, small},
    settings::rows::{Line, card, entry, heading, outline, section, toggle},
    theme::Colors,
};
use omarchycode_remote::Resolve;
use rune::{El, col, el, row, text};

fn note(message: impl Into<String>, c: Colors) -> El {
    text(message.into())
        .font(CAPTION.lh(17.))
        .color(c.muted)
        .wrap()
}

fn fact(title: &str, value: &str, c: Colors) -> El {
    row()
        .gap(12.)
        .child(text(title.to_owned()).font(LABEL).color(c.muted).w(140.))
        .child(
            text(value.to_owned())
                .font(LABEL)
                .color(c.text)
                .shrink()
                .min_w(0.)
                .wrap_anywhere(),
        )
}

impl Studio {
    pub fn device_settings(&self, list: El, narrow: bool) -> El {
        let c = self.data.colors;
        let state = &self.devices;
        if let Some(menu) = state
            .links
            .as_ref()
            .filter(|m| self.active.target.thread == Some(m.thread))
        {
            return state.feedback(list.child(self.link_settings(menu, c)), c);
        }
        let mut list = list
            .child(section(c, "This device", [self.this_device()]))
            .child(self.environments(narrow));
        if self.active.target.thread.is_some() {
            list = list.child(section(
                c,
                "GitHub links",
                [Line::new(
                    "links",
                    "GitHub links in this thread",
                    "Share this thread's issue and pull request list with a paired computer.",
                )
                .show(
                    c,
                    outline(
                        "devices-links",
                        "Manage",
                        c,
                        Action::Device(super::Input::Links(links::Control::Open)),
                    ),
                )],
            ));
        }
        state.feedback(list, c)
    }

    fn this_device(&self) -> El {
        let c = self.data.colors;
        let detail = format!(
            "BooCode {}. {}",
            env!("CARGO_PKG_VERSION"),
            sharing_line(self.devices.sharing())
        );
        Line::new("this-device", super::status::here(), &detail).show(c, el())
    }

    fn environments(&self, narrow: bool) -> El {
        let c = self.data.colors;
        let state = &self.devices.computers;
        let mut top = row()
            .px(16.)
            .center_y()
            .gap(8.)
            .child(heading(c, "Environments").grow(1.));
        if !state.list.is_empty() {
            top = top.child(small(
                "computers-check",
                "Check connections",
                Icon::Refresh,
                c,
                act(Act::Check),
            ));
        }
        if !state.adding {
            top = top.child(outline(
                "computer-add",
                "Add environment",
                c,
                act(Act::Add(true)),
            ));
        }
        let mut rows = Vec::new();
        if state.adding {
            rows.push(self.add_computer());
        }
        for (i, item) in state.list.iter().enumerate() {
            rows.push(self.computer(i, item, narrow));
        }
        if rows.is_empty() {
            rows.push(
                col().px(16.).py(14.).gap(4.)
                    .child(text("No other computers").font(TITLE).color(c.text))
                    .child(note("Pair another computer to use its threads from here and to keep prompts, drafts and settings the same on both. Files and sign-ins stay where they are.", c)),
            );
        }
        col()
            .w_full()
            .gap(10.)
            .pb(20.)
            .child(top)
            .child(card(c, rows))
    }

    fn add_computer(&self) -> El {
        let c = self.data.colors;
        let state = &self.devices.computers;
        let mut form = col()
            .key("computer-form")
            .w_full()
            .px(16.)
            .py(14.)
            .gap(10.)
            .child(text("Add environment").font(TITLE).color(c.text))
            .child(note("On the other computer: Settings, Sharing & access, Sync a computer. Paste its code here.", c))
            .children((!self.devices.door.on).then(|| {
                note("Pairing also turns on phone access here, so that computer can use the threads on this one.", c)
                    .key("computer-door")
            }))
            .child(entry(
                ("computer-code", "Pairing code"),
                &state.code,
                c,
                |s: &mut Self| &mut s.devices.computers.code,
                act(Act::Join),
            ));
        if let Some(problem) = &state.problem {
            form = form.child(
                text(problem.clone())
                    .key("computer-problem")
                    .font(LABEL)
                    .color(c.error)
                    .wrap(),
            );
        }
        let join = primary(
            "computer-join",
            if state.joining { "Pairing…" } else { "Pair" },
            c,
            act(Act::Join),
        )
        .disabled(state.joining);
        form.child(
            row()
                .gap(8.)
                .center_y()
                .child(join)
                .child(outline(
                    "computer-choose",
                    "Choose profile file",
                    c,
                    act(Act::Choose),
                ))
                .child(
                    button("computer-cancel", "Cancel", c, act(Act::Add(false)))
                        .child(text("Cancel").font(LABEL).color(c.muted)),
                ),
        )
    }

    fn computer(&self, i: usize, item: &Computer, narrow: bool) -> El {
        let c = self.data.colors;
        let state = &self.devices.computers;
        let open = state.open.as_deref() == Some(item.id.as_str());
        let busy = state.busy.contains_key(&item.id);
        let mut words = col()
            .grow(1.)
            .shrink()
            .min_w(0.)
            .gap(3.)
            .child(
                row()
                    .gap(8.)
                    .center_y()
                    .child(dot(tone(state, item, c)))
                    .child(
                        text(item.name.clone())
                            .font(TITLE)
                            .color(c.text)
                            .shrink()
                            .min_w(0.)
                            .truncate(),
                    ),
            )
            .child(note(state_line(state, item), c));
        if let Some(problem) = problem(item, state.reach.get(&item.id)) {
            words = words.child(
                text(problem.to_owned())
                    .key(format!("computer-error-{i}"))
                    .font(CAPTION.lh(17.))
                    .color(c.error)
                    .wrap(),
            );
        }
        let sync = act(Act::Sync(item.id.clone(), Resolve::Stop));
        let next = (!open).then(|| item.id.clone());
        let line = row()
            .key(format!("computer-{i}"))
            .w_full()
            .center_y()
            .gap(12.)
            .px(16.)
            .py(12.)
            .child(words)
            .child(outline(format!("computer-sync-{i}"), "Sync now", c, sync).disabled(busy))
            .child(folding(
                format!("computer-open-{i}"),
                if open { "Hide details" } else { "Show details" },
                open,
                c,
                act(Act::Open(next)),
            ));
        if open {
            col()
                .w_full()
                .child(line)
                .child(self.computer_details(item, narrow))
        } else {
            line
        }
    }

    fn computer_details(&self, item: &Computer, narrow: bool) -> El {
        let c = self.data.colors;
        let state = &self.devices.computers;
        let mut view = col()
            .key("computer-details")
            .w_full()
            .px(16.)
            .pb(16.)
            .gap(12.);
        if let Some((_, conflict)) = state.conflict.as_ref().filter(|(id, _)| *id == item.id) {
            view = view.child(conflict_view(&item.id, conflict, c, narrow));
        }
        if let Some((_, summary)) = state.summary.as_ref().filter(|(id, _)| *id == item.id) {
            view = view.child(note(summary.clone(), c).key("computer-summary"));
        }
        view = view
            .child(
                row()
                    .gap(8.)
                    .center_y()
                    .child(entry(
                        ("computer-name", "Name"),
                        &state.name,
                        c,
                        |s: &mut Self| &mut s.devices.computers.name,
                        act(Act::Rename(item.id.clone())),
                    ))
                    .child(outline(
                        "computer-rename",
                        "Rename",
                        c,
                        act(Act::Rename(item.id.clone())),
                    )),
            )
            .child(automatic(item, c))
            .child(fact("Local address", &item.local, c));
        if let Some(fallback) = &item.fallback {
            view = view.child(fact("Fallback address", fallback, c));
        }
        let view = view.child(fact(
            "Permissions",
            "Syncs settings and prompts, and uses the threads there. Sharing & access there can turn that off.",
            c,
        ));
        view.child(self.removal(item))
    }

    fn removal(&self, item: &Computer) -> El {
        let c = self.data.colors;
        if self.devices.computers.removing.as_deref() != Some(item.id.as_str()) {
            return row().child(
                button(
                    "computer-remove",
                    "Remove",
                    c,
                    act(Act::Remove(Some(item.id.clone()))),
                )
                .px(12.)
                .border(1., c.line)
                .child(text("Remove").font(LABEL).color(c.error)),
            );
        }
        let copies = self.copies_from(&item.id).len();
        let forget = |key: &str, label: &str, copies| {
            button(
                key.to_owned(),
                label.to_owned(),
                c,
                act(Act::Forget(item.id.clone(), copies)),
            )
            .border(1., c.line)
            .child(text(label.to_owned()).font(LABEL).color(c.error))
        };
        let (kept, choice, also) = copy_words(copies);
        col()
            .gap(8.)
            .child(
                col()
                    .gap(3.)
                    .child(
                        text(format!("Remove {}?", item.name))
                            .font(TITLE)
                            .color(c.text)
                            .wrap(),
                    )
                    .child(note(
                        format!(
                            "Syncing and using its threads stop.{kept} To end its access here, use Sharing & access."
                        ),
                        c,
                    )),
            )
            .child(
                row()
                    .gap(8.)
                    .flex_wrap()
                    .child(forget("computer-forget", choice, false))
                    .children(
                        (copies > 0).then(|| forget("computer-forget-copies", also, true)),
                    )
                    .child(
                        button("computer-keep", "Cancel", c, act(Act::Remove(None)))
                            .child(text("Cancel").font(LABEL).color(c.muted)),
                    ),
            )
    }
}

/// What to say about copies of a computer's threads, and on the buttons that
/// keep them or not.
fn copy_words(copies: usize) -> (String, &'static str, &'static str) {
    match copies {
        0 => (String::new(), "Remove environment", ""),
        1 => (
            " One thread you opened has a copy here.".into(),
            "Remove, keep the copy",
            "Remove the copy too",
        ),
        n => (
            format!(" {n} threads you opened have copies here."),
            "Remove, keep copies",
            "Remove copies too",
        ),
    }
}

/// Why the last contact failed, with what to do about it.
pub(super) fn problem<'a>(item: &'a Computer, reach: Option<&'a Reach>) -> Option<&'a str> {
    match reach {
        Some(Reach::Away(why)) => Some(why),
        _ => item.error.as_deref(),
    }
}

fn automatic(item: &Computer, c: Colors) -> El {
    row()
        .center_y()
        .gap(12.)
        .child(
            col()
                .grow(1.)
                .shrink()
                .min_w(0.)
                .gap(3.)
                .child(text("Sync automatically").font(LABEL).color(c.text))
                .child(note("Every five minutes while BooCode is open.", c)),
        )
        .child(toggle(
            "computer-auto",
            "Sync automatically",
            item.auto,
            c,
            act(Act::Auto(item.id.clone(), !item.auto)),
        ))
}

fn conflict_view(id: &str, conflict: &omarchycode_remote::Conflict, c: Colors, narrow: bool) -> El {
    let (here, there) = conflict.values();
    let mut choices = if narrow {
        col().gap(8.)
    } else {
        row().gap(10.)
    };
    for (key, title, value, local) in [
        ("device-local", "Use this computer", here, true),
        ("device-peer", "Use other computer", there, false),
    ] {
        choices = choices.child(
            col()
                .gap(8.)
                .grow(1.)
                .shrink()
                .min_w(0.)
                .padding(12.)
                .radius(c.round(10.))
                .border(1., c.line)
                .child(
                    text(value.to_owned())
                        .font(LABEL)
                        .color(c.text)
                        .wrap_anywhere(),
                )
                .child(row().child(outline(
                    key,
                    title,
                    c,
                    act(Act::Sync(id.to_owned(), conflict.choose(local))),
                ))),
        );
    }
    col()
        .gap(8.)
        .child(
            text(format!("Both computers changed the {}.", conflict.0))
                .font(TITLE)
                .color(c.text)
                .wrap(),
        )
        .child(choices)
        .child(note(
            "Choose for this setting. Nothing is saved until all conflicts are resolved.",
            c,
        ))
}

/// "Last synced 5 minutes ago", from a real sync only.
pub(super) fn synced(item: &Computer) -> String {
    item.synced.map_or_else(
        || "Never synced".into(),
        |at| format!("Last synced {}", ago(at, now())),
    )
}
