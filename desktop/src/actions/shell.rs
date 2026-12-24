//! `ActionShell`'s actions beside the project's own: the same list both
//! programs use, run from here, and where new ones are made.
use super::{ActionRevision, Response, Use};
use crate::{
    Action, Event, Pane, Studio,
    controls::{
        BODY, CAPTION, CODE, Icon, LABEL, button, over_row, primary, scroll, small, turning,
    },
    search::cursor::Row,
    settings::rows::outline,
};
use omarchycode::actionshell::{ActionShell, ShellAction};
use rune::{El, TextEdit, TextStyle, Tx, col, el, row, text, text_input};
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

/// How long typing has to rest before its words are looked up.
const REST: Duration = Duration::from_millis(40);
/// How long a send waits to learn whether an action takes it.
const HOLD: Duration = Duration::from_millis(500);

#[derive(Clone)]
pub enum Input {
    Pick(String),
    /// Put its words in the prompt, or ask for what it still needs.
    Add(String),
    /// Put a listed choice in a field.
    Choose(usize, String),
    Run(String),
    /// Run it from its row, or ask for what it still needs.
    Start(String),
    /// Run what is typed in the composer.
    RunWords,
    /// Send those words to the model after all.
    AskModel,
    Undo,
    /// Open the form: empty, or with an action made here.
    Form(Option<String>),
    Save,
    Remove(String),
    Close,
}

pub enum Reply {
    Listed(Result<Vec<ShellAction>, String>),
    Choices(String, Vec<Vec<(String, String)>>),
    /// The title of what ran, whether it can be taken back, and what it said.
    Ran(String, bool, Result<String, String>),
    Means(String, Option<String>),
    Saved(Result<String, String>),
}

#[derive(Default)]
struct Form {
    name: Option<String>,
    say: TextEdit,
    run: TextEdit,
}

#[derive(Default)]
pub struct State {
    /// The command, once it was looked for.
    tool: std::cell::OnceCell<Option<ActionShell>>,
    list: Vec<ShellAction>,
    error: Option<String>,
    loading: bool,
    picked: Option<String>,
    values: Vec<TextEdit>,
    spare: TextEdit,
    choices: BTreeMap<String, Vec<Vec<(String, String)>>>,
    running: Option<String>,
    undoable: bool,
    form: Option<Form>,
    typed: Option<(String, Instant)>,
    asked: String,
    /// Words sent before it was known what they do.
    held: Option<(String, Instant)>,
    /// Words that go to the model though an action knows them.
    declined: String,
    asking: bool,
    /// Words that were looked up, and what they would do.
    hint: Option<(String, String)>,
}

impl State {
    fn value(&mut self, index: usize) -> &mut TextEdit {
        match self.values.get_mut(index) {
            Some(value) => value,
            None => &mut self.spare,
        }
    }

    pub(super) fn unpick(&mut self) {
        self.picked = None;
    }

    fn find(&self, name: &str) -> Option<&ShellAction> {
        self.list.iter().find(|a| a.name == name)
    }
}

fn op(input: Input) -> Action {
    Action::Use(Use::Shell(input))
}

impl Studio {
    /// The installed `ActionShell`. Only the real window looks for it, so a
    /// test never runs anything on this computer.
    fn shell_tool(&self) -> Option<ActionShell> {
        if !self.library_ui.interactive {
            return None;
        }
        self.shell.tool.get_or_init(ActionShell::installed).clone()
    }

    fn shell_task(&mut self, work: impl FnOnce(ActionShell) -> Reply + Send + 'static) -> bool {
        let Some(tool) = self.shell_tool() else {
            return false;
        };
        let Some(worker) = &self.worker else {
            return false;
        };
        let job = worker.task(move |_| Event::Actions(Box::new(Response::Shell(work(tool)))));
        if let Err(e) = &job {
            self.note = Some(e.to_string());
        }
        job.is_ok()
    }

    pub(super) fn load_shell(&mut self) {
        if !self.shell.loading {
            self.shell.loading =
                self.shell_task(|tool| Reply::Listed(tool.list().map_err(|e| e.to_string())));
        }
    }

    pub(super) fn shell_shown(&self) -> bool {
        !self.shell.list.is_empty() || self.shell.form.is_some() || self.shell.error.is_some()
    }

    pub(super) fn shell_picked(&self) -> bool {
        self.shell.picked.is_some()
    }

