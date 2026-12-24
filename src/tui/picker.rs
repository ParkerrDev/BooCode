mod files;
mod limits;
mod list;
mod threads;
use super::{Desk, clip, rgb, wrap};
use anyhow::{Context, Result, ensure};
use crossterm::{
    cursor,
    event::{KeyCode, KeyEvent, KeyModifiers},
    queue,
    style::{Print, SetBackgroundColor, SetForegroundColor},
    terminal::{Clear, ClearType},
};
use omarchycode::{Message, Palette, Store};
use std::{collections::VecDeque, io::Write};

#[derive(Clone, Copy)]
enum Action {
    Attach,
    Prompts,
    Messages,
    New(bool),
    Threads,
    Branches(i64),
    Files,
    Zoom,
    Reload,
    Rewind,
    Limits,
    Prompt(usize),
    Message(usize),
    Provider(usize, bool),
    Open(i64),
    Folders,
    Folder(Option<usize>),
}

struct Item {
    label: String,
    search: String,
    action: Action,
}

impl Item {
    fn new(label: &str, action: Action) -> Self {
        Self {
            label: clip(label, 256),
            search: label.to_lowercase(),
            action,
        }
    }
}

enum Search {
    Prompts,
    History(i64, String),
}

#[derive(Default)]
struct Pages {
    before: Option<i64>,
    older: Option<i64>,
    newer: VecDeque<Option<i64>>,
}

pub struct Picker {
    list: Option<list::List>,
    rewind: Option<omarchycode::RewindPoint>,
    files: Option<Box<files::History>>,
    limits: Option<limits::Limits>,
    pages: Pages,
    source: Option<Search>,
    loaded: Option<String>,
    title: String,
    attaching: bool,
    /// The Conversations list, where Ctrl+R copies a reference and Ctrl+L a link.
    threads: bool,
    items: Vec<Item>,
    selection: usize,
    query: String,
    messages: Vec<Message>,
    prompts: Vec<String>,
    providers: Vec<String>,
    folders: Vec<String>,
    edit: Option<Message>,
    queued: Option<super::outbox::Edit>,
    prior: Option<omarchycode::Revision>,
    offset: usize,
}

impl Picker {
    fn new(title: &str) -> Self {
        Self {
            title: title.into(),
            list: None,
            rewind: None,
            attaching: false,
            threads: false,
            limits: None,
            files: None,
            pages: Pages::default(),
            source: None,
            loaded: None,
            items: vec![],
            selection: 0,
            query: String::new(),
            messages: vec![],
            prompts: vec![],
            providers: vec![],
            folders: vec![],
            edit: None,
            queued: None,
            prior: None,
            offset: 0,
        }
    }
    pub(super) fn queued(edit: super::outbox::Edit) -> Self {
        let mut menu = Self::new("Edit queued message");
        menu.query.clone_from(&edit.prompt);
        menu.queued = Some(edit);
        menu
    }

    fn commands() -> Self {
        let mut menu = Self::new("Commands");
        menu.items = [
            ("New agent pane", Action::New(false)),
            ("Delegate to a provider", Action::New(true)),
            ("Open a conversation", Action::Threads),
            ("Edit a message", Action::Messages),
            ("Conversation branches", Action::Branches(0)),
            ("File history", Action::Files),
            ("Attach file", Action::Attach),
            ("Reuse a saved prompt", Action::Prompts),
            ("Zoom or restore", Action::Zoom),
            ("Reload workspace", Action::Reload),
            ("Provider limits", Action::Limits),
            ("Choose working folder", Action::Folders),
        ]
        .into_iter()
        .map(|(label, action)| Item::new(label, action))
        .collect();
        menu
    }

    fn results(&self) -> impl Iterator<Item = &Item> {
        let needle = if self.source.is_some() {
            String::new()
        } else {
            self.query.to_lowercase()
        };
        self.items
            .iter()
            .filter(move |item| item.search.contains(&needle))
    }

    fn selected(&self) -> Result<Action> {
        Ok(self
            .results()
            .nth(self.selection)
            .context("No match")?
            .action)
    }

