//! The rows of each box. What takes long to find is read beside the loop, and
//! the box says so until it is there.
use super::{App, clock, desk, desk::short};
use crate::{
    act::{Act, Over},
    model::Card,
    over::{self, Row, Sheet},
};
use anyhow::{Context, Result, ensure};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use omarchycode::Store;
use std::path::Path;

/// Threads and files one box offers.
const MOST: usize = 2_000;

/// The name a thread has in a list.
fn thread_row(card: &Card, beside: bool) -> Row {
    let thread = card.id;
    let place = [Some(card.project.as_str()), card.computer.as_deref()];
    let place: Vec<&str> = place
        .into_iter()
        .flatten()
        .filter(|w| !w.is_empty())
        .collect();
    let mut detail = place.join(" · ");
    if let Some(pull) = &card.pull {
        let both = format!("{detail}  {pull}");
        both.trim().clone_into(&mut detail);
    }
    Row::new(&card.title, Act::Open { thread, beside })
        .detail(detail)
        .hint(&card.time)
        .group("Threads")
}

impl App {
    pub fn open_sheet(&mut self, over: Over) -> Result<()> {
        // Only what was clicked says where a box opens.
        let from = self.view.mouse.at.take();
        self.view.settle();
        let sheet = match over {
            Over::Palette => {
                let id = self.active_id()?;
                let found = self.store.rewind_preview(id).ok().flatten();
                self.point = found.map(|(point, _)| point);
                self.palette()
            }
            Over::Models => return self.list_models(),
            Over::Efforts => self.efforts()?,
            Over::Access => over::access(self.active()?.0.reach),
            Over::Computers => Sheet::new(over, self.computers()),
            Over::Projects => Sheet::new(over, self.projects()),
            Over::Files | Over::Skills | Over::Commands => return self.look_up(over),
            Over::Menu { thread, message } => self.menu(thread, message).from(from),
            Over::Snooze { thread } => over::snooze(thread, clock::unix(), self.board.offset),
            Over::Rename { thread } => over::rename(thread, &self.title(thread)?),
            Over::Queue => {
                self.refresh_tails();
                let (_, pane) = self.active()?;
                ensure!(!pane.queue.is_empty(), "No messages wait");
                over::queue(&pane.queue, &pane.doubts)
            }
            Over::Messages => self.list_messages()?,
            Over::Prompts => self.list_prompts()?,
            Over::Branches { after } => Sheet::new(over, self.branches(after)?),
            Over::Folders => Sheet::new(over, self.folders()?),
            Over::Versions => return self.list_versions(),
            Over::Agents { delegate } => Sheet::new(over, self.agents(delegate)?),
            Over::Settings => Sheet::new(over, self.settings()?),
            Over::Attach => Sheet::new(over, Vec::new()),
            // The screen opens this one by itself.
            Over::Keys => return Ok(()),
        };
        self.view.sheet = Some(sheet);
        Ok(())
    }

    fn title(&self, thread: i64) -> Result<String> {
        Ok(self.store.thread_by_id(thread)?.title)
    }

    /// Threads first, then everything that can be done.
    fn palette(&self) -> Sheet {
        let active = self.view.screen.panes.get(self.view.screen.active);
        let key = active.map_or_else(Default::default, |p| p.key);
        let mut rows = over::commands(active.map(|p| p.thread), key);
        for row in &mut rows {
            "Commands".clone_into(&mut row.group);
        }
        let listed = self.board.cards.iter();
        let own = self.board.threads.iter();
        let hidden = own.filter(|c| !self.board.cards.iter().any(|l| l.id == c.id));
        let threads = listed.chain(hidden).filter(|c| !c.title.is_empty());
        let mut all: Vec<Row> = threads
            .take(MOST.saturating_add(1))
            .map(|c| thread_row(c, false))
            .collect();
        let more = all.len() > MOST;
        all.truncate(MOST);
        all.extend(rows);
        let mut sheet = Sheet::new(Over::Palette, all);
        sheet.more = more;
        sheet.busy = !self.board.read;
        sheet
    }

    /// The list was not there yet when the box opened.
    pub fn fill_palette(&mut self) {
        let open = self.view.sheet.as_ref();
        if open.is_none_or(|s| s.kind != Over::Palette || !s.busy) {
            return;
        }
        let new = self.palette();
        if let Some(sheet) = &mut self.view.sheet {
            (sheet.busy, sheet.more) = (new.busy, new.more);
            sheet.fill(new.rows);
        }
    }