    pub(super) fn shell_reply(&mut self, reply: Reply) {
        match reply {
            Reply::Listed(result) => {
                self.shell.loading = false;
                match result {
                    Ok(list) => {
                        self.shell.list = list;
                        self.shell.error = None;
                    }
                    Err(e) => self.shell.error = Some(e),
                }
            }
            Reply::Choices(name, choices) => {
                self.shell.choices.insert(name, choices);
            }
            Reply::Ran(title, undo, result) => {
                self.shell.running = None;
                self.shell.undoable = undo && result.is_ok();
                self.note = Some(match result {
                    Ok(said) if said.is_empty() => format!("{title}: done."),
                    Ok(said) => format!("{title}: {}", said.replace('\n', " ")),
                    Err(e) => format!("{title} did not work. {e}"),
                });
                self.refresh();
            }
            Reply::Means(words, title) => {
                self.shell.asking = false;
                self.shell.hint = title.map(|title| (words.clone(), title));
                self.shell.asked = words;
            }
            Reply::Saved(Ok(name)) => {
                self.shell.running = None;
                self.shell.form = None;
                self.shell.picked = Some(name).filter(|n| !n.is_empty());
                self.shell.values.clear();
                self.load_shell();
            }
            Reply::Saved(Err(e)) => {
                self.shell.running = None;
                self.note = Some(e);
            }
        }
    }

    pub(super) fn shell_input(&mut self, input: &Input, tx: &mut Tx) {
        match input {
            Input::Pick(name) => self.pick_shell(name, tx),
            Input::Add(name) => self.add_shell(name, tx),
            Input::Choose(at, value) => *self.shell.value(*at) = TextEdit::new(value.clone()),
            Input::Run(name) => self.run_shell(name),
            Input::Start(name) => self.begin_shell(name, tx),
            Input::RunWords => self.run_words(),
            Input::AskModel => {
                self.active
                    .draft
                    .text
                    .trim()
                    .clone_into(&mut self.shell.declined);
                self.shell.hint = None;
                self.submit();
            }
            Input::Undo => {
                self.shell.undoable = false;
                self.start_shell("Undo", None, |tool| (false, tool.undo()));
            }
            Input::Form(name) => {
                let action = name.as_deref().and_then(|n| self.shell.find(n));
                self.shell.form = Some(action.map_or_else(Form::default, |a| Form {
                    name: Some(a.name.clone()),
                    say: TextEdit::new(a.says.join(" | ")),
                    run: TextEdit::new(a.steps.first().cloned().unwrap_or_default()),
                }));
                tx.focus("shell-say", false);
            }
            Input::Save => self.save_shell(),
            Input::Remove(name) => {
                let name = name.clone();
                self.shell.picked = None;
                self.shell_task(move |tool| {
                    Reply::Saved(
                        tool.remove(&name)
                            .map(|()| String::new())
                            .map_err(|e| e.to_string()),
                    )
                });
            }
            Input::Close => self.shell.form = None,
        }
    }

    fn begin_shell(&mut self, name: &str, tx: &mut Tx) {
        let Some(action) = self.shell.find(name) else {
            return;
        };
        let shown = self.shell.picked.as_deref() == Some(name);
        let empty = self
            .shell
            .values
            .iter()
            .position(|v| v.text.trim().is_empty());
        if action.slots.is_empty() {
            self.shell.picked = None;
            self.shell.values.clear();
            self.run_shell(name);
        } else if !shown {
            self.pick_shell(name, tx);
        } else if let Some(at) = empty {
            tx.focus(format!("shell-slot-{at}"), false);
        } else {
            self.run_shell(name);
        }
    }

    /// Puts an action in the prompt in words. Alone there it still runs as an
    /// action, and with other words around it the model reads it.
    pub(super) fn add_shell(&mut self, name: &str, tx: &mut Tx) {
        let Some(action) = self.shell.find(name) else {
            return;
        };
        let open = self.shell.picked.as_deref() == Some(name);
        let values: Vec<String> = self.shell.values.iter().map(|v| v.text.clone()).collect();
        let values = if open { &values[..] } else { &[] };
        if let Some(title) = action.request(values).map(|said| sentence(&said)) {
            self.shell.picked = None;
            self.add_words(&title, tx);
        } else if open {
            self.note = Some("Fill in every field first.".into());
        } else {
            self.pick_shell(name, tx);
        }
    }

