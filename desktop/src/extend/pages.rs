//! The settings of extensions and routines.
use super::{Form, Input};
use crate::{
    Action, Panel, Studio,
    controls::{BODY, CAPTION, Icon, LABEL, TITLE, button, primary, small},
    fallback::chain::{segment, segments},
    settings::rows::{Choice, card, outline, toggle},
    storage::pill,
    threads::clock::age,
};
use omarchycode::{
    extensions::{Extension, Setting},
    routines::{Job, NewRoutine, Routine, When},
};
use rune::{El, TextEdit, Tx, col, el, row, text, text_input};
use serde_json::Value;

const TIMES: [&str; 4] = [
    "every 30 minutes",
    "every 2 hours",
    "daily 09:00",
    "weekdays 09:00",
];
const NEW_EXTENSION: &str = "$boocode-extensions Make a BooCode extension that ";

fn act(input: Input) -> Action {
    Action::Extend(input)
}

impl Studio {
    pub(super) fn extend_settings(&mut self, input: Input, tx: &mut Tx) {
        match input {
            Input::Enable(id, on) => self.change_extension(move |s| s.set_extension(&id, on)),
            Input::Set(id, key, value) => {
                self.change_extension(move |s| s.set_extension_setting(&id, &key, value));
            }
            Input::Write(id, key) => {
                let field = self.extend.fields.get(&(id.clone(), key.clone()));
                let Some(value) = field.map(|f| Value::String(f.text.trim().to_owned())) else {
                    return;
                };
                self.change_extension(move |s| s.set_extension_setting(&id, &key, value));
            }
            Input::Remove(id) => self.change_extension(move |s| s.remove_extension(&id)),
            Input::Unfold(id) => {
                let open = self.extend.open.as_ref() == Some(&id);
                self.extend.open = (!open).then_some(id);
                self.fill_fields();
            }
            Input::Open(id) => {
                let found = self.extend.all.iter().find(|e| e.id == id);
                if let Some(folder) = found.map(|e| e.folder.clone())
                    && let Err(error) = tx.open_path(&folder)
                {
                    self.note = Some(error.to_string());
                }
            }
            Input::Make(words) => {
                self.panel = None;
                self.launch_draft(words.into());
                self.draft_changed(tx);
                self.focus_editor(tx);
            }
            other => self.routine_input(other, tx),
        }
    }

    fn change_extension(
        &mut self,
        work: impl FnOnce(&omarchycode::Store) -> omarchycode::Result<()> + Send + 'static,
    ) {
        self.ask(work, |s, answer, _| {
            s.got(answer);
            s.read_extensions();
        });
    }

    fn routine_input(&mut self, input: Input, tx: &mut Tx) {
        let form = &mut self.extend.form;
        match input {
            Input::Routine(id, on) => self.change_extension(move |s| s.set_routine(id, on)),
            Input::RemoveRoutine(id) => self.change_extension(move |s| s.remove_routine(id)),
            Input::RunNow(key) => {
                let found = self.extend.routines.iter().find(|r| r.key == key).cloned();
                if let Some(routine) = found {
                    self.note = Some(format!("Started {}.", routine.title));
                    self.run_routine(routine);
                }
            }
            Input::Form(open) => {
                *form = Form {
                    open,
                    project: Some(self.active.target.project),
                    when: TextEdit::new("daily 09:00"),
                    ..Form::default()
                };
                if open {
                    tx.focus("routine-title", false);
                }
            }
            Input::When(when) => form.when = TextEdit::new(when),
            Input::Command(command) => form.command = command,
            Input::ProjectOf(project) => {
                form.project = project;
                self.options.open = None;
            }
            Input::Add => self.add_routine(),
            _ => (),
        }
    }