    fn computers(&self) -> Vec<Row> {
        let here = &self.view.screen.rail.computer;
        let mut rows = vec![Row::new(here, Act::Computer(None)).detail("This computer")];
        let far = self.board.computers.iter();
        rows.extend(far.map(|(id, name)| Row::new(name, Act::Computer(Some(id.clone())))));
        rows
    }

    fn projects(&self) -> Vec<Row> {
        let current = self.slots.get(self.view.screen.active);
        let current = current.map(|s| s.thread.project);
        let loose = |id: i64| self.board.loose.contains(&id);
        let all = self.board.projects.iter().filter(|p| !loose(p.id));
        let mut rows: Vec<Row> = all
            .map(|p| {
                let act = Act::New {
                    project: Some(p.id),
                };
                let folder = p.roots.first().cloned().unwrap_or_default();
                Row::new(&p.name, act)
                    .detail(folder)
                    .on(Some(p.id) == current)
            })
            .collect();
        if let Some(chat) = self.board.projects.iter().find(|p| loose(p.id)) {
            let act = Act::New {
                project: Some(chat.id),
            };
            rows.push(Row::new("No project", act).detail("Only a conversation"));
        }
        rows
    }

    fn agents(&self, delegate: bool) -> Result<Vec<Row>> {
        let all = self.store.providers()?.into_iter().map(|p| {
            let act = Act::Start {
                provider: p.name.clone(),
                delegate,
            };
            let usage = p.usage.unwrap_or(p.usage_status);
            let detail = [Some(usage), p.reset];
            let detail: Vec<String> = detail.into_iter().flatten().collect();
            Row::new(p.name, act).detail(detail.join("  "))
        });
        Ok(all.collect())
    }

    fn settings(&self) -> Result<Vec<Row>> {
        let now = self.store.settings()?.theme;
        let themes = [
            ("system", "Omarchy", "The colors of the desktop"),
            ("dark", "Dark", ""),
            ("black", "Black", ""),
            ("light", "Light", ""),
        ];
        let rows = themes.map(|(id, name, about)| {
            let on = id == now || (id == "system" && now == "vetro");
            let row = Row::new(name, Act::Theme(id.to_owned())).detail(about);
            row.group("Colors").on(on)
        });
        Ok(rows.into())
    }

    fn folders(&mut self) -> Result<Vec<Row>> {
        let store = self.store.clone();
        let (slot, _) = self.active()?;
        ensure!(slot.origin.is_none(), "Its folders are on another computer");
        ensure!(
            slot.live.is_none() && slot.outbox.is_empty(),
            "Finish or withdraw queued work before switching folders"
        );
        let projects = store.snapshot()?.projects;
        let mut projects = projects.into_iter();
        let project = projects.find(|p| p.id == slot.thread.project);
        let roots = project.context("Missing project")?.roots;
        let now = slot.thread.folder.as_ref();
        let all = Row::new("All project folders", Act::Folder(None)).on(now.is_none());
        let each = roots
            .iter()
            .map(|root| Row::new(root, Act::Folder(Some(root.clone()))).on(now == Some(root)));
        Ok(std::iter::once(all).chain(each).collect())
    }

    fn branches(&self, after: i64) -> Result<Vec<Row>> {
        let open = self.active_id()?;
        let found = self.store.branches(open, after)?;
        let mut rows: Vec<Row> = found
            .iter()
            .map(|b| {
                let act = Act::Open {
                    thread: b.thread,
                    beside: false,
                };
                let detail = b.origin.map_or_else(
                    || "The original".to_owned(),
                    |id| format!("{} from {id}", b.action),
                );
                let row = Row::new(&b.title, act).detail(detail);
                row.hint(b.thread.to_string()).on(b.thread == open)
            })
            .collect();
        if found.len() >= 100
            && let Some(last) = found.last()
        {
            let after = last.thread;
            rows.push(Row::new(
                "More branches",
                Act::Over(Over::Branches { after }),
            ));
        }
        Ok(rows)
    }

    /// Keys of a box that mean something to its rows.
    pub fn sheet_key(&mut self, key: KeyEvent) -> Result<bool> {
        let Some(sheet) = &self.view.sheet else {
            return Ok(false);
        };
        self.early = key.code == KeyCode::Enter && sheet.busy && sheet.chosen().is_none();
        if !key.modifiers.contains(KeyModifiers::ALT) {
            return Ok(false);
        }
        let chosen = sheet.chosen().map(|row| row.act.clone());
        let act = match (&sheet.kind, chosen, key.code) {
            (Over::Messages, Some(Act::Revise(id)), KeyCode::Char('u')) => Act::Undo(id),
            (Over::Messages, Some(Act::Revise(id)), KeyCode::Char('y')) => Act::Redo(id),
            (_, Some(Act::Open { thread, .. }), KeyCode::Char('x')) => {
                Act::Reference { thread, link: true }
            }
            (_, Some(Act::Open { thread, .. }), KeyCode::Enter) => Act::Open {
                thread,
                beside: true,
            },
            _ => return Ok(false),
        };
        self.act(act)?;
        Ok(true)
    }

