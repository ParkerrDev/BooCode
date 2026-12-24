//! Pictures of every page, light and dark, for a person to look at:
//! `BOOCODE_PHONE_SAMPLES=DIR cargo test -p omarchycode-phone samples`.
use super::{SCENES, Scene, workspace};
use crate::{Page, State, aside::Look, view};
use anyhow::{Result, ensure};
use rune::{
    Env, Runtime,
    render::{Gpu, OFFSCREEN_FORMAT, Offscreen, Renderer, write_png},
};
use std::path::Path;

const FONT: &[&[u8]] = &[include_bytes!(
    "../../../../../desktop/assets/InterVariable.ttf"
)];
const SIZE: (f32, f32) = (430., 932.);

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
