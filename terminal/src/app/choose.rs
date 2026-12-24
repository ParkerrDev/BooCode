//! Which model a thread runs on, how hard it thinks, and how far it may go.
use super::{App, desk, far};
use crate::{
    act::{Act, Over},
    over::{Row, Sheet},
};
use anyhow::{Context, Result, bail, ensure};
use omarchycode::{
    Reach, Store, Target,
    choices::{self, Choice},
};
use omarchycode_remote::Model;

/// Accounts and models of each that are looked at.
const ACCOUNTS: usize = 32;
const MODELS: usize = 256;

/// What is known of each account's models. The list is kept once it is read.
#[derive(Default)]
pub struct State {
    all: Vec<Offered>,
}

#[derive(Clone, Debug)]
pub struct Offered {
    choice: Choice,
    favorite: bool,
}

/// The models of this computer's accounts, without the ones that are hidden.
fn read(store: &Store) -> Result<Vec<Offered>> {
    let profiles = store.profiles()?;
    omarchycode::manifest::load(store.directory());
    let mut lists = choices::read(&profiles);
    let slow = profiles.iter().take(ACCOUNTS).filter(|p| {
        !lists.contains_key(&p.name) && matches!(p.command.as_str(), "agy" | "grok" | "opencode")
    });
    // These programs list their models themselves, which takes seconds.
    let asked: Vec<_> = slow
        .cloned()
        .map(|profile| {
            let work = move || (profile.name.clone(), choices::discover(&profile));
            std::thread::spawn(work)
        })
        .collect();
    for thread in asked {
        if let Ok((name, Ok(list))) = thread.join() {
            lists.insert(name, list);
        }
    }
    let prefs = store.interface()?.value.models;
    let mut all = Vec::new();
    for profile in profiles.iter().take(ACCOUNTS) {
        let list = lists.remove(&profile.name).unwrap_or_default();
        for choice in list.into_iter().take(MODELS) {
            let key = choice.key();
            let favorite = prefs.favorites.contains(&key);
            if !prefs.hidden.contains(&key) && (!choice.legacy || favorite) {
                all.push(Offered { choice, favorite });
            }
        }
    }
    Ok(all)
}

/// The same from a list that another computer sent.
fn there(models: Vec<Model>) -> Vec<Offered> {
    let each = models.into_iter().map(|m| Offered {
        favorite: m.favorite,
        choice: Choice {
            provider: m.provider,
            id: m.id,
            name: m.name,
            levels: m.levels,
            default: m.level,
            ..Choice::default()
        },
    });
    each.collect()
}

impl App {
    pub fn list_models(&mut self) -> Result<()> {
        let (slot, _) = self.active()?;
        ensure!(
            slot.live.is_none(),
            "Stop the agent before changing its model"
        );
        let (id, away) = (slot.id(), slot.origin.is_some());
        let mut sheet = Sheet::new(Over::Models, Vec::new());
        sheet.busy = true;
        self.view.sheet = Some(sheet);
        if away {
            // Only while they are read, so nothing is offered that is not there.
            self.choose.all.clear();
        }
        self.fill_models()?;
        self.errand(move |store| {
            let found = if away {
                far::reach(store, id)
                    .and_then(|(far, _)| far.models())
                    .map(there)
            } else {
                read(store)
            };
            Box::new(move |app| {
                let open = app.active_id().is_ok_and(|open| open == id);
                let Some(sheet) = app.view.sheet.as_mut().filter(|s| s.kind == Over::Models) else {
                    return Ok(());
                };
                sheet.busy = false;
                if open {
                    app.choose.all = found?;
                    app.fill_models()?;
                }
                Ok(())
            })
        });
        Ok(())
    }

    fn fill_models(&mut self) -> Result<()> {
        let (slot, _) = self.active()?;
        let provider = slot.thread.provider.clone();
        let model = slot.thread.model.clone();
        // An account that starts new gets all of its models. A favorite stands
        // among the first.
        let row = |o: &Offered| {
            let (name, _) = o.choice.display();
            let on =
                o.choice.provider == provider && model.as_ref().is_some_and(|m| o.choice.covers(m));
            let act = Act::Model {
                provider: o.choice.provider.clone(),
                model: Some(o.choice.id.clone()),
            };
            let row = Row::new(name, act).group(&o.choice.provider).on(on);
            if o.favorite { row.hint("★") } else { row }
        };
        let mut own: Vec<&Offered> = self.choose.all.iter().collect();
        // The account in use comes first, its favorites before the others.
        own.sort_by_key(|o| {
            (
                o.choice.provider != provider,
                o.choice.provider.clone(),
                !o.favorite,
            )
        });
        let rows: Vec<Row> = own.into_iter().map(row).collect();
        let notes = self.left();
        if let Some(sheet) = &mut self.view.sheet {
            let first = sheet.rows.is_empty();
            let on = rows.iter().position(|r| r.on);
            sheet.fill(rows);
            sheet.notes = notes;
            if first && sheet.find.is_empty() {
                sheet.at = on.unwrap_or(0);
            }
        }
        Ok(())
    }

