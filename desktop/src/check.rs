use super::{Store, Studio, worker::Data};
use anyhow::{Context, Result, ensure};
use rune::{Env, Runtime};
use tempfile::TempDir;

pub fn open(dir: &TempDir, size: (f32, f32)) -> Result<Runtime<Studio>> {
    let store = Store::at(dir.path())?;
    let state = Studio::open(Ok(store.clone()), String::new());
    let data = Data::read(&store, &state.windows())?;
    let _fonts = rune::text::with_fonts(crate::typography::FONTS, crate::typography::FAMILIES);
    let mut rt = Runtime::new(state, Studio::view, size, Env::new(true, 1.));
    crate::typography::configure(&mut rt);
    rt.frame(0.);
    rt.update(move |studio, tx| {
        studio.data = data;
        tx.settle();
    });
    rt.frame(0.);
    window_insets(
        &mut rt,
        if cfg!(target_os = "macos") { 72. } else { 0. },
        0.,
    );
    Ok(rt)
}

/// Click `id` where it rests. Animations finish first, so a page sliding in
/// or a row moving to its new place never takes a click meant for another.
pub fn click(rt: &mut Runtime<Studio>, id: &str) -> Result<()> {
    rt.settle_all();
    rt.frame(0.);
    let (x, y) = rt
        .find(id)
        .with_context(|| format!("no element for {id}"))?;
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.update(|_, tx| tx.settle());
    rt.frame(0.);
    Ok(())
}

/// Opens a whole page, as the arrow on its popup does.
pub fn page(rt: &mut Runtime<Studio>, panel: crate::Panel) {
    act(rt, crate::Action::Page(panel));
}

/// Does what a shortcut or a menu's line does.
pub fn act(rt: &mut Runtime<Studio>, action: crate::Action) {
    rt.settle_all();
    rt.frame(0.);
    rt.update(|s, tx| {
        s.act(action, tx);
        tx.settle();
    });
    rt.frame(0.);
}

/// Opens the side panel on one of its tabs.
pub fn beside(rt: &mut Runtime<Studio>, tab: crate::side::Tab) {
    act(rt, crate::Action::Bar(crate::top::Input::Tab(tab)));
}

/// Open the full model list. The model button shows the preset slider first
/// when an account has enough models for one.
pub fn open_models(rt: &mut Runtime<Studio>, pane: u8) -> Result<()> {
    click(rt, &format!("pane-{pane}/providers"))?;
    if rt.find("presets-advanced").is_some() {
        click(rt, "presets-advanced")?;
    }
    Ok(())
}

pub fn check_ui() -> Result<()> {
    let dir = tempfile::tempdir()?;
    // The first project is the working folder. From a Git checkout its
    // details load in the background and can move the title bar mid-check.
    std::env::set_current_dir(dir.path())?;
    check_frame(&dir)?;
    check_organizer()?;
    check_stream(|_| Ok(()))?;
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
    click(&mut rt, "category-appearance")?;
    // Typography starts below the fold.
    rt.update(|_, tx| tx.scroll_key_to("weight", 200.));
    click(&mut rt, "weight")?;
    click(&mut rt, "weight-medium")?;
    ensure!(
        (rt.state.display.look.weight() - 500.).abs() < 0.01,
        "Chat weight did not change"
    );
    click(&mut rt, "large-body")?;
    click(&mut rt, "close-panel")?;
    ensure!(
        rt.state.display.chat.large && rt.state.active.draft.text == "Review draft",
        "Settings changed the active draft"
    );
    open_models(&mut rt, 2)?;
    click(&mut rt, "pick-model")?;
    ensure!(
        rt.find("open-leaderboard").is_some(),
        "The scores popup is missing"
    );
    Ok(())
}

fn wait_for_change(rt: &mut Runtime<Studio>) -> Result<()> {
    wait_until(rt, |s| {
        !s.pending.write && s.pending.read == crate::RequestState::Idle
    })
}

