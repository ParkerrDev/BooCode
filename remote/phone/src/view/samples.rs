//! Every page with made-up data: for the pictures in `pictures`, and for the
//! simulator, where an app built with `samples` opens on `BOOCODE_SCENE`.
#[cfg(test)]
mod pictures;

use crate::{
    Page, State,
    aside::{Section, Sheet, Tab},
    fleet::{Fleet, Place},
    home::Home,
    net::{Gateway, Workspace},
    pocket::{Desk, Model, Pulls, Task, Usage},
};
use anyhow::{Context, Result};
use rune::{TextEdit, Tx};
use std::collections::BTreeSet;

fn workspace(s: &mut State) -> Result<()> {
    s.ws = serde_json::from_str(include_str!("samples/workspace.json"))?;
    s.ws.desk = serde_json::from_str::<Desk>(include_str!("samples/desk.json"))?;
    s.aside.usage = Some(serde_json::from_str::<Usage>(include_str!(
        "samples/usage.json"
    ))?);
    s.aside.pulls = Some(serde_json::from_str::<Pulls>(include_str!(
        "samples/pulls.json"
    ))?);
    s.aside.tasks = serde_json::from_str::<Vec<Task>>(include_str!("samples/tasks.json"))?;
    s.aside.models = serde_json::from_str::<Vec<Model>>(include_str!("samples/models.json"))?;
    s.aside.range = 1;
    s.gateway = Some(Gateway::Fleet(Fleet::of(Home {
        scope: crate::link::Scope::Control,
        workspace: String::new(),
        secret: String::new(),
        port: 0,
        certificate: String::new(),
        name: "Studio".into(),
        addresses: vec!["studio.local".into()],
    })));
    Ok(())
}

/// The same list from two computers. The second one is asleep.
fn two(s: &mut State, place: Place) -> Result<()> {
    let mut mac: Workspace = serde_json::from_str(include_str!("samples/workspace.json"))?;
    mac.projects.retain(|p| p.id > 4);
    mac.threads.retain(|t| t.project > 4);
    for (thread, title) in mac.threads.iter_mut().zip([
        "Sign the release",
        "Notes app widgets",
        "Fix the login page",
        "Trim the build",
    ]) {
        thread.title = title.into();
        thread.status = "idle".into();
    }
    mac.desk = serde_json::from_str::<Desk>(include_str!("samples/desk.json"))?;
    mac.desk.computer = "MacBook".into();
    mac.desk.threads.retain(|_, f| {
        f.flags.clear();
        f.trouble = None;
        true
    });
    let mut here = std::mem::take(&mut s.ws);
    here.desk.computer = "Studio".into();
    let Some(Gateway::Fleet(fleet)) = &mut s.gateway else {
        return Ok(());
    };
    let first = fleet.members.first().map(|m| m.home.clone());
    let mut second = first.context("no computer")?;
    second.workspace = "b".into();
    second.name = "MacBook".into();
    fleet.put(second);
    s.ws = Workspace::merged(fleet, vec![(0, here), (1, mac)], &BTreeSet::new());
    if let Some(mac) = s.ws.machines.last_mut() {
        mac.place = place;
    }
    Ok(())
}

fn talk(s: &mut State) -> Result<()> {
    s.page = Page::Chat;
    s.thread = 11;
    s.transcript = serde_json::from_str(include_str!("samples/chat.json"))?;
    Ok(())
}