    pub fn refresh(&mut self, store: &Store) -> Result<()> {
        if self.loaded.as_ref() == Some(&self.query) {
            return Ok(());
        }
        let Some(source) = &self.source else {
            return Ok(());
        };
        self.items.clear();
        self.loaded = None;
        match source {
            Search::History(id, provider) => {
                (self.messages, self.pages.older) =
                    store.search_message_page(*id, &self.query, self.pages.before)?;
                for (index, m) in self.messages.iter().enumerate().rev() {
                    let role = if m.role == "user" { "You" } else { provider };
                    let edited = if m.edited { " · edited" } else { "" };
                    self.items.push(Item::new(
                        &format!("{role}{edited}   {}", clip(&m.body, 256)),
                        Action::Message(index),
                    ));
                }
            }
            Search::Prompts => {
                self.prompts = store.prompts(&self.query)?;
                for (index, p) in self.prompts.iter().enumerate() {
                    self.items
                        .push(Item::new(&clip(p, 256), Action::Prompt(index)));
                }
            }
        }
        self.loaded = Some(self.query.clone());
        Ok(())
    }

    fn reset_search(&mut self) {
        self.pages = Pages::default();
        self.loaded = None;
        self.selection = 0;
    }

    fn turn_page(&mut self, store: &Store, key: KeyCode) -> Result<()> {
        self.refresh(store)?;
        match key {
            KeyCode::PageDown => {
                let Some(id) = self.pages.older else {
                    return Ok(());
                };
                if self.pages.newer.len() >= 256 {
                    self.pages.newer.pop_front();
                }
                self.pages.newer.push_back(self.pages.before);
                self.pages.before = Some(id);
            }
            KeyCode::PageUp => self.pages.before = self.pages.newer.pop_back().flatten(),
            KeyCode::Home => self.pages = Pages::default(),
            _ => return Ok(()),
        }
        self.selection = 0;
        self.loaded = None;
        self.refresh(store)
    }

    pub fn wait(&self) -> Option<std::time::Duration> {
        self.limits
            .as_ref()
            .map(|view| view.wait().max(std::time::Duration::from_millis(250)))
    }

    pub fn paste(&mut self, text: &str) -> Result<()> {
        if self.limits.is_some() || self.files.is_some() {
            return Ok(());
        }
        ensure!(self.prior.is_none(), "Return to the edit before pasting");
        let max = match &self.edit {
            Some(message) if message.role == "assistant" => omarchycode::MAX_REPLY_BYTES,
            None if self.queued.is_some() => omarchycode::MAX_PROMPT_BYTES,
            Some(_) => omarchycode::MAX_PROMPT_BYTES,
            None => 512,
        };
        ensure!(
            self.query.len().saturating_add(text.len()) <= max,
            "Input is too long"
        );
        self.query.push_str(text);
        self.reset_search();
        Ok(())
    }