pub fn wait_until(rt: &mut Runtime<Studio>, done: impl Fn(&Studio) -> bool) -> Result<()> {
    for _ in 0..500 {
        rt.update(|s, tx| {
            s.poll(0., tx);
            tx.settle();
        });
        rt.frame(0.);
        if done(&rt.state) {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    anyhow::bail!(
        "Timed out waiting for the desktop worker. {:?}",
        rt.state.note
    )
}

fn check_organizer() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    let source = store.thread(1, "Codex", None)?;
    store.save_layout(&[source])?;
    let mut rt = open(&dir, (1420., 900.))?;
    rt.state.worker = Some(crate::worker::Worker::new(
        store.clone(),
        std::sync::Arc::new(|| {}),
    ));
    rt.paste("Unsent draft");
    rt.frame(0.);
    click(&mut rt, "more")?;
    click(&mut rt, "organize")?;
    wait_for_change(&mut rt)?;
    let id = rt
        .state
        .active
        .target
        .thread
        .context("No organizer thread")?;
    ensure!(
        id != source
            && rt.state.active.organizing()
            && rt.presented_focus_key() == Some("pane-1/prompt"),
        "Organize did not focus a separate skill draft"
    );
    // An ID typed into the provider's settings is a model like any other.
    let own = ("Codex".to_owned(), "fixture-model".to_owned());
    rt.state.prefs.custom.insert(own);
    open_models(&mut rt, 1)?;
    click(&mut rt, "picker-filter")?;
    rt.paste("fixture-model");
    rt.frame(0.);
    click(&mut rt, "pick-Codex-fixture-model")?;
    wait_for_change(&mut rt)?;
    ensure!(
        store.thread_by_id(id)?.model.as_deref() == Some("fixture-model")
            && rt.state.active.draft.text == omarchycode::organize::DRAFT
            && rt.state.jobs.is_empty()
            && store.messages(id)?.is_empty(),
        "Changing the model lost or sent the organizer draft"
    );
    click(&mut rt, &format!("thread-{source}"))?;
    ensure!(
        rt.state.active.draft.text == "Unsent draft",
        "Organize lost the original draft"
    );
    Ok(())
}

fn live_fixture(dir: &TempDir) -> Result<(Store, i64)> {
    let store = Store::at(dir.path())?;
    let project = store.project("Harbor", &[dir.path().display().to_string()])?;
    let script = r#"cat >/dev/null
printf '%s\n' 'Use one record per pane.' '' 'Save the **draft and selection** together when the workspace closes.'
i=0
while [ ! -f finish ] && [ "$i" -lt 200 ]; do sleep 0.05; i=$((i+1)); done
printf '%s\n' 'Restore the cursor after loading the draft.'"#;
    store.add_profile(omarchycode::Profile {
        name: "Review".into(),
        command: "/bin/sh".into(),
        args: vec!["-c".into(), script.into()],
        home: None,
        usage_file: None,
        usage_account: None,
    })?;
    let id = store.thread(project, "Review", None)?;
    store.save_layout(&[id])?;
    store.save_settings(&omarchycode::Settings {
        theme: "black".into(),
        provider: Some("Review".into()),
    })?;
    Ok((store, id))
}

pub fn check_stream(capture: impl FnOnce(&mut Runtime<Studio>) -> Result<()>) -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (store, id) = live_fixture(&dir)?;
    let mut rt = open(&dir, (1420., 900.))?;
    rt.state.worker = Some(crate::worker::Worker::new(
        store.clone(),
        std::sync::Arc::new(|| {}),
    ));
    rt.paste("How should we preserve the cursor across restarts?");
    rt.frame(0.);
    click(&mut rt, "pane-1/send")?;
    wait_until(&mut rt, |s| {
        s.jobs
            .get(&id)
            .is_some_and(|j| j.live.reply.contains("selection"))
            && s.thread(id).is_some_and(|t| t.status == "running")
    })?;
    let key = format!("live-reply-{id}");
    select_live(&mut rt, &key)?;
    capture(&mut rt)?;
    click(&mut rt, "cite-selection")?;
    click(&mut rt, "quote-1-0-source")?;
    std::fs::write(dir.path().join("finish"), "")?;
    wait_until(&mut rt, |s| {
        s.jobs.is_empty()
            && s.data
                .histories
                .get(&id)
                .is_some_and(|h| h.before.is_none() && h.messages.len() == 2)
    })?;
    let quote = rt
        .state
        .active
        .citations()
        .pop()
        .context("Lost live citation")?;
    let (messages, _) = store.desktop_page(id, None)?;
    let reply = messages.last().context("Missing reply")?;
    ensure!(
        reply.body.contains("Restore the cursor")
            && quote.unchanged(reply)
            && quote.text.contains("draft")
            && rt.find(&key).is_none(),
        "Citation lost its reply"
    );
    Ok(())
}