    fn add_routine(&mut self) {
        let form = &self.extend.form;
        let what = form.what.text.trim().to_owned();
        let title = form.title.text.trim();
        let title = if title.is_empty() {
            what.chars().take(40).collect()
        } else {
            title.to_owned()
        };
        let new = NewRoutine {
            title,
            when: form.when.text.trim().to_owned(),
            project: form.project,
            job: if form.command {
                Job::Run(what)
            } else {
                Job::Prompt(what)
            },
        };
        self.ask(
            move |store| store.add_routine(&new),
            |s, answer, _| {
                if s.got(answer).is_some() {
                    s.extend.form = Form::default();
                    s.read_extensions();
                }
            },
        );
    }

    /// The typed settings of the open extension.
    fn fill_fields(&mut self) {
        self.extend.fields.clear();
        let open = self.extend.open.clone();
        let found = self
            .extend
            .all
            .iter()
            .find(|e| Some(&e.id) == open.as_ref());
        let Some(extension) = found else { return };
        for (setting, value) in extension.values() {
            if let Some(words) = typed(setting, &value) {
                let at = (extension.id.clone(), setting.key.clone());
                self.extend.fields.insert(at, TextEdit::new(words));
            }
        }
    }

    pub fn extensions_page(&self, list: El) -> El {
        let c = self.data.colors;
        let head = row()
            .gap(8.)
            .child(primary(
                "open-market",
                "Marketplace",
                c,
                Action::Page(Panel::Market),
            ))
            .child(outline(
                "make-extension",
                "Ask an agent to make one",
                c,
                act(Input::Make(NEW_EXTENSION)),
            ));
        let list = list.child(head);
        if self.extend.all.is_empty() {
            return list.child(text("Nothing added yet.").font(LABEL).color(c.muted).px(4.));
        }
        let cards = self.extend.all.iter().map(|e| self.extension_card(e));
        list.child(card(c, cards.collect::<Vec<_>>()))
    }

    fn extension_card(&self, e: &Extension) -> El {
        let c = self.data.colors;
        let open = self.extend.open.as_ref() == Some(&e.id);
        let failed = self.extend.failures.contains_key(&e.id) || e.problem.is_some();
        let words = col()
            .grow(1.)
            .min_w(0.)
            .shrink()
            .child(
                text(e.manifest.name.clone())
                    .font(TITLE)
                    .color(c.text)
                    .truncate(),
            )
            .child(
                text(e.manifest.about.clone())
                    .font(CAPTION)
                    .color(c.muted)
                    .truncate(),
            );
        let face = button(
            format!("extension-open-{}", e.id),
            e.manifest.name.clone(),
            c,
            act(Input::Unfold(e.id.clone())),
        )
        .grow(1.)
        .min_w(0.)
        .shrink()
        .h(48.)
        .gap(12.)
        .child(super::icon(own_icon(e)).draw(17., c.muted))
        .child(words)
        .children(failed.then(|| Icon::Alert.draw(15., c.error)))
        .child(crate::controls::turning(open, 14., c.muted));
        let head = row()
            .w_full()
            .center_y()
            .gap(8.)
            .px(8.)
            .py(4.)
            .child(face)
            .child(toggle(
                &format!("extension-on-{}", e.id),
                &e.manifest.name,
                e.active,
                c,
                act(Input::Enable(e.id.clone(), !e.active)),
            ));
        let whole = col()
            .key(format!("extension-{}", e.id))
            .w_full()
            .child(head);
        if open {
            whole.child(self.extension_details(e))
        } else {
            whole
        }
    }

    fn extension_details(&self, e: &Extension) -> El {
        let c = self.data.colors;
        let mut out = col().w_full().px(16.).pb(14.).gap(10.);
        let failures = self.extend.failures.get(&e.id).into_iter().flatten();
        for problem in e.problem.iter().chain(failures).take(5) {
            out = out.child(text(problem.clone()).font(LABEL).color(c.error).wrap());
        }
        for (setting, value) in e.values() {
            out = out.child(self.extension_setting(e, setting, &value));
        }
        let does = e.manifest.does();
        if !does.is_empty() {
            out = out.child(text("What it does").font(CAPTION).color(c.muted));
            for (when, what) in does.into_iter().take(40) {
                out = out.child(does_row(c, when, what));
            }
        }
        out.child(
            row()
                .gap(8.)
                .child(outline(
                    format!("extension-folder-{}", e.id),
                    "Open folder",
                    c,
                    act(Input::Open(e.id.clone())),
                ))
                .child(outline(
                    format!("extension-remove-{}", e.id),
                    "Remove",
                    c,
                    act(Input::Remove(e.id.clone())),
                ))
                .child(el().grow(1.))
                .child(text(e.manifest.author.clone()).font(CAPTION).color(c.muted)),
        )
    }