    /// The shared actions the arrow keys go through.
    pub(super) fn shared_rows(&self) -> impl Iterator<Item = Row> {
        let found = if self.shell.form.is_some() {
            Vec::new()
        } else {
            self.matching_shell()
        };
        found.into_iter().map(|a| Row::Shared(a.name.clone()))
    }

    /// Enter on a shared action: its words go in the prompt, or its first
    /// field opens. With Ctrl it runs.
    pub(crate) fn take_shell(&mut self, name: &str, run: bool, tx: &mut Tx) {
        if run {
            self.begin_shell(name, tx);
        } else if self.shell.picked.as_deref() == Some(name) {
            tx.focus("shell-slot-0", false);
        } else {
            self.add_shell(name, tx);
        }
    }

    /// A choice is taken by the start of its name.
    fn complete_slot(&mut self, name: &str, at: usize) {
        let typed = self.shell.value(at).text.trim().to_lowercase();
        let lists = self.shell.choices.get(name).and_then(|l| l.get(at));
        let choices = lists.map_or(&[][..], Vec::as_slice);
        if typed.is_empty() || choices.iter().any(|(v, _)| v.to_lowercase() == typed) {
            return;
        }
        let first = choices
            .iter()
            .find(|(_, n)| n.to_lowercase().contains(&typed));
        if let Some(value) = first.map(|(value, _)| value.clone()) {
            *self.shell.value(at) = TextEdit::new(value);
        }
    }

    /// The first shared action the search shows.
    pub(super) fn first_shell(&self) -> Option<String> {
        self.matching_shell().first().map(|a| a.name.clone())
    }

    fn pick_shell(&mut self, name: &str, tx: &mut Tx) {
        if self.shell.picked.as_deref() == Some(name) && !self.library_ui.page_mode {
            self.shell.picked = None;
            return;
        }
        let Some(action) = self.shell.find(name).cloned() else {
            return;
        };
        self.shell.picked = Some(action.name.clone());
        self.shell.values = action.slots.iter().map(|_| TextEdit::default()).collect();
        if action.slots.is_empty() {
            return;
        }
        tx.focus("shell-slot-0", false);
        if !self.shell.choices.contains_key(&action.name) {
            self.shell_task(move |tool| {
                let lists = action.slots.iter().map(|s| tool.choices(s)).collect();
                Reply::Choices(action.name, lists)
            });
        }
    }

    /// Runs something and notes it in the thread that is open.
    fn start_shell(
        &mut self,
        title: &str,
        name: Option<&str>,
        work: impl FnOnce(&ActionShell) -> (bool, omarchycode::Result<String>) + Send + 'static,
    ) -> bool {
        if self.shell.running.is_some() {
            self.note = Some("Another action is still running.".into());
            return false;
        }
        let Some(tool) = self.shell_tool() else {
            return false;
        };
        let Some(worker) = &self.worker else {
            return false;
        };
        let thread = self.active.target.thread;
        let words = title.to_owned();
        let job = worker.task(move |store| {
            let (undo, outcome) = work(&tool);
            if let Some(id) = thread {
                store.tell_shell(id, &words, &outcome);
            }
            Event::Actions(Box::new(Response::Shell(Reply::Ran(
                words,
                undo,
                outcome.map_err(|e| e.to_string()),
            ))))
        });
        match job {
            Ok(()) => self.shell.running = Some(name.unwrap_or(title).to_owned()),
            Err(e) => self.note = Some(e.to_string()),
        }
        self.shell.running.is_some()
    }

    fn run_shell(&mut self, name: &str) {
        let Some(action) = self.shell.find(name).cloned() else {
            return;
        };
        let values: Vec<String> = self.shell.values.iter().map(|v| v.text.clone()).collect();
        let Some(title) = action.request(&values) else {
            self.note = Some("Fill in every field first.".into());
            return;
        };
        let title = sentence(&title);
        self.start_shell(&title, Some(name), move |tool| {
            (action.undo, tool.run(&action, &values))
        });
    }

    fn run_words(&mut self) {
        let Some((words, title)) = self.shell.hint.clone() else {
            return;
        };
        if self.action_words(&self.active) == Some(&words)
            && self.start_shell(&title, None, move |tool| (true, tool.run_words(&words)))
        {
            self.shell.hint = None;
            self.typed_left(self.active.number, omarchycode::typed::End::Sent);
            self.active.draft.clear();
        }
    }