fn select_live(rt: &mut Runtime<Studio>, key: &str) -> Result<()> {
    rt.update(|s, tx| {
        let overview = &mut s.data.overview;
        overview
            .projects
            .retain(|p| p.id == s.active.target.project);
        overview.providers.retain(|p| p.name == "Review");
        tx.settle();
    });
    rt.frame(0.);
    let [x, top, _, height] = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key))
        .context("Missing live text")?
        .rect;
    let y = top + height - 20.;
    rt.pointer_down(x + 1., y + 10.);
    rt.pointer_move(x + 230., y + 10.);
    rt.frame(0.04);
    rt.pointer_up(x + 230., y + 10.);
    for _ in 0..6 {
        rt.frame(0.04);
    }
    ensure!(
        rt.find("cite-side").is_some() && rt.find("read-here").is_none(),
        "Wrong actions during streaming"
    );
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
    let destination = destination.map(std::path::absolute).transpose()?;
    let destination = destination.as_deref();
    let dir = tempfile::tempdir()?;
    // Render from a folder outside Git, as `check_ui` does.
    std::env::set_current_dir(dir.path())?;
    let store = four_tasks(&dir)?;
    let gpu = Gpu::try_new(Gpu::instance(), None).map_err(anyhow::Error::msg)?;
    let info = gpu.adapter.get_info();
    writeln!(std::io::stdout(), "{:?} on {}", info.backend, info.name)?;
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
        // One renderer per window: each window has its own glyph atlas.
        let mut renderer = Renderer::new(&gpu.device, OFFSCREEN_FORMAT);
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
        crate::samples::render(&gpu, dir)?;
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

pub fn mac_insets(rt: &mut Runtime<Studio>) {
    window_insets(rt, 72., 0.);
}

fn window_insets(rt: &mut Runtime<Studio>, left: f32, right: f32) {
    let mut insets = rune::ChromeInsets::default();
    insets.leading = left;
    insets.trailing = right;
    insets.height = crate::frame::HEIGHT;
    rt.set_chrome_insets(insets);
    rt.update(|_, tx| tx.settle());
    rt.frame(0.);
}

fn check_controls(scale: f32) -> Result<f32> {
    let bar = crate::frame::titlebar(scale);
    let mid = bar.height() / 2.;
    let (left, top) = bar
        .traffic_lights_origin()
        .context("Mac window controls need an inset")?;
    ensure!(
        bar.has_controls() && (left - 16.).abs() < 0.5 && (top + 7. - mid).abs() < 0.5,
        "Window controls must remain visible and centered in the header"
    );
    Ok(mid / scale)
}

