//! Extensions, routines and the marketplace, for an agent that was asked to
//! make or add one.
use super::Server;
use crate::{
    Error, Result,
    market::Shop,
    routines::{Job, NewRoutine},
    rpc::invalid,
};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Do {
    #[default]
    List,
    Create,
    On,
    Off,
    Set,
    Remove,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Extensions {
    #[serde(rename = "do", default)]
    act: Do,
    #[serde(default)]
    id: String,
    name: Option<String>,
    key: Option<String>,
    value: Option<Value>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Routines {
    #[serde(rename = "do", default)]
    act: Do,
    id: Option<i64>,
    title: Option<String>,
    when: Option<String>,
    prompt: Option<String>,
    run: Option<String>,
    project: Option<i64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Marketplace {
    shop: Shop,
    #[serde(default)]
    search: String,
    /// The one to look at.
    id: Option<String>,
    #[serde(default)]
    add: bool,
}

impl Server<'_> {
    fn extension_list(&self) -> Result<Value> {
        let all = self.store.extensions()?;
        let rows: Result<Vec<Value>> = all
            .iter()
            .map(|e| {
                Ok(json!({
                    "id": e.id, "name": e.manifest.name, "on": e.active, "folder": e.folder,
                    "problem": e.problem, "settings": e.settings,
                    "failures": self.store.extension_failures(&e.id)?
                }))
            })
            .collect();
        Ok(json!({"extensions": rows?, "home": self.store.extension_home()}))
    }

    pub(super) fn extensions(&self, args: &Extensions) -> Result<Value> {
        if !matches!(args.act, Do::List) {
            self.free()?;
        }
        match args.act {
            Do::List => (),
            Do::Create => {
                let name = args.name.as_deref().unwrap_or(&args.id);
                self.store.new_extension(&args.id, name)?;
            }
            Do::On => self.store.set_extension(&args.id, true)?,
            Do::Off => self.store.set_extension(&args.id, false)?,
            Do::Set => {
                let key = args.key.as_deref().ok_or_else(|| invalid("Give `key`"))?;
                let value = args.value.clone().unwrap_or_default();
                self.store.set_extension_setting(&args.id, key, value)?;
            }
            Do::Remove => self.store.remove_extension(&args.id)?,
        }
        self.extension_list()
    }

    pub(super) fn routines(&self, args: Routines) -> Result<Value> {
        let id = || args.id.ok_or_else(|| invalid("Give the routine's `id`"));
        match args.act {
            Do::List => (),
            Do::On => self.store.set_routine(id()?, true)?,
            Do::Off => self.store.set_routine(id()?, false)?,
            Do::Remove => self.store.remove_routine(id()?)?,
            Do::Set => return Err(invalid("Remove it and create it again")),
            Do::Create => {
                self.free()?;
                let here = self
                    .here
                    .and_then(|thread| self.store.thread_by_id(thread).ok());
                let job = match (args.prompt, args.run) {
                    (Some(text), None) => Job::Prompt(text),
                    (None, Some(text)) => Job::Run(text),
                    _ => return Err(invalid("Give either `prompt` or `run`")),
                };
                self.store.add_routine(&NewRoutine {
                    title: args.title.unwrap_or_default(),
                    when: args.when.unwrap_or_default(),
                    project: args.project.or(here.map(|t| t.project)),
                    job,
                })?;
            }
        }
        Ok(json!(self.store.routines()?))
    }

    pub(super) fn marketplace(&self, args: &Marketplace) -> Result<Value> {
        let all = self.store.market(args.shop, &args.search)?;
        let Some(id) = &args.id else {
            let short = |o: &crate::market::Offer| {
                json!({"id": o.id, "name": o.name, "about": o.about, "by": o.by,
                    "link": o.link, "have": o.have})
            };
            return Ok(all.iter().take(60).map(short).collect());
        };
        let offer = all
            .iter()
            .find(|o| o.id == *id)
            .ok_or_else(|| Error::Invalid(format!("Nothing there is called {id}")))?;
        let ready = self.store.look_at(offer)?;
        if args.add {
            self.free()?;
            self.store.add_offer(&ready)?;
        }
        let files: Vec<&str> = ready.files.iter().map(|f| f.0.as_str()).collect();
        Ok(json!({"offer": offer, "does": ready.does, "files": files, "added": args.add}))
    }

    /// What agents left on the disk. Only the person clears it.
    pub(super) fn leftovers(&self) -> Result<Value> {
        let room = self.store.room()?;
        let Some((at, found)) = self.store.leftovers()? else {
            return Ok(json!({"disk": room, "found": null,
                "next": "Nobody looked yet. show_in_window page storage starts a look."}));
        };
        let items: Vec<Value> = found
            .items
            .iter()
            .take(40)
            .map(|i| {
                json!({"path": i.path, "name": i.name, "bytes": i.bytes,
                "verdict": i.verdict, "why": i.why})
            })
            .collect();
        Ok(json!({"disk": room, "at": at, "found": items,
            "next": "Clearing is the person's to do, on the Storage page."}))
    }
}