    fn extension_setting(&self, e: &Extension, setting: &Setting, value: &Value) -> El {
        let c = self.data.colors;
        let key = format!("set-{}-{}", e.id, setting.key);
        let set = |value: Value| act(Input::Set(e.id.clone(), setting.key.clone(), value));
        let title = text(setting.title.clone())
            .font(LABEL)
            .color(c.text)
            .wrap()
            .grow(1.)
            .min_w(0.)
            .shrink();
        let line = row().w_full().min_h(32.).gap(12.).center_y().child(title);
        if let Value::Bool(on) = value {
            return line.child(toggle(&key, &setting.title, *on, c, set(Value::Bool(!on))));
        }
        if !setting.choices.is_empty() {
            let mut all = row().gap(4.).flex_wrap();
            for choice in setting.choices.iter().take(12) {
                let on = value.as_str() == Some(choice.as_str());
                all = all.child(pill(
                    c,
                    Choice::new(
                        format!("{key}-{choice}"),
                        choice.clone(),
                        on,
                        set(Value::String(choice.clone())),
                    ),
                ));
            }
            return line.child(all);
        }
        let at = (e.id.clone(), setting.key.clone());
        let Some(field) = self.extend.fields.get(&at) else {
            return line;
        };
        let changed = typed(setting, value).is_none_or(|now| now != field.text);
        let save = act(Input::Write(at.0.clone(), at.1.clone()));
        let press = save.clone();
        let entry = text_input(field, LABEL)
            .key(key.clone())
            .label(setting.title.clone())
            .placeholder("Not set", c.muted)
            .single_line()
            .color(c.text)
            .grow(1.)
            .on_edit_opt(move |s: &mut Self| s.extend.fields.get_mut(&at))
            .on_submit(move |s: &mut Self, tx| s.act(press.clone(), tx));
        line.child(
            row()
                .w(260.)
                .h(32.)
                .px(10.)
                .center_y()
                .radius(c.round(8.))
                .border(1., if field.focused { c.signal } else { c.line })
                .child(entry)
                .children(changed.then(|| {
                    crate::controls::tool(format!("{key}-save"), "Save", Icon::Check, c, save)
                })),
        )
    }

    pub fn routines_page(&self, list: El) -> El {
        let c = self.data.colors;
        let top = if self.extend.form.open {
            self.routine_form()
        } else {
            let new = act(Input::Form(true));
            row().child(primary("new-routine", "New routine", c, new))
        };
        let list = list.child(top);
        if self.extend.routines.is_empty() {
            return list.child(
                text("A routine starts an agent or runs a command by the clock.")
                    .font(LABEL)
                    .color(c.muted)
                    .wrap()
                    .px(4.),
            );
        }
        let rows = self.extend.routines.iter().map(|r| self.routine_row(r));
        list.child(card(c, rows.collect::<Vec<_>>()))
    }

    /// When it runs, when it runs next, and how it went last.
    fn routine_about(&self, r: &Routine) -> String {
        let now = self.now();
        let mut about = r.when.clone();
        if let Some(next) = r.next.filter(|_| r.active) {
            about = format!("{about} · next {}", crate::clock::moment(next));
        }
        if let Some((at, note)) = &r.last
            && !note.is_empty()
        {
            let when = match age(now, *at).as_str() {
                "now" => "just now".to_owned(),
                old => format!("{old} ago"),
            };
            about = format!("{about} · {when}: {note}");
        }
        about
    }