    /// What is left of each account, for its name in the list.
    fn left(&self) -> Vec<(String, String)> {
        let mut notes: Vec<(String, f32)> = Vec::new();
        for meter in &self.board.meters {
            match notes.iter_mut().find(|(name, _)| *name == meter.account) {
                Some((_, used)) => *used = used.max(meter.used),
                None => notes.push((meter.account.clone(), meter.used)),
            }
        }
        let words = |used: f32| format!("{:.0}% left", (1.0 - used).clamp(0.0, 1.0) * 100.0);
        let notes = notes.into_iter();
        notes.map(|(name, used)| (name, words(used))).collect()
    }

    /// The levels the model in use can think at.
    pub fn efforts(&mut self) -> Result<Sheet> {
        let (slot, _) = self.active()?;
        ensure!(
            slot.live.is_none(),
            "Stop the agent before changing its effort"
        );
        let away = slot.origin.is_some();
        let provider = slot.thread.provider.clone();
        let model = slot.thread.model.clone().unwrap_or_default();
        let now = slot.thread.effort.clone();
        if self.choose.all.is_empty() && !away {
            // Without the slow lists this only reads files.
            let profiles = self.store.profiles()?;
            omarchycode::manifest::load(self.store.directory());
            let lists = choices::read(&profiles).into_values().flatten();
            let all = lists.map(|choice| Offered {
                choice,
                favorite: false,
            });
            self.choose.all = all.collect();
        }
        let known = self.known(&provider, &model);
        let known = known.context("Choose a model first, with ctrl+l")?;
        let joined = known
            .options()
            .iter()
            .find(|v| known.variant_id(v) == model);
        let now = now.or_else(|| joined.cloned());
        let levels = known.options().iter().map(|level| {
            let row = Row::new(desk::effort_name(level), Act::Effort(Some(level.clone())));
            let row = row.on(now.as_ref() == Some(level));
            if *level == known.default {
                row.hint("usual")
            } else {
                row
            }
        });
        let rows: Vec<Row> = levels.collect();
        ensure!(!rows.is_empty(), "This model has one level only");
        Ok(Sheet::new(Over::Efforts, rows))
    }

    fn known(&self, provider: &str, model: &str) -> Option<Choice> {
        let mut own = self.choose.all.iter();
        let found = own.find(|o| o.choice.provider == provider && o.choice.covers(model));
        found.map(|o| o.choice.clone())
    }

    pub fn choose_effort(&mut self, level: Option<String>) -> Result<()> {
        let (slot, _) = self.active()?;
        let provider = slot.thread.provider.clone();
        let model = slot.thread.model.clone().unwrap_or_default();
        let known = self
            .known(&provider, &model)
            .context("Choose a model first")?;
        self.run_on(&known, level)
    }

    pub fn choose_model(&mut self, provider: &str, model: Option<String>) -> Result<()> {
        let Some(model) = model else {
            bail!("Choose a model");
        };
        let known = self.known(provider, &model);
        let known = known.unwrap_or_else(|| Choice {
            provider: provider.to_owned(),
            id: model,
            ..Choice::default()
        });
        let level = self.active()?.0.thread.effort.clone();
        // The level stays when the new model has it too.
        let level = level.filter(|l| known.options().contains(l));
        self.run_on(&known, level)
    }

    fn run_on(&mut self, choice: &Choice, level: Option<String>) -> Result<()> {
        let (slot, _) = self.active()?;
        ensure!(
            slot.live.is_none(),
            "Stop the agent before changing its model"
        );
        let id = slot.id();
        let thread = slot.thread.clone();
        if slot.origin.is_some() {
            self.choose_there(id, choice, level);
            return Ok(());
        }
        let (model, level) = choice.selection(level.as_deref());
        let (model, level) = (model.as_deref(), level.as_deref());
        let blank = slot.last_prompt.is_none() && slot.base == 0;
        if thread.provider == choice.provider || blank {
            let target = Target {
                project: thread.project,
                thread: Some(id),
                parent: None,
            };
            self.store
                .configure_model(target, &choice.provider, model, level)?;
            return self.reload();
        }
        ensure!(
            slot.outbox.is_empty(),
            "Send or withdraw the waiting messages first"
        );
        let next = self
            .store
            .handoff(id, &thread.provider, &choice.provider, (model, level))?;
        if next == id {
            return self.reload();
        }
        self.move_draft(next)
    }

    /// The conversation goes on in another thread, and so does the draft.
    pub fn move_draft(&mut self, next: i64) -> Result<()> {
        let (slot, pane) = self.active()?;
        let mut unsent = slot.unsent(pane);
        let queue = std::mem::take(&mut unsent.queue);
        let _taken = crate::write::take(pane);
        slot.files.clear();
        slot.quotes.clear();
        let opened = self.open(next, false);
        let (slot, pane) = self.active()?;
        // Whatever happened, the words go back where the person is.
        if slot.unsent(pane).is_empty() {
            unsent.queue = queue;
            slot.fill(pane, unsent);
        }
        self.edited();
        self.save()?;
        opened
    }

    pub fn choose_access(&mut self, word: &str) -> Result<()> {
        let reach = match word {
            "project" => Reach::Project,
            "computer" => Reach::Computer,
            "sudo" => Reach::Sudo,
            _ => bail!("Unknown access level"),
        };
        let (slot, _) = self.active()?;
        ensure!(slot.origin.is_none(), "Change that on its own computer");
        let id = slot.id();
        self.store.set_thread_reach(id, Some(reach))?;
        self.reload()
    }
}