    /// The words of a draft an action could answer: one short line, alone.
    fn action_words<'a>(&self, pane: &'a Pane) -> Option<&'a str> {
        let words = pane.draft.text.trim();
        let plain = pane.number == self.active.number
            && pane.files.is_empty()
            && pane.quotes.is_empty()
            && !words.is_empty()
            && words.len() <= 200
            && !words.contains('\n')
            && !words.starts_with(['/', '-', '$'])
            && words != self.shell.declined;
        plain.then_some(words)
    }

    fn action_title(&self, pane: &Pane) -> Option<&str> {
        let (words, title) = self.shell.hint.as_ref()?;
        (self.action_words(pane) == Some(words) && self.draft_action().is_none())
            .then_some(title.as_str())
    }

    /// Whether sending this draft runs an action here and asks no model.
    pub fn runs_action(&self, pane: &Pane) -> bool {
        self.action_title(pane).is_some()
    }

    /// Takes a send that runs an action. One that comes before its words were
    /// looked up waits a moment for the answer.
    pub fn send_to_action(&mut self) -> bool {
        if self.runs_action(&self.active) {
            self.run_words();
            return true;
        }
        let Some(words) = self.action_words(&self.active).map(str::to_owned) else {
            return false;
        };
        if self.shell.asked == words || self.draft_action().is_some() || self.shell_tool().is_none()
        {
            return false;
        }
        if self.shell.held.as_ref().is_none_or(|(w, _)| *w != words) {
            self.shell.held = Some((words, Instant::now()));
        }
        true
    }

    /// Lets a waiting send go once it is known where, or after a moment.
    fn release_held(&mut self, tx: &mut Tx) -> bool {
        let Some((words, at)) = self.shell.held.clone() else {
            return false;
        };
        let same = self.action_words(&self.active) == Some(&words);
        let left = HOLD.saturating_sub(at.elapsed());
        if same && self.shell.asked != words && !left.is_zero() {
            tx.wake_after(left);
            return false;
        }
        self.shell.held = None;
        if same {
            self.shell.asked = words;
            self.submit();
        }
        true
    }

    fn save_shell(&mut self) {
        let Some(form) = &self.shell.form else { return };
        if self.shell.running.is_some() {
            return;
        }
        let (name, say, run) = (
            form.name.clone(),
            form.say.text.clone(),
            form.run.text.clone(),
        );
        if self.shell_task(move |tool| {
            Reply::Saved(
                tool.save(name.as_deref(), &say, &run)
                    .map_err(|e| e.to_string()),
            )
        }) {
            self.shell.running = Some("form".into());
        }
    }

    /// Looks up what is typed once it rests, so a request an action is sure
    /// of can run without a model.
    pub fn poll_shell(&mut self, tx: &mut Tx) -> bool {
        let turning = self.shell.running.is_some();
        if turning && self.library_ui.interactive {
            tx.wake_after(crate::controls::SPIN);
        }
        let turning = self.release_held(tx) | turning;
        let Some(words) = self.action_words(&self.active) else {
            return turning;
        };
        if self.shell.asked == words || self.shell.asking {
            return turning;
        }
        if self.shell.typed.as_ref().is_none_or(|(t, _)| t != words) {
            self.shell.typed = Some((words.to_owned(), Instant::now()));
        }
        let rested = self
            .shell
            .typed
            .as_ref()
            .map_or(Duration::ZERO, |(_, at)| at.elapsed());
        if rested < REST && self.shell.held.is_none() {
            tx.wake_after(REST.saturating_sub(rested));
            return turning;
        }
        let words = words.to_owned();
        self.shell.asking = self.shell_task(move |tool| {
            let title = tool.means(&words).map(|(_, title)| title);
            Reply::Means(words, title)
        });
        turning
    }
}