    fn routine_row(&self, r: &Routine) -> El {
        let c = self.data.colors;
        let about = self.routine_about(r);
        let failed = r
            .last
            .as_ref()
            .is_some_and(|(_, n)| n.starts_with("Failed"));
        let mark = match r.job {
            Job::Prompt(_) => Icon::Prompt,
            Job::Run(_) => Icon::Terminal,
        };
        let key = r.key.replace(':', "-");
        let line = row()
            .key(key.clone())
            .w_full()
            .h(54.)
            .px(14.)
            .gap(10.)
            .center_y()
            .child(mark.draw(16., c.muted))
            .child(
                col()
                    .grow(1.)
                    .min_w(0.)
                    .shrink()
                    .child(text(r.title.clone()).font(TITLE).color(c.text).truncate())
                    .child(
                        text(about)
                            .font(CAPTION)
                            .color(if failed { c.error } else { c.muted })
                            .truncate(),
                    ),
            )
            .child(small(
                format!("run-{key}"),
                "Run now",
                Icon::Play,
                c,
                act(Input::RunNow(r.key.clone())),
            ));
        self.routine_tools(line, r, &key)
    }

    fn routine_tools(&self, line: El, r: &Routine, key: &str) -> El {
        let c = self.data.colors;
        let Some(id) = r.id else {
            return line.child(text("Extension").font(CAPTION).color(c.muted));
        };
        line.child(small(
            format!("remove-{key}"),
            "Remove",
            Icon::Trash,
            c,
            act(Input::RemoveRoutine(id)),
        ))
        .child(toggle(
            &format!("on-{key}"),
            &r.title,
            r.active,
            c,
            act(Input::Routine(id, !r.active)),
        ))
    }

    fn routine_times(&self) -> El {
        let c = self.data.colors;
        let form = &self.extend.form;
        let mut times = row().gap(4.).flex_wrap();
        for time in TIMES {
            times = times.child(pill(
                c,
                Choice::new(
                    format!("when-{time}").replace([' ', ':'], "-"),
                    time,
                    form.when.text.trim() == time,
                    act(Input::When(time)),
                ),
            ));
        }
        times
    }

    fn routine_kinds(&self) -> El {
        let c = self.data.colors;
        let form = &self.extend.form;
        [(false, "Start an agent"), (true, "Run a command")]
            .into_iter()
            .fold(segments("routine-kind", c), |bar, (command, name)| {
                bar.child(segment(
                    format!("routine-command-{command}"),
                    name,
                    form.command == command,
                    c,
                    act(Input::Command(command)),
                ))
            })
    }

    fn routine_form(&self) -> El {
        let c = self.data.colors;
        let form = &self.extend.form;
        let hint = if form.command {
            "Command"
        } else {
            "What should the agent do?"
        };
        let good = When::read(&form.when.text).is_ok() && !form.what.text.trim().is_empty();
        let rows = [
            form_line(
                c,
                "Name",
                boxed(c, &form.title, ("routine-title", "Optional"), true, |s| {
                    &mut s.extend.form.title
                }),
            ),
            form_line(
                c,
                "When",
                col()
                    .w_full()
                    .gap(6.)
                    .child(boxed(
                        c,
                        &form.when,
                        ("routine-when", "daily 09:00"),
                        true,
                        |s| &mut s.extend.form.when,
                    ))
                    .child(self.routine_times()),
            ),
            form_line(c, "Does", self.routine_kinds()),
            form_line(
                c,
                if form.command { "Command" } else { "Prompt" },
                boxed(c, &form.what, ("routine-what", hint), false, |s| {
                    &mut s.extend.form.what
                }),
            ),
        ];
        let whole = col()
            .w_full()
            .padding(16.)
            .gap(12.)
            .radius(c.round(12.))
            .border(1., c.line)
            .children(rows);
        self.routine_foot(whole, good)
    }

