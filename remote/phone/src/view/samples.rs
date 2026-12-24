//! Pictures of every page with made-up data, light and dark, for a person to
//! look at: `BOOCODE_PHONE_SAMPLES=DIR cargo test -p omarchycode-phone samples`.
use crate::{
    Page, State,
    aside::{Look, Section, Sheet, Tab},
    home::Home,
    net::Gateway,
    pocket::{Desk, Model, Pulls, Task, Usage},
    view,
};
use anyhow::{Result, ensure};
use rune::{
    Env, Runtime, TextEdit,
    render::{Gpu, OFFSCREEN_FORMAT, Offscreen, Renderer, write_png},
};
use std::path::Path;

const FONT: &[&[u8]] = &[include_bytes!(
    "../../../../desktop/assets/InterVariable.ttf"
)];
const SIZE: (f32, f32) = (430., 932.);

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
    s.gateway = Some(Gateway::Home(Home {
        scope: crate::link::Scope::Control,
        workspace: String::new(),
        secret: String::new(),
        port: 0,
        certificate: String::new(),
        name: "strixy".into(),
        addresses: vec!["strixy.local".into()],
    }));
    Ok(())
}

fn talk(s: &mut State) -> Result<()> {
    s.page = Page::Chat;
    s.thread = 11;
    s.transcript = serde_json::from_str(include_str!("samples/chat.json"))?;
    Ok(())
}

type Scene = (&'static str, fn(&mut State) -> Result<()>);

const SCENES: [Scene; 18] = [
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

fn draw(dir: &Path, scene: &Scene, look: Look, gpu: &Gpu) -> Result<()> {
    let mut state = State::initial();
    state.page = Page::Projects;
    workspace(&mut state)?;
    state.aside.look = look;
    (scene.1)(&mut state)?;
    let mut rt = Runtime::new(state, view::screen, SIZE, Env::new(look == Look::Dark, 2.));
    rt.set_safe_area([59., 0., 34., 0.]);
    for _ in 0..3 {
        rt.frame(0.1);
    }
    let target = Offscreen::new(&gpu.device, 860, 1864);
    let mut renderer = Renderer::new(&gpu.device, OFFSCREEN_FORMAT);
    renderer.render_runtime_to_offscreen(&gpu.device, &gpu.queue, &target, &mut rt);
    let pixels = target.read(&gpu.device);
    let shade = if look == Look::Dark { "dark" } else { "light" };
    let name = format!("{}-{shade}.png", scene.0);
    write_png(&dir.join(name), 860, 1864, &pixels)?;
    Ok(())
}

#[test]
fn every_page_draws_in_light_and_dark() -> Result<()> {
    let _fonts = rune::text::with_fonts(FONT, ("Inter", "Liberation Mono"));
    let Some(dir) = std::env::var_os("BOOCODE_PHONE_SAMPLES") else {
        // Without a folder every page is still laid out.
        for (name, set) in SCENES {
            let mut state = State::initial();
            state.page = Page::Projects;
            workspace(&mut state)?;
            set(&mut state)?;
            let mut rt = Runtime::new(state, view::screen, SIZE, Env::new(true, 3.));
            rt.frame(0.);
            ensure!(!rt.state.busy, "{name} asked for something");
        }
        return Ok(());
    };
    let dir = Path::new(&dir);
    std::fs::create_dir_all(dir)?;
    let gpu = Gpu::try_new(Gpu::instance(), None).map_err(anyhow::Error::msg)?;
    for scene in &SCENES {
        for look in [Look::Light, Look::Dark] {
            draw(dir, scene, look, &gpu)?;
        }
    }
    Ok(())
}