    pub fn hint(&self) -> &'static str {
        if self.queued.is_some() {
            return " Enter save and keep paused   Ctrl+U clear   Esc cancel";
        }
        if self.attaching {
            return " Enter attach   Ctrl+U clear path   Esc cancel";
        }
        if let Some(files) = &self.files {
            return files.hint();
        }
        if self.threads {
            " Type to filter   Enter open   Ctrl+R copy reference   Ctrl+L copy link   Esc close"
        } else if self.limits.is_some() {
            " Up/Down scroll   PgUp/PgDn page   R refresh   Esc close"
        } else if !self.providers.is_empty() {
            " Ctrl+L full limits   Up/Down select   Enter run   Esc close"
        } else if self.prior.is_some() {
            " Left older   Right newer   Up/Down scroll   Esc back to edit"
        } else if self.edit.as_ref().is_some_and(|m| m.edited) {
            " Ctrl+B branch   Ctrl+S retry   Ctrl+R history   Enter save   Ctrl+U clear   Esc cancel"
        } else if self.edit.is_some() {
            " Ctrl+B branch   Ctrl+S retry   Enter save   Ctrl+U clear   Esc cancel"
        } else if matches!(self.source, Some(Search::History(..))) {
            if self.pages.older.is_some() || self.pages.before.is_some() {
                " PgDn older   PgUp newer   Home latest   Enter edit   Ctrl+U undo   Esc cancel"
            } else {
                " Type to filter   Up/Down select   Enter edit   Ctrl+U undo   Ctrl+Y redo   Esc cancel"
            }
        } else {
            " Type to filter   Up/Down select   Enter run   Esc close"
        }
    }

    fn history_key(&mut self, store: &Store, key: KeyCode) -> Result<()> {
        let message = self.edit.as_ref().context("Select a message")?;
        let depth = match (&self.prior, key) {
            (None, KeyCode::Char('r')) => 1,
            (Some(previous), KeyCode::Left) if previous.depth < previous.total => {
                previous.depth.saturating_add(1)
            }
            (Some(previous), KeyCode::Right) if previous.depth > 1 => {
                previous.depth.saturating_sub(1)
            }
            (_, KeyCode::Esc) => {
                self.prior = None;
                return Ok(());
            }
            (_, KeyCode::Down) => {
                self.offset = self.offset.saturating_add(1);
                return Ok(());
            }
            (_, KeyCode::Up) => {
                self.offset = self.offset.saturating_sub(1);
                return Ok(());
            }
            _ => return Ok(()),
        };
        self.prior = Some(store.revision(message.id, message.version, depth)?);
        self.offset = 0;
        Ok(())
    }

    fn show_prior(&mut self, out: &mut impl Write, x: u16, width: u16, count: usize) -> Result<()> {
        let prior = self.prior.as_ref().context("Missing revision")?;
        let number = prior.total.saturating_sub(prior.depth).saturating_add(1);
        let heading = format!("Version {number} of {} in history", prior.total);
        let mut lines = super::wrapped(prior.body.chars(), width)
            .skip(self.offset)
            .peekable();
        if lines.peek().is_none() {
            self.offset = self.offset.saturating_sub(1);
            lines = super::wrapped(prior.body.chars(), width)
                .skip(self.offset)
                .peekable();
        }
        queue!(out, Print(clip(&heading, width)))?;
        for (index, line) in lines.take(count).enumerate() {
            let y = 2u16.saturating_add(u16::try_from(index)?);
            queue!(out, cursor::MoveTo(x, y), Print(line))?;
        }
        Ok(())
    }

    pub fn draw(
        &mut self,
        out: &mut impl Write,
        size: (u16, u16),
        colors: Palette,
        store: &Store,
    ) -> Result<()> {
        let (w, h) = size;
        let width = w.saturating_sub(4).min(96);
        debug_assert!(width >= 6 && h >= 5);
        let x = w.saturating_sub(width) / 2;
        let count = usize::from(h.saturating_sub(4));
        queue!(
            out,
            SetBackgroundColor(rgb(colors.background)),
            Clear(ClearType::All),
            cursor::MoveTo(x, 0),
            SetForegroundColor(rgb(colors.accent)),
            Print(clip(&self.title, width)),
            cursor::MoveTo(x, 1),
            SetForegroundColor(rgb(colors.text))
        )?;
        if let Some(files) = &mut self.files {
            return files.draw(out, size, colors);
        }
        if let Some(limits) = &mut self.limits {
            return limits.draw(out, size, colors, store);
        }
        if self.prior.is_some() {
            self.show_prior(out, x, width, count)?;
        } else if self.edit.is_some() || self.queued.is_some() {
            let lines = wrap("", &self.query, width.saturating_sub(1));
            let start = lines.len().saturating_sub(count);
            for (index, line) in lines.iter().skip(start).enumerate() {
                let y = 2u16.saturating_add(u16::try_from(index)?);
                queue!(out, cursor::MoveTo(x, y), Print(line))?;
            }
            queue!(out, Print("▏"))?;
        }
        queue!(out, SetForegroundColor(rgb(colors.muted)))?;
        Ok(())
    }
}

impl Desk {
    fn command_menu(&self, pane: &super::Pane) -> Result<Picker> {
        let mut menu = Picker::commands();
        let owned = pane.started.as_ref();
        if (owned.is_some() || pane.history.last_prompt.is_some())
            && let Some((point, text)) = self.store.rewind_preview(pane.id)?
            && (owned == Some(&point.turn)
                || (pane.cancel.is_none() && pane.history.last_prompt == Some(point.prompt)))
        {
            let verb = if pane.cancel.is_some() {
                "Stop and rewind"
            } else {
                "Rewind last turn"
            };
            menu.items.push(Item::new(
                &format!("{verb}   {}", clip(&text, 64)),
                Action::Rewind,
            ));
            menu.rewind = Some(point);
        }
        Ok(menu)
    }