/// The middle of the top bar's empty part, between the thread's title and the
/// buttons. Names decide where that is.
fn empty_bar(rt: &Runtime<Studio>) -> Result<f32> {
    let rect = |key: &str| {
        let mut all = rt.elements().into_iter();
        let found = all.find(|e| e.key.as_deref() == Some(key));
        found.map(|e| e.rect).with_context(|| format!("no {key}"))
    };
    let [title, _, wide, _] = rect("pane-1/menu")?;
    let [buttons, ..] = rect("details")?;
    ensure!(
        buttons - title - wide > 60.,
        "No place to hold the title bar"
    );
    Ok(f32::midpoint(title + wide, buttons))
}

fn check_frame(dir: &TempDir) -> Result<()> {
    use rune::TitlebarAction;
    let mut rt = open(dir, (1220., 790.))?;
    mac_insets(&mut rt);
    ensure!(rt.find("window-edge").is_some(), "Missing window border");
    let scale = rt.zoom();
    let mid = check_controls(scale)?;
    let (x, y) = (empty_bar(&rt)? * scale, mid);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_move(x + 12., y);
    ensure!(
        rt.take_titlebar_action() == Some(TitlebarAction::Drag),
        "Title bar did not drag"
    );
    rt.pointer_up(x + 12., y);
    // Beside the drag, so it does not count as a third click.
    let x = x - 40.;
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    let _ = rt.take_titlebar_action();
    rt.pointer_up(x, y);
    rt.pointer_down(x, y);
    ensure!(
        rt.take_titlebar_action() == Some(TitlebarAction::DoubleClick),
        "Double click on title bar was lost"
    );
    rt.pointer_up(550., y);
    click(&mut rt, "sidebar")?;
    ensure!(
        !rt.state.sidebar && rt.take_titlebar_action().is_none(),
        "Sidebar control moved the window"
    );
    let check = |rt: &Runtime<Studio>, name: &str| -> Result<()> {
        let (x, y) = rt.find(name).context("Missing title bar control")?;
        ensure!(
            x * scale > 88. && (y - mid).abs() < 1.,
            "Misplaced {name} at {x}, {y}"
        );
        Ok(())
    };
    check(&rt, "sidebar")?;
    act(&mut rt, crate::Action::Show(crate::Panel::Settings));
    check(&rt, "close-panel")?;
    click(&mut rt, "close-panel")?;
    rt.set_full_screen(true);
    rt.set_full_screen_top_inset(28.);
    rt.update(|_, tx| tx.settle());
    rt.frame(0.);
    let (left, top) = rt.find("sidebar").context("Missing fullscreen toolbar")?;
    ensure!(
        left * scale < 72. && top >= mid + 27.,
        "Full screen controls behind the menu bar at {left}, {top}"
    );
    ensure!(
        rt.find("window-edge").is_none(),
        "Full screen still has a window border"
    );
    check_compact_frame(dir, check)?;
    check_trailing_buttons(dir)
}

fn check_compact_frame(
    dir: &TempDir,
    check: impl Fn(&Runtime<Studio>, &str) -> Result<()>,
) -> Result<()> {
    let mut rt = open(dir, (540., 420.))?;
    mac_insets(&mut rt);
    check(&rt, "sidebar")?;
    act(&mut rt, crate::Action::Show(crate::Panel::Settings));
    check(&rt, "close-panel")
}

fn check_trailing_buttons(dir: &TempDir) -> Result<()> {
    let mut rt = open(dir, (940., 640.))?;
    window_insets(&mut rt, 0., 104.);
    for panel in [crate::Panel::Actions, crate::Panel::Settings] {
        page(&mut rt, panel);
        let (x, _) = rt.find("close-panel").context("Panel control is missing")?;
        ensure!(x * rt.zoom() < 820., "Window controls overlap {panel:?}");
        click(&mut rt, "close-panel")?;
    }
    let mut compact = open(dir, (540., 420.))?;
    window_insets(&mut compact, 0., 104.);
    let (x, _) = compact
        .find("side")
        .or_else(|| compact.find("details"))
        .context("The top bar is missing")?;
    ensure!(
        x * compact.zoom() < 420.,
        "Window controls overlap the top bar at {x}"
    );
    Ok(())
}