impl Studio {
    /// What the draft would do as an action, over the composer.
    pub(super) fn shell_hint(&self, pane: &Pane, card: El) -> El {
        let c = self.data.colors;
        let Some(title) = self.action_title(pane) else {
            return card;
        };
        let n = pane.number;
        let same = title.to_lowercase() == pane.draft.text.trim().to_lowercase();
        let said = if same {
            "Runs on this computer, without a model".to_owned()
        } else {
            format!("{title}. Runs on this computer, without a model")
        };
        let choice = |key: &str, label: &'static str, color, input| {
            button(format!("pane-{n}/{key}"), label, c, op(input))
                .h(26.)
                .shrink_by(0.)
                .child(text(label).font(CAPTION).color(color))
        };
        card.child(
            row()
                .key(format!("pane-{n}/action"))
                .w_full()
                .center_y()
                .gap(4.)
                .pl(6.)
                .child(
                    text(said)
                        .font(CAPTION)
                        .color(c.muted)
                        .grow(1.)
                        .min_w(0.)
                        .shrink()
                        .truncate(),
                )
                .child(choice(
                    "ask-model",
                    "Ask the model instead",
                    c.muted,
                    Input::AskModel,
                ))
                .child(choice("run-shell", "Run", c.signal, Input::RunWords)),
        )
    }

    pub(super) fn action_group(&self, name: &'static str) -> El {
        row()
            .h(26.)
            .px(6.)
            .center_y()
            .child(text(name).font(CAPTION).color(self.data.colors.muted))
    }

    pub(super) fn new_action_button(&self) -> Option<El> {
        let there = !self.shell.list.is_empty();
        there.then(|| {
            small(
                "shell-new",
                "New action",
                Icon::Add,
                self.data.colors,
                op(Input::Form(None)),
            )
        })
    }

    fn matching_shell(&self) -> Vec<&ShellAction> {
        let words = omarchycode::fuzzy::words(&self.field.text);
        let found = self.shell.list.iter().filter_map(|a| {
            let about = format!("{} {} {}", a.name, a.says.join(" "), a.tags.join(" "));
            let far = omarchycode::fuzzy::distance(&words, &about.to_lowercase())?;
            Some((far, a))
        });
        let mut found = omarchycode::fuzzy::rank(found);
        found.truncate(256);
        found
    }

    /// The shared actions, each with its fields right under it once picked.
    pub(super) fn shell_rows(&self, mut list: El) -> El {
        let c = self.data.colors;
        if let Some(form) = &self.shell.form {
            return list.child(self.shell_form(form));
        }
        let found = self.matching_shell();
        list = list.child(
            row()
                .center_y()
                .child(self.action_group("Shared with ActionShell"))
                .child(el().grow(1.))
                .children(self.shell.undoable.then(|| {
                    button("shell-undo", "Undo the last action", c, op(Input::Undo))
                        .h(24.)
                        .child(text("Undo last").font(CAPTION).color(c.signal))
                })),
        );
        if let Some(e) = &self.shell.error {
            list = list.child(text(e.clone()).font(LABEL).color(c.muted).wrap().px(6.));
        } else if found.is_empty() {
            list = list.child(
                text("No matching actions.")
                    .font(LABEL)
                    .color(c.muted)
                    .px(6.),
            );
        }
        let at = self.popup_row();
        for action in found {
            let open = self.shell.picked.as_ref() == Some(&action.name);
            let here = at == Some(Row::Shared(action.name.clone()));
            list = list.child(self.shell_line(action, open, here));
            if open {
                list = list.child(
                    self.shell_fields(action)
                        .key(format!("shell-fields-{}", action.name))
                        .px(6.)
                        .pt(4.)
                        .pb(10.),
                );
            }
        }
        list
    }

    fn shell_line(&self, action: &ShellAction, open: bool, here: bool) -> El {
        let c = self.data.colors;
        let title = action.title();
        let busy = self.shell.running.as_ref() == Some(&action.name);
        let adds = action.slots.is_empty() && !self.library_ui.page_mode;
        let press = if adds { Input::Add } else { Input::Pick };
        let line = button(
            format!("shell-{}", action.name),
            title.clone(),
            c,
            op(press(action.name.clone())),
        )
        .help(if adds {
            "Add to the prompt"
        } else {
            "Show what it needs"
        })
        .h(30.)
        .grow(1.)
        .shrink()
        .min_w(0.)
        .child(if busy {
            crate::controls::spinning(14., c.signal)
        } else {
            Icon::Actions.draw(14., if open { c.signal } else { c.muted })
        })
        .child(
            text(title.clone())
                .font(LABEL)
                .color(c.text)
                .grow(1.)
                .min_w(0.)
                .shrink()
                .truncate(),
        )
        .children((!adds).then(|| turning(open, 12., c.muted)));
        let start = op(Input::Start(action.name.clone()));
        let edit = (adds && action.own).then(|| {
            small(
                format!("shell-edit-{}", action.name),
                "Edit this action",
                Icon::Edit,
                c,
                op(Input::Form(Some(action.name.clone()))),
            )
            .w(24.)
            .h(24.)
        });
        let run = self.run_button(
            format!("shell-start-{}", action.name),
            &title,
            self.shell.running.is_some(),
            start,
        );
        row()
            .hover_group()
            .center_y()
            .radius(c.round(8.))
            .fill(c.picked(open || here))
            .child(line)
            .child(over_row(row().children(edit).child(run), open || here, c))
    }

    fn shell_fields(&self, action: &ShellAction) -> El {
        let c = self.data.colors;
        let mut block = col().gap(8.);
        let lists = self.shell.choices.get(&action.name);
        for (i, slot) in action.slots.iter().enumerate() {
            let value = self.shell.values.get(i).unwrap_or(&self.shell.spare);
            let name = action.name.clone();
            let last = i.saturating_add(1) >= action.slots.len();
            let input = text_input(value, LABEL)
                .key(format!("shell-slot-{i}"))
                .single_line()
                .label(slot.name.clone())
                .placeholder(slot.name.clone(), c.muted)
                .color(c.text)
                .w_full()
                .on_edit(move |s: &mut Self| s.shell.value(i))
                .on_submit(move |s: &mut Self, tx| {
                    s.complete_slot(&name, i);
                    if last {
                        s.act(op(Input::Run(name.clone())), tx);
                    } else {
                        tx.focus(format!("shell-slot-{}", i.saturating_add(1)), false);
                    }
                });
            block = block.child(self.shell_frame(value.focused, input));
            let typed = value.text.trim().to_lowercase();
            let choices = lists.and_then(|l| l.get(i)).map_or(&[][..], Vec::as_slice);
            let exact = choices.iter().any(|(v, _)| v.to_lowercase() == typed);
            let mut chips = row().flex_wrap().gap(4.);
            let shown = choices
                .iter()
                .filter(|(_, n)| exact || n.to_lowercase().contains(&typed))
                .take(12);
            for (choice, label) in shown {
                let on = choice.to_lowercase() == typed;
                chips = chips.child(
                    outline(
                        format!("shell-choice-{i}-{choice}"),
                        label,
                        c,
                        op(Input::Choose(i, choice.clone())),
                    )
                    .h(26.)
                    .px(9.)
                    .fill(c.text.alpha(if on { 0.10 } else { 0. })),
                );
            }
            if !choices.is_empty() {
                block = block.child(chips);
            }
        }
        block.child(self.shell_buttons(action))
    }

    fn shell_frame(&self, focused: bool, input: El) -> El {
        let c = self.data.colors;
        row()
            .min_w(0.)
            .h(36.)
            .px(12.)
            .center_y()
            .radius(c.soft(8.))
            .fill(c.surface)
            .border(1., if focused { c.signal } else { c.line })
            .child(input)
    }

    fn shell_buttons(&self, action: &ShellAction) -> El {
        let c = self.data.colors;
        let busy = self.shell.running.as_ref() == Some(&action.name);
        let name = || action.name.clone();
        let mut buttons = row().center_y().gap(6.).child(
            primary(
                "shell-run",
                if busy { "Running…" } else { "Run" },
                c,
                op(Input::Run(name())),
            )
            .h(28.)
            .disabled(self.shell.running.is_some()),
        );
        buttons =
            buttons.child(outline("shell-add", "Add to prompt", c, op(Input::Add(name()))).h(28.));
        if action.own {
            buttons = buttons
                .child(outline("shell-edit", "Edit", c, op(Input::Form(Some(name())))).h(28.))
                .child(outline("shell-remove", "Remove", c, op(Input::Remove(name()))).h(28.));
        }
        buttons.child(el().grow(1.)).child(
            text(action.tags.join(" · "))
                .font(CAPTION)
                .color(c.muted)
                .truncate(),
        )
    }

    fn shell_form(&self, form: &Form) -> El {
        let c = self.data.colors;
        let field = |key: &'static str, hint: &'static str, edit: &TextEdit, say: bool| {
            let input = text_input(edit, LABEL)
                .key(key)
                .single_line()
                .label(hint)
                .placeholder(hint, c.muted)
                .color(c.text)
                .w_full()
                .on_edit(move |s: &mut Self| {
                    let form = s.shell.form.get_or_insert_default();
                    if say { &mut form.say } else { &mut form.run }
                })
                .on_submit(move |s: &mut Self, tx| {
                    if say {
                        tx.focus("shell-command", false);
                    } else {
                        s.act(op(Input::Save), tx);
                    }
                });
            self.shell_frame(edit.focused, input)
        };
        let title = if form.name.is_some() {
            "Edit action"
        } else {
            "New action"
        };
        let note = "Words in braces are filled in each time, and the command reads them by name: open {page:text} runs xdg-open \"$page\". It works here and in ActionShell.";
        let saving = self.shell.running.is_some();
        col()
            .key("shell-form")
            .px(6.)
            .py(8.)
            .gap(8.)
            .child(text(title).font(BODY).color(c.text))
            .child(field(
                "shell-say",
                "What you say, e.g. start my timer",
                &form.say,
                true,
            ))
            .child(field(
                "shell-command",
                "What it runs, e.g. omarchy timer start",
                &form.run,
                false,
            ))
            .child(text(note).font(CAPTION).color(c.muted).wrap())
            .child(
                row()
                    .gap(6.)
                    .child(
                        primary("shell-save", "Save", c, op(Input::Save))
                            .h(28.)
                            .disabled(saving),
                    )
                    .child(outline("shell-cancel", "Cancel", c, op(Input::Close)).h(28.)),
            )
    }

    /// The Actions page: the project's own and the shared ones in one list,
    /// and what the picked one does beside it.
    pub(super) fn shared_page(&self, page: El, width: f32, own: Vec<&ActionRevision>) -> El {
        let wide = width >= 625.;
        let picked = self
            .shell
            .picked
            .as_deref()
            .and_then(|n| self.shell.find(n));
        let current = own
            .iter()
            .copied()
            .find(|a| self.library.selected.as_ref() == Some(&a.action))
            .filter(|_| picked.is_none());
        let mut list = scroll("action-list").gap(2.);
        if !own.is_empty() {
            list = list.child(self.action_group("This project"));
        }
        for item in own {
            let on = current.is_some_and(|c| c.revision == item.revision);
            list = list.child(self.action_item(item, on));
        }
        list = list.child(self.action_group("Shared with ActionShell"));
        for action in self.matching_shell() {
            let on = picked.is_some_and(|p| p.name == action.name);
            list = list.child(self.shell_line(action, on, false));
        }
        let nav = col()
            .min_h(0.)
            .gap(10.)
            .child(row().child(self.finder("Search actions")))
            .child(list);
        let detail = if let Some(form) = &self.shell.form {
            scroll("shell-detail").child(self.shell_form(form).max_w(560.))
        } else if let Some(action) = picked {
            self.shell_detail(action)
        } else if let Some(item) = current {
            self.action_detail(item)
        } else {
            scroll("shell-detail").child(
                text("Pick an action to see what it does.")
                    .font(LABEL)
                    .color(self.data.colors.muted),
            )
        };
        let (split, nav) = if wide {
            (row(), nav.w(if width < 760. { 230. } else { 300. }))
        } else {
            (col(), nav.h(220.))
        };
        page.child(
            split
                .grow(1.)
                .min_h(0.)
                .gap(if width < 760. { 12. } else { 24. })
                .child(nav)
                .child(detail.min_w(0.).grow(1.).shrink()),
        )
    }

    fn shell_detail(&self, action: &ShellAction) -> El {
        let c = self.data.colors;
        let mut page = scroll(format!("shell-detail-{}", action.name))
            .gap(14.)
            .child(
                text(action.title())
                    .font(TextStyle::new(20., 610.))
                    .color(c.text)
                    .wrap(),
            )
            .child(self.shell_fields(action).max_w(560.))
            .child(el().h(1.).fill(c.line))
            .child(self.action_group("What you can say"));
        for say in action.says.iter().take(24) {
            page = page.child(text(say.clone()).font(LABEL).color(c.text).wrap().px(6.));
        }
        page = page.child(self.action_group("What it runs"));
        for step in action.steps.iter().take(24) {
            page = page.child(
                text(step.clone())
                    .font(CODE)
                    .color(c.text)
                    .selectable(true)
                    .wrap()
                    .px(6.),
            );
        }
        page
    }
}