    fn routine_foot(&self, mut card: El, good: bool) -> El {
        let c = self.data.colors;
        if !self.extend.form.command {
            let name = self.routine_project();
            card = card.child(form_line(
                c,
                "Project",
                row().child(self.dropdown("routine-project", "Project", &name)),
            ));
        }
        card.child(
            row()
                .gap(8.)
                .justify_end()
                .child(outline(
                    "routine-cancel",
                    "Cancel",
                    c,
                    act(Input::Form(false)),
                ))
                .child(primary("routine-add", "Add", c, act(Input::Add)).disabled(!good)),
        )
    }

    fn routine_project(&self) -> String {
        self.routine_projects()
            .into_iter()
            .find(|choice| choice.on)
            .map_or_else(|| "No project".into(), |choice| choice.label)
    }

    pub fn routine_projects(&self) -> Vec<Choice> {
        let now = self.extend.form.project;
        let none = Choice::new(
            "routine-in-none",
            "No project",
            now.is_none(),
            act(Input::ProjectOf(None)),
        );
        let store = self.store.as_ref();
        let own = self
            .data
            .overview
            .projects
            .iter()
            .filter(|p| store.is_none_or(|s| !s.is_scratch(p)));
        std::iter::once(none)
            .chain(own.map(|p| {
                Choice::new(
                    format!("routine-in-{}", p.id),
                    p.name.clone(),
                    now == Some(p.id),
                    act(Input::ProjectOf(Some(p.id))),
                )
            }))
            .collect()
    }
}

/// The picture of an extension is that of the first thing it shows.
fn own_icon(e: &Extension) -> &str {
    let panel = e.manifest.panels.first().map(|p| p.icon.as_str());
    let press = || e.manifest.buttons.first().map(|b| b.icon.as_str());
    panel.or_else(press).unwrap_or_default()
}

/// The text of a setting that is written, and nothing for a switch or a
/// choice.
fn typed(setting: &Setting, value: &Value) -> Option<String> {
    if !setting.choices.is_empty() {
        return None;
    }
    match value {
        Value::Bool(_) => None,
        Value::String(words) => Some(words.clone()),
        Value::Null => Some(String::new()),
        other => Some(other.to_string()),
    }
}

/// When something of an extension runs, and what that is.
pub fn does_row(c: crate::theme::Colors, when: String, what: String) -> El {
    row()
        .w_full()
        .gap(12.)
        .child(
            text(when)
                .font(LABEL)
                .color(c.text)
                .w(200.)
                .shrink_by(0.)
                .wrap(),
        )
        .child(
            text(what)
                .font(crate::controls::CODE)
                .color(c.muted)
                .wrap_anywhere()
                .grow(1.)
                .min_w(0.)
                .shrink(),
        )
}

fn form_line(c: crate::theme::Colors, name: &str, field: El) -> El {
    row()
        .w_full()
        .gap(12.)
        .child(
            text(name.to_owned())
                .font(LABEL)
                .color(c.muted)
                .w(74.)
                .shrink_by(0.)
                .pt(6.),
        )
        .child(col().grow(1.).min_w(0.).shrink().child(field))
}

fn boxed(
    c: crate::theme::Colors,
    edit: &TextEdit,
    (key, hint): (&'static str, &'static str),
    single: bool,
    on_edit: impl Fn(&mut Studio) -> &mut TextEdit + 'static,
) -> El {
    let field = text_input(edit, if single { LABEL } else { BODY })
        .key(key)
        .label(hint)
        .placeholder(hint, c.muted)
        .color(c.text)
        .grow(1.)
        .min_w(0.)
        .shrink();
    let field = if single {
        field.single_line()
    } else {
        field.wrap_anywhere().min_h(66.)
    };
    row()
        .w_full()
        .min_h(32.)
        .px(10.)
        .py(if single { 0. } else { 8. })
        .center_y()
        .radius(c.round(8.))
        .border(1., if edit.focused { c.signal } else { c.line })
        .child(field.on_edit(on_edit))
}