    fn rewind(&mut self, menu: &Picker, thread: i64) -> Result<()> {
        let target = menu
            .rewind
            .as_ref()
            .context("Reopen Commands to review the latest turn")?;
        ensure!(target.thread == thread, "The active conversation changed");
        ensure!(
            self.panes.len() < super::grid::MAX_PANES,
            "Close a pane to rewind"
        );
        let may_stop = self
            .panes
            .get(self.active)
            .is_some_and(|p| p.started.as_ref() == Some(&target.turn));
        let next = self.store.rewind_checked(target, may_stop)?;
        self.open_conversation(next.id)?;
        self.notice = " Rewound. Original chat and file changes kept. Nothing sent.".into();
        Ok(())
    }

    pub fn open_picker(&mut self, key: char) -> Result<()> {
        if let Some(pane) = self.panes.get_mut(self.active) {
            pane.hold = None;
            pane.outbox.pause();
        }
        let pane = self.panes.get(self.active).context("Select a pane")?;
        if key == 'l' {
            let mut menu = Picker::new("Provider limits");
            menu.limits = Some(limits::Limits::default());
            self.picker = Some(menu);
            return Ok(());
        }
        let mut menu = match key {
            'a' => Picker::new("Attach file from working folder or absolute path"),
            'e' => Picker::new("Edit message"),
            'p' => Picker::new("Saved prompts"),
            't' => Picker::new("Conversations"),
            _ => self.command_menu(pane)?,
        };
        match key {
            'a' => menu.attaching = true,
            'e' => {
                ensure!(pane.cancel.is_none(), "Stop the agent before editing");
                menu.source = Some(Search::History(pane.id, pane.provider.clone()));
            }
            'p' => menu.source = Some(Search::Prompts),
            't' => {
                menu.threads = true;
                for t in self.store.snapshot()?.threads {
                    let pull = t.pull.as_deref().map(threads::pull);
                    let label = format!("{}  /  {}   {}", t.provider, t.id, t.title);
                    menu.items.push(Item::new(
                        &(label + &pull.unwrap_or_default()),
                        Action::Open(t.id),
                    ));
                }
            }
            _ => (),
        }
        self.picker = Some(menu);
        Ok(())
    }

    fn choose_provider(&mut self, delegate: bool) -> Result<()> {
        ensure!(
            self.panes.len() < super::grid::MAX_PANES,
            "Four panes open. Close one first"
        );
        let mut menu = Picker::new(if delegate { "Delegate to" } else { "New pane" });
        for (i, provider) in self.store.providers()?.into_iter().enumerate() {
            let usage = provider.usage.as_deref().unwrap_or(&provider.usage_status);
            let reset = provider.reset.as_deref().unwrap_or("");
            let label = format!("{}   {usage}   {reset}", provider.name);
            menu.items
                .push(Item::new(&label, Action::Provider(i, delegate)));
            menu.providers.push(provider.name);
        }
        self.picker = Some(menu);
        Ok(())
    }

    pub fn picker_key(&mut self, key: KeyEvent) -> Result<()> {
        if let Some(files) = self.picker.as_mut().and_then(|p| p.files.as_mut()) {
            if files.key(&self.store, key)? {
                self.picker = None;
            }
            return Ok(());
        }
        if let Some(sheet) = self.picker.as_mut().and_then(|p| p.limits.as_mut()) {
            match key.code {
                KeyCode::Esc | KeyCode::Char('l') => self.picker = None,
                KeyCode::Char('q') if key.modifiers.contains(KeyModifiers::CONTROL) => self.stop(),
                _ => sheet.key(key.code),
            }
            return Ok(());
        }
        if key.code == KeyCode::Char('l')
            && key.modifiers.contains(KeyModifiers::CONTROL)
            && self
                .picker
                .as_ref()
                .is_some_and(|p| !p.providers.is_empty())
        {
            return self.open_picker('l');
        }
        self.menu_key(key)
    }

