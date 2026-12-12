use super::{Store, Studio, worker::Data};
use anyhow::{Context, Result, ensure};
use rune::{Env, Runtime};
use tempfile::TempDir;

pub fn open(dir: &TempDir, size: (f32, f32)) -> Result<Runtime<Studio>> {
    let store = Store::at(dir.path())?;
    let state = Studio::open(Ok(store.clone()), String::new());
    let data = Data::read(&store, &state.windows())?;
    let mut rt = Runtime::new(state, Studio::view, size, Env::new(true, 1.));
    rt.frame(0.);
    rt.update(move |studio, tx| {
        studio.data = data;
        tx.settle();
    });
    rt.frame(0.);
    Ok(rt)
}

pub fn click(rt: &mut Runtime<Studio>, id: &str) -> Result<()> {
    let (x, y) = rt
        .find(id)
        .with_context(|| format!("no element for {id}"))?;
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.update(|_, tx| tx.settle());
    rt.frame(0.);
    Ok(())
}

pub fn check_ui() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    let ids = (0..4)
        .map(|_| store.thread(1, "Codex", None))
        .collect::<omarchycode::Result<Vec<_>>>()?;
    store.save_layout(&ids)?;
    let mut rt = open(&dir, (1420., 900.))?;
    click(&mut rt, "pane-2/prompt")?;
    rt.paste("Review draft");
    rt.frame(0.);
    click(&mut rt, "pane-2/maximize")?;
    ensure!(
        rt.find("pane-4/prompt").is_none(),
        "Zoom did not hide peers"
    );
    click(&mut rt, "pane-2/maximize")?;
    ensure!(
        rt.find("pane-4/prompt").is_some() && rt.state.active.draft.text == "Review draft",
        "Restore lost a pane or draft"
    );
    click(&mut rt, "settings")?;
    click(&mut rt, "category-1")?;
    click(&mut rt, "large-body")?;
    click(&mut rt, "close-panel")?;
    ensure!(
        rt.state.display.chat.large && rt.state.active.draft.text == "Review draft",
        "Settings changed the active draft"
    );
    click(&mut rt, "pane-2/providers")?;
    click(&mut rt, "pick-model")?;
    ensure!(rt.find("set-model").is_some(), "Model control is missing");
    Ok(())
}

fn four_tasks(dir: &TempDir) -> Result<Store> {
    use std::sync::atomic::AtomicBool;
    let store = Store::at(dir.path())?;
    let defaults = store.profiles()?;
    let project = store.project("Workspace tests", &[dir.path().display().to_string()])?;
    let mut ids = Vec::new();
    for (name, prompt, args) in [
        ("Sort", "Delta\nAlpha\nBravo\nCharlie", vec!["sort"]),
        (
            "Count",
            "Describe the order of the launch checks.",
            vec!["wc", "-w"],
        ),
        (
            "Uppercase",
            "Verify the macOS release",
            vec!["tr", "[:lower:]", "[:upper:]"],
        ),
        (
            "Filter",
            "build passed\nsync pending\ninstall passed",
            vec!["grep", "passed"],
        ),
    ] {
        let (command, rest) = args.split_first().context("No fixture command")?;
        store.add_profile(omarchycode::Profile {
            name: name.into(),
            command: format!("/usr/bin/{command}"),
            args: rest.iter().map(|s| (*s).to_owned()).collect(),
            home: None,
            usage_file: None,
            usage_account: None,
        })?;
        let thread = store.thread(project, name, None)?;
        store.run(thread, prompt, &AtomicBool::new(false), |_| {})?;
        ids.push(thread);
    }
    for profile in defaults {
        store.set_enabled(&profile.name, false)?;
    }
    store.save_layout(&ids)?;
    Ok(store)
}

pub fn render(destination: Option<&std::path::Path>) -> Result<()> {
    use rune::render::{Gpu, OFFSCREEN_FORMAT, Offscreen, Renderer, write_png};
    use std::io::Write;
    let dir = tempfile::tempdir()?;
    let store = four_tasks(&dir)?;
    let gpu = Gpu::try_new(Gpu::instance(), None).map_err(anyhow::Error::msg)?;
    let info = gpu.adapter.get_info();
    writeln!(std::io::stdout(), "{:?} on {}", info.backend, info.name)?;
    let mut renderer = Renderer::new(&gpu.device, OFFSCREEN_FORMAT);
    let target = Offscreen::new(&gpu.device, 1420, 900);
    if let Some(path) = destination {
        std::fs::create_dir(path)?;
    }
    for theme in ["system", "black"] {
        store.save_settings(&omarchycode::Settings {
            theme: theme.into(),
            provider: None,
        })?;
        let mut rt = open(&dir, (1420., 900.))?;
        rt.update(|studio, tx| {
            studio
                .data
                .overview
                .projects
                .retain(|p| p.id == studio.active.target.project);
            tx.settle();
        });
        rt.frame(0.);
        click(&mut rt, "pane-2/prompt")?;
        rt.paste("Check the word count");
        rt.frame(0.);
        ensure!(rt.find("pane-4/prompt").is_some(), "Missing pane");
        renderer.render_runtime_to_offscreen(&gpu.device, &gpu.queue, &target, &mut rt);
        let pixels = target.read(&gpu.device);
        verify_frame(&pixels, theme)?;
        if let Some(path) = destination {
            write_png(&path.join(format!("{theme}.png")), 1420, 900, &pixels)?;
        }
        click(&mut rt, "pane-2/maximize")?;
        renderer.render_runtime_to_offscreen(&gpu.device, &gpu.queue, &target, &mut rt);
        let zoom = target.read(&gpu.device);
        ensure!(
            pixels
                .iter()
                .zip(&zoom)
                .filter(|(left, right)| left != right)
                .count()
                > 10_000,
            "Zoom did not repaint"
        );
    }
    if let Some(dir) = destination {
        crate::samples::render(&gpu, &mut renderer, dir)?;
    }
    Ok(())
}

fn verify_frame(pixels: &[u8], theme: &str) -> Result<()> {
    ensure!(pixels.len() == 5_112_000, "Incomplete frame");
    let palette = omarchycode::palette(theme);
    let matches = |color: u32| {
        let [_, r, g, b] = color.to_be_bytes();
        pixels
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|[x, y, z, a]| {
                x.abs_diff(r) <= 3 && y.abs_diff(g) <= 3 && z.abs_diff(b) <= 3 && *a == 255
            })
            .count()
    };
    ensure!(matches(palette.background) > 100_000, "Missing canvas");
    ensure!(matches(palette.text) > 250, "Missing text");
    Ok(())
}