pub type Scene = (&'static str, fn(&mut State) -> Result<()>);

pub const SCENES: [Scene; 25] = [
    ("welcome", |s| {
        s.page = Page::Connect;
        s.gateway = None;
        Ok(())
    }),
    ("away", |s| {
        s.page = Page::Connect;
        Ok(())
    }),
    ("threads", |_| Ok(())),
    ("computers", |s| two(s, Place::Here)),
    ("computers-pick", |s| {
        two(s, Place::Here)?;
        s.aside.sheet = Some(Sheet::Computers);
        Ok(())
    }),
    ("computers-projects", |s| {
        two(s, Place::Here)?;
        s.aside.sheet = Some(Sheet::Projects);
        Ok(())
    }),
    ("computers-settings", |s| {
        two(s, Place::Away)?;
        s.aside.tab = Tab::Settings;
        Ok(())
    }),
    ("computers-one", |s| {
        two(s, Place::Away)?;
        s.aside.tab = Tab::Settings;
        s.aside.sheet = Some(Sheet::Computer(1));
        Ok(())
    }),
    ("computers-joined", |s| {
        two(s, Place::Here)?;
        s.aside.sheet = Some(Sheet::Joined);
        Ok(())
    }),
    ("search", |s| {
        s.aside.finding = true;
        s.aside.find = TextEdit::new("rune");
        Ok(())
    }),
    ("options", |s| {
        s.aside.sheet = Some(Sheet::Thread(11));
        Ok(())
    }),
    ("delete", |s| {
        s.aside.sheet = Some(Sheet::Delete(11));
        Ok(())
    }),
    ("limits", |s| {
        s.aside.tab = Tab::Usage;
        Ok(())
    }),
    ("tokens", |s| {
        s.aside.tab = Tab::Usage;
        s.aside.section = Section::Tokens;
        Ok(())
    }),
    ("pulls", |s| {
        s.aside.tab = Tab::Pulls;
        Ok(())
    }),
    ("settings", |s| {
        s.aside.tab = Tab::Settings;
        Ok(())
    }),
    ("start", |s| {
        s.page = Page::Start;
        s.aside.project = Some(2);
        s.aside.pick.provider = "Claude".into();
        Ok(())
    }),
    ("chat", talk),
    ("working", |s| {
        talk(s)?;
        s.transcript.running = true;
        s.transcript.turn = Some("turn".into());
        s.transcript.activity = serde_json::from_str(
            r#"{"preview":"Checking the two failing tests first.","clipped":false,"tools":3,"completed":2,"problems":0,"last_tool":"cargo test","review":null,"waiting":false}"#,
        )?;
        s.draft = TextEdit::new("Also check the README while you are there, and keep it short.");
        Ok(())
    }),
    ("writing", |s| {
        talk(s)?;
        s.write_large(&mut Tx::default());
        s.draft = TextEdit::new(
            "Fix the settings page:\n\n1. Put the accounts in one list, by provider.\n2. One add button per provider, only an icon.\n3. Show how much is left on each account.\n\nKeep the text short. Test it on the phone too, in light and dark, and show me pictures before you install it.",
        );
        Ok(())
    }),
    ("tasks", |s| {
        talk(s)?;
        s.aside.sheet = Some(Sheet::Tasks);
        Ok(())
    }),
    ("models", |s| {
        talk(s)?;
        s.aside.sheet = Some(Sheet::Models);
        Ok(())
    }),
    ("more", |s| {
        talk(s)?;
        s.aside.sheet = Some(Sheet::Thread(11));
        Ok(())
    }),
    ("agents", |s| {
        talk(s)?;
        s.page = Page::Agents;
        Ok(())
    }),
    ("editor", |s| {
        talk(s)?;
        s.edits = TextEdit::new("Tighten the settings page.");
        s.page = Page::Editor(1, 1);
        Ok(())
    }),
];

/// Made-up data, and the page this scene is about.
pub fn set(s: &mut State, wanted: &str) -> Result<()> {
    let (_, scene) = SCENES
        .iter()
        .find(|(name, _)| *name == wanted)
        .context("no such scene")?;
    s.page = Page::Projects;
    workspace(s)?;
    scene(s)
}

/// Open on the scene the simulator was asked for.
#[cfg(all(feature = "samples", not(test)))]
pub fn open(s: &mut State) -> Result<()> {
    let wanted = std::env::var("BOOCODE_SCENE").ok();
    set(s, wanted.as_deref().unwrap_or("threads"))
}

/// Another scene in the open app: `boocode://scene/chat`, or `chat.dark`.
#[cfg(all(feature = "samples", not(test)))]
pub fn turn(s: &mut State, wanted: &str) {
    let (scene, look) = wanted.split_once('.').unwrap_or((wanted, ""));
    let mut fresh = State::initial();
    fresh.aside.lively = true;
    std::mem::swap(&mut fresh.native, &mut s.native);
    std::mem::swap(&mut fresh.worker, &mut s.worker);
    std::mem::swap(&mut fresh.aside.worker, &mut s.aside.worker);
    fresh.aside.look = match look {
        "dark" => crate::aside::Look::Dark,
        "light" => crate::aside::Look::Light,
        _ => crate::aside::Look::System,
    };
    if let Err(error) = set(&mut fresh, scene) {
        fresh.error = error.to_string();
    }
    *s = fresh;
}