    fn menu(&self, thread: i64, message: Option<i64>) -> Sheet {
        let mut cards = self.board.cards.iter().chain(&self.board.threads);
        let card = cards.find(|c| c.id == thread).cloned();
        let card = card.unwrap_or_else(|| Card {
            id: thread,
            ..Card::default()
        });
        let found = message.and_then(|id| self.words(thread, id));
        let Some((id, words, own)) = found else {
            let mut sheet = over::menu(&card, None);
            if thread > 0 {
                let mut rows = std::mem::take(&mut sheet.rows);
                let copy = |link| Act::Reference { thread, link };
                rows.push(Row::new("Copy link", copy(true)));
                rows.push(Row::new("Copy reference", copy(false)));
                sheet.fill(rows);
            }
            return sheet;
        };
        let mut sheet = over::menu(&card, Some((id, &words, own)));
        let mut rows = std::mem::take(&mut sheet.rows);
        rows.push(Row::new("Edit", Act::Revise(id)));
        if let Ok(message) = self.message(thread, id) {
            if message.edited {
                rows.push(Row::new("Undo the edit", Act::Undo(id)));
            }
            if message.can_redo {
                rows.push(Row::new("Redo the edit", Act::Redo(id)));
            }
        }
        sheet.fill(rows);
        sheet
    }

    /// A message that is on the screen, and whether the person wrote it.
    fn words(&self, thread: i64, message: i64) -> Option<(i64, String, bool)> {
        use crate::model::Entry::{Reply, Said};
        let pane = self.view.screen.panes.iter().find(|p| p.thread == thread)?;
        pane.entries.iter().find_map(|entry| match entry {
            Said { id, body, .. } if *id == message => Some((*id, body.clone(), true)),
            Reply { id, body } if *id == message => Some((*id, body.clone(), false)),
            _ => None,
        })
    }

    /// Files, skills and commands, which are read beside the loop.
    fn look_up(&mut self, over: Over) -> Result<()> {
        let (slot, _) = self.active()?;
        let thread = slot.thread.clone();
        let away = slot.origin.is_some();
        let mut sheet = Sheet::new(over.clone(), Vec::new());
        sheet.busy = !away;
        self.view.sheet = Some(sheet);
        if away {
            // Its folder is on the other computer.
            return Ok(());
        }
        self.errand(move |store| {
            let rows = desk::root(store, &thread)
                .context("Choose a working folder first")
                .and_then(|root| found(store, &over, &thread.provider, Path::new(&root)));
            Box::new(move |app| {
                let sheet = app.view.sheet.as_mut().filter(|s| s.kind == over);
                let Some(sheet) = sheet else { return Ok(()) };
                sheet.busy = false;
                sheet.more = rows.as_ref().is_ok_and(|r| r.len() >= MOST);
                sheet.fill(rows?);
                Ok(())
            })
        });
        Ok(())
    }
}

fn found(store: &Store, over: &Over, provider: &str, root: &Path) -> Result<Vec<Row>> {
    if *over == Over::Files {
        let files = omarchycode::folder_files(root)?.into_iter().take(MOST);
        return Ok(files
            .map(|path| {
                let (folder, name) = path.rsplit_once('/').unwrap_or(("", &path));
                Row::new(name, Act::Put(format!("@{path} "))).detail(folder)
            })
            .collect());
    }
    let profiles = store.profiles()?;
    let mut profiles = profiles.iter();
    let profile = profiles.find(|p| p.name == provider);
    let found = profile.context("This account is gone")?.abilities(root);
    if *over == Over::Skills {
        let skills = found.skills.into_iter();
        return Ok(skills
            .map(|s| Row::new(&s.name, Act::Put(format!("${} ", s.name))).detail(short(&s.detail)))
            .collect());
    }
    let own = [
        ("brain", "What BooCode knows about this project"),
        ("github", "Issues and pull requests of this project"),
    ];
    let own = own.map(|(name, about)| (name.to_owned(), about.to_owned()));
    let commands = found.commands.into_iter().map(|c| (c.name, c.detail));
    Ok(own
        .into_iter()
        .chain(commands)
        .map(|(name, about)| {
            let name = name.trim_start_matches('/');
            Row::new(name, Act::Put(format!("/{name} "))).detail(short(&about))
        })
        .collect())
}