/// Words as a sentence begins.
fn sentence(words: &str) -> String {
    let mut chars = words.chars();
    chars.next().map_or_else(String::new, |c| {
        format!("{}{}", c.to_uppercase(), chars.as_str())
    })
}

mod samples {
    use super::{ShellAction, State};

    impl State {
        /// Made-up actions for pictures.
        pub fn sample(&mut self) {
            self.list = [
                ("lamp-off", "Turn off the lamp"),
                ("tv-off", "Turn off my TV"),
                ("tv-pause", "Pause my TV"),
                ("timer", "Start a timer"),
            ]
            .map(|(name, say)| ShellAction {
                name: name.into(),
                says: vec![say.into()],
                ..ShellAction::default()
            })
            .into();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Panel, check::click, tests::workspace};
    use anyhow::{Context, Result};

    fn action(name: &str, say: &str) -> ShellAction {
        ShellAction {
            name: name.into(),
            says: vec![say.into()],
            own: name == "mine",
            ..ShellAction::default()
        }
    }

    #[test]
    fn an_action_is_found_and_taken_without_the_mouse() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut rt = workspace(&dir, 1)?;
        let press = |rt: &mut rune::Runtime<Studio>, key: rune::Key| {
            rt.key(rune::KeyEvent::from(key));
            rt.frame(0.);
        };
        click(&mut rt, "pane-1/prompt")?;
        rt.update(|s, tx| {
            s.shell.list = vec![
                action("lamp-off", "turn off the lamp"),
                action("tv-off", "turn off my tv"),
                action("mine", "start my timer"),
            ];
            s.act(Action::Show(Panel::Actions), tx);
            s.library.loading = false;
            tx.settle();
        });
        rt.frame(0.);
        rt.paste("turn off");
        rt.frame(0.);
        assert_eq!(rt.state.field.text, "turn off");
        press(&mut rt, rune::Key::Down);
        press(&mut rt, rune::Key::Enter);
        assert!(rt.state.panel.is_none());
        assert_eq!(rt.state.active.draft.text, "Turn off my tv");
        Ok(())
    }