    fn menu_key(&mut self, key: KeyEvent) -> Result<()> {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        if ctrl
            && let KeyCode::Char(copy @ ('r' | 'l')) = key.code
            && self.picker.as_ref().is_some_and(|p| p.threads)
        {
            return self.copy_thread(copy == 'l');
        }
        if let Some(menu) = &mut self.picker
            && (menu.prior.is_some()
                || ctrl && key.code == KeyCode::Char('r') && menu.edit.is_some())
        {
            return menu.history_key(&self.store, key.code);
        }
        if ctrl && let KeyCode::Char(action @ ('b' | 's' | 'y')) = key.code {
            return self.edit_action(action);
        }
        let paging = matches!(
            key.code,
            KeyCode::PageUp | KeyCode::PageDown | KeyCode::Home
        );
        if let Some(menu) = &mut self.picker
            && matches!(menu.source, Some(Search::History(..)))
            && paging
        {
            return menu.turn_page(&self.store, key.code);
        }
        if matches!(
            key.code,
            KeyCode::Down | KeyCode::Up | KeyCode::Enter | KeyCode::Char('u')
        ) && let Some(menu) = &mut self.picker
        {
            menu.refresh(&self.store)?;
        }
        self.menu_input(key.code, ctrl)
    }

    fn menu_input(&mut self, code: KeyCode, ctrl: bool) -> Result<()> {
        let mut menu = self.picker.take().context("Closed menu")?;
        let result = match code {
            KeyCode::Esc => return Ok(()),
            KeyCode::Enter => self.confirm(&mut menu, false),
            KeyCode::Char('u')
                if ctrl
                    && menu.edit.is_none()
                    && matches!(menu.source, Some(Search::History(..))) =>
            {
                self.confirm(&mut menu, true)
            }
            _ => {
                let result = match code {
                    KeyCode::Up => {
                        menu.selection = menu.selection.saturating_sub(1);
                        Ok(())
                    }
                    KeyCode::Down => {
                        let max = menu.results().count().saturating_sub(1);
                        menu.selection = menu.selection.saturating_add(1).min(max);
                        Ok(())
                    }
                    KeyCode::Backspace => {
                        menu.query.pop();
                        menu.reset_search();
                        Ok(())
                    }
                    KeyCode::Char('u') if ctrl => {
                        menu.query.clear();
                        menu.reset_search();
                        Ok(())
                    }
                    KeyCode::Char(c) if !ctrl => menu.paste(&c.to_string()),
                    _ => Ok(()),
                };
                self.picker = Some(menu);
                return result;
            }
        };
        if result.is_err() {
            self.picker = Some(menu);
        }
        result
    }

    fn edit_action(&mut self, key: char) -> Result<()> {
        let menu = self.picker.as_mut().context("Closed menu")?;
        if key == 'y' && menu.edit.is_none() {
            menu.refresh(&self.store)?;
            let Action::Message(index) = menu.selected()? else {
                return Ok(());
            };
            let m = menu.messages.get(index).context("Missing message")?;
            self.store.redo(m.id, Some(m.version))?;
            self.picker = None;
            return self.reload();
        }
        let Some(m) = &menu.edit else { return Ok(()) };
        if key == 'y' {
            return Ok(());
        }
        ensure!(
            self.panes.len() < super::grid::MAX_PANES,
            "Close a pane to open a branch"
        );
        let start = self
            .store
            .branch(m.id, Some(m.version), Some(&menu.query), key == 's')?;
        self.picker = None;
        self.open_conversation(start.thread)?;
        if let Some(prompt) = start.prompt {
            let p = self
                .panes
                .get_mut(self.active)
                .context("Missing branch pane")?;
            p.draft = prompt;
            p.files = start.files;
            self.submit_draft()?;
        }
        Ok(())
    }

    fn tree(&mut self, thread: i64, after: i64) -> Result<()> {
        let mut menu = Picker::new("Conversation branches");
        let rows = self.store.branches(thread, after)?;
        for b in &rows {
            let source = b.origin.map_or_else(
                || "original".into(),
                |id| format!("{} from #{id}", b.action),
            );
            menu.items.push(Item::new(
                &format!("#{}   {source}   {}", b.thread, b.title),
                Action::Open(b.thread),
            ));
        }
        if rows.len() == 100
            && let Some(last) = rows.last()
        {
            menu.items
                .push(Item::new("More branches", Action::Branches(last.thread)));
        }
        if after != 0 {
            menu.items
                .push(Item::new("First page", Action::Branches(0)));
        }
        self.picker = Some(menu);
        Ok(())
    }