    #[test]
    fn shared_actions_are_found_picked_and_offered_for_the_words_typed() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut rt = workspace(&dir, 1)?;
        rt.update(|s, tx| {
            s.shell.list = vec![
                action("tv-off", "turn off my tv"),
                action("mine", "start my timer"),
            ];
            s.act(Action::Show(Panel::Actions), tx);
            s.library.loading = false;
            tx.settle();
        });
        rt.frame(0.);
        assert!(rt.find("shell-tv-off").is_some());
        assert!(rt.find("shell-start-tv-off").is_some());
        click(&mut rt, "field")?;
        rt.paste("timer");
        rt.frame(0.);
        assert!(rt.find("shell-tv-off").is_none());
        click(&mut rt, "shell-edit-mine")?;
        let form = rt.state.shell.form.as_ref().context("form")?;
        assert_eq!(form.say.text, "start my timer");
        click(&mut rt, "shell-cancel")?;
        click(&mut rt, "shell-new")?;
        assert!(rt.find("shell-save").is_some());
        click(&mut rt, "shell-cancel")?;
        click(&mut rt, "shell-mine")?;
        assert_eq!(rt.state.active.draft.text, "Start my timer");
        assert!(rt.state.panel.is_none());

        rt.update(|s, tx| {
            s.active.draft = TextEdit::new("turn off my tv");
            s.shell_reply(Reply::Means(
                "turn off my tv".into(),
                Some("Turn off my tv".into()),
            ));
            tx.settle();
        });
        rt.frame(0.);
        assert!(rt.find("pane-1/run-shell").is_some());
        rt.update(|s, _| s.active.draft = TextEdit::new("turn off my tv please"));
        rt.frame(0.);
        assert!(rt.find("pane-1/run-shell").is_none());
        assert!(rt.find("pane-1/runs-action").is_none());
        Ok(())
    }

    #[test]
    fn enter_runs_what_the_prompt_says_it_runs_and_the_model_is_one_press_away() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut rt = workspace(&dir, 1)?;
        let words = "turn off my tv";
        click(&mut rt, "pane-1/prompt")?;
        rt.paste(words);
        rt.frame(0.);
        assert!(!rt.state.runs_action(&rt.state.active));
        rt.update(|s, tx| {
            s.shell_reply(Reply::Means(words.into(), Some("Turn off my tv".into())));
            tx.settle();
        });
        rt.frame(0.);
        assert!(rt.find("pane-1/runs-action").is_some(), "no icon beside it");
        let spans = rt.state.draft_spans(&rt.state.active);
        assert_eq!(spans.first().map(|s| s.end), Some(14));
        rt.update(|s, _| assert!(s.send_to_action(), "it went to the model"));
        assert!(!rt.state.pending.write && rt.state.jobs.is_empty());
        click(&mut rt, "pane-1/ask-model")?;
        assert!(!rt.state.runs_action(&rt.state.active));
        assert!(rt.find("pane-1/runs-action").is_none());
        rt.update(|s, _| assert!(!s.send_to_action(), "it still runs the action"));
        Ok(())
    }
}