    fn choose_folder(&mut self) -> Result<()> {
        let pane = self.panes.get(self.active).context("Select a pane")?;
        ensure!(
            pane.cancel.is_none() && pane.outbox.is_empty(),
            "Finish or withdraw queued work before switching folders"
        );
        let mut menu = Picker::new("Working folder");
        let selected = self.store.thread_by_id(pane.id)?.folder;
        menu.folders = self
            .store
            .snapshot()?
            .projects
            .into_iter()
            .find(|p| p.id == pane.project)
            .context("Missing project")?
            .roots;
        menu.items
            .push(Item::new("All project folders", Action::Folder(None)));
        for (index, path) in menu.folders.iter().enumerate() {
            if Some(path) == selected.as_ref() {
                menu.selection = menu.items.len();
            }
            menu.items
                .push(Item::new(path, Action::Folder(Some(index))));
        }
        self.picker = Some(menu);
        Ok(())
    }
    fn open_conversation(&mut self, id: i64) -> Result<()> {
        if let Some(index) = self.panes.iter().position(|p| p.id == id) {
            self.active = index;
        } else {
            ensure!(
                self.panes.len() < super::grid::MAX_PANES,
                "Close a pane first"
            );
            self.attach(id)?;
            self.zoom = false;
            self.persist()?;
        }
        Ok(())
    }
    fn apply_folder(&mut self, thread: i64, menu: &Picker, index: Option<usize>) -> Result<()> {
        let path = index
            .map(|i| menu.folders.get(i).context("Missing folder"))
            .transpose()?;
        self.store.set_folder(thread, path.map(String::as_str))?;
        self.notice = path
            .cloned()
            .unwrap_or_else(|| "All project folders".into());
        Ok(())
    }

    fn confirm(&mut self, menu: &mut Picker, undo: bool) -> Result<()> {
        if let Some(edit) = &menu.queued {
            return self.save_followup(edit, &menu.query);
        }
        if menu.attaching {
            return self.attach_path(&menu.query);
        }
        if let Some(m) = &menu.edit {
            self.store
                .revise_if_unchanged(m.id, m.version, Some(&menu.query))?;
            return self.reload();
        }
        let action = menu.selected()?;
        ensure!(
            !undo || matches!(action, Action::Message(_)),
            "Select a message to undo"
        );
        let pane = self.panes.get_mut(self.active).context("Missing pane")?;
        let thread = pane.id;
        match action {
            Action::Prompt(i) => {
                let text = menu.prompts.get(i).context("Missing prompt")?;
                ensure!(
                    text.len().saturating_add(pane.draft.len()) <= omarchycode::MAX_PROMPT_BYTES,
                    "Prompt is too long"
                );
                pane.draft.push_str(text);
                self.draft_save.edited();
            }
            Action::Message(i) => {
                let m = menu.messages.get(i).context("Missing message")?;
                if undo {
                    ensure!(m.edited, "No earlier revision");
                    self.store.revise_if_unchanged(m.id, m.version, None)?;
                    return self.reload();
                }
                let mut edit = Picker::new(&format!("Edit {} message", m.role));
                edit.query.clone_from(&m.body);
                edit.edit = Some(m.clone());
                self.picker = Some(edit);
            }
            Action::Provider(i, delegate) => {
                let provider = menu.providers.get(i).context("Missing provider")?;
                self.new_pane(provider, delegate)?;
            }
            Action::Open(id) => self.open_conversation(id)?,
            Action::Rewind => self.rewind(menu, thread)?,
            Action::New(delegate) => self.choose_provider(delegate)?,
            Action::Attach => self.open_picker('a')?,
            Action::Prompts => self.open_picker('p')?,
            Action::Messages => self.open_picker('e')?,
            Action::Branches(after) => self.tree(thread, after)?,
            Action::Files => self.picker = Some(files::open(&self.store, pane.id, pane.project)?),
            Action::Threads => self.open_picker('t')?,
            Action::Folders => self.choose_folder()?,
            Action::Folder(index) => self.apply_folder(thread, menu, index)?,
            Action::Zoom => self.zoom = !self.zoom,
            Action::Reload => self.reload()?,
            Action::Limits => self.open_picker('l')?,
        }
        Ok(())
    }
}
