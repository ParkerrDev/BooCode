use super::*;
use crate::{
    check::click,
    tests::{pump_until, workspace},
};
use anyhow::Context;
use omarchycode_remote::{Command, Jobs, invitation_from, router};
use rune::Runtime;
use std::os::unix::fs::PermissionsExt;

/// Another computer's gateway on loopback, over a workspace of its own.
struct Peer {
    runtime: Option<tokio::runtime::Runtime>,
    store: Store,
    key: PathBuf,
    url: String,
}

impl Peer {
    fn start(dir: &Path) -> Result<Self> {
        let store = Store::at(dir)?;
        let key = dir.join("key");
        std::fs::write(&key, "a".repeat(64))?;
        std::fs::set_permissions(&key, std::fs::Permissions::from_mode(0o600))?;
        let mut peer = Self {
            runtime: None,
            store,
            key,
            url: String::new(),
        };
        peer.serve("127.0.0.1:0")?;
        Ok(peer)
    }

    fn serve(&mut self, address: &str) -> Result<()> {
        let args = [self.key.clone().into_os_string(), "--sync".into()];
        let Command::Serve(access) = Command::parse(args.into_iter())? else {
            anyhow::bail!("Expected a gateway")
        };
        let runtime = tokio::runtime::Runtime::new()?;
        let listener = runtime.block_on(tokio::net::TcpListener::bind(address))?;
        self.url = format!("http://{}", listener.local_addr()?);
        let app = router(self.store.clone(), access, Arc::new(Jobs::default()));
        runtime.spawn(async move { axum::serve(listener, app).await });
        self.runtime = Some(runtime);
        Ok(())
    }

    fn stop(&mut self) {
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_background();
        }
    }

    fn code(&self) -> Result<String> {
        let address = (self.url.clone(), None);
        Ok(invitation_from(&self.store, "sync", &self.key, address)?.text)
    }
}

impl Drop for Peer {
    fn drop(&mut self) {
        self.stop();
    }
}

fn idle(s: &Studio) -> bool {
    s.devices.computers.idle() && !s.devices.computers.joining && s.devices.ready()
}

fn first(rt: &Runtime<Studio>) -> Result<Computer> {
    let list = &rt.state.devices.computers.list;
    list.first().cloned().context("no computer")
}

fn desk(dir: &tempfile::TempDir) -> Result<Runtime<Studio>> {
    let mut rt = workspace(dir, 1)?;
    rt.update(|s, _| {
        s.setup(Arc::new(|| {}));
        s.load_computers();
    });
    click(&mut rt, "settings")?;
    click(&mut rt, "category-devices")?;
    pump_until(&mut rt, idle)?;
    Ok(rt)
}

fn pair(rt: &mut Runtime<Studio>, code: &str) -> Result<()> {
    click(rt, "computer-add")?;
    click(rt, "computer-code")?;
    rt.paste(code);
    click(rt, "computer-join")?;
    pump_until(rt, idle)
}

#[test]
fn a_pasted_code_pairs_syncs_renames_and_leaves() -> Result<()> {
    let (here, there) = (tempfile::tempdir()?, tempfile::tempdir()?);
    let peer = Peer::start(there.path())?;
    peer.store
        .import_prompts(&["From the other computer".into()])?;
    let theirs = peer.store.thread(1, "Codex", None)?;
    peer.store.rename_thread(theirs, "Sketch the housing")?;
    let mut rt = desk(&here)?;
    assert!(rt.find("computer-0").is_none());
    let code = peer.code()?;
    pair(&mut rt, &code)?;
    assert_eq!(rt.state.devices.computers.problem, None);
    let item = first(&rt)?;
    assert!(item.synced.is_some() && item.error.is_none());
    let mine = Store::at(here.path())?;
    assert_eq!(mine.prompts("")?, ["From the other computer"]);
    let away = |s: &Studio| {
        let lists = s.data.elsewhere.iter();
        lists.map(|e| e.threads.len()).collect::<Vec<_>>()
    };
    pump_until(&mut rt, |s| away(s) == [1])?;
    let mode = item.path.metadata()?.permissions().mode();
    assert_eq!(mode & 0o077, 0);

    click(&mut rt, "computer-open-0")?;
    click(&mut rt, "computer-name")?;
    rt.key(rune::KeyEvent {
        key: rune::Key::Command('a'),
        mods: rune::Mods {
            cmd: true,
            ..rune::Mods::NONE
        },
    });
    rt.paste("Desk");
    click(&mut rt, "computer-rename")?;
    click(&mut rt, "computer-auto")?;
    let mut other = Computers::default();
    other.load(here.path())?;
    let saved = other.list.first().context("not saved")?;
    assert!(saved.name == "Desk" && saved.auto);

    click(&mut rt, "computer-remove")?;
    assert_eq!(omarchycode_remote::clients(&peer.store)?.len(), 1);
    click(&mut rt, "computer-keep")?;
    click(&mut rt, "computer-remove")?;
    click(&mut rt, "computer-forget")?;
    pump_until(&mut rt, idle)?;
    assert_eq!(rt.state.devices.computers.list, []);
    assert!(!item.path.exists());
    assert_eq!(away(&rt.state), Vec::<usize>::new());
    rt.state.refresh();
    pump_until(&mut rt, |s| s.data.overview.threads.len() == 1)?;
    assert_eq!(away(&rt.state), Vec::<usize>::new());
    assert_eq!(omarchycode_remote::clients(&peer.store)?, []);
    Ok(())
}

#[test]
fn a_used_code_an_offline_and_a_revoking_computer_say_what_to_do() -> Result<()> {
    let (here, there) = (tempfile::tempdir()?, tempfile::tempdir()?);
    let mut peer = Peer::start(there.path())?;
    let mut rt = desk(&here)?;
    pair(&mut rt, "nonsense")?;
    let problem = |rt: &Runtime<Studio>| rt.state.devices.computers.problem.clone();
    assert!(problem(&rt).is_some_and(|p| p.contains("not a pairing code")));
    click(&mut rt, "computer-cancel")?;
    let code = peer.code()?;
    pair(&mut rt, &code)?;
    pair(&mut rt, &code)?;
    assert!(problem(&rt).is_some_and(|p| p.contains("already used")));
    click(&mut rt, "computer-cancel")?;

    let address = peer.url.replace("http://", "");
    peer.stop();
    click(&mut rt, "computer-sync-0")?;
    pump_until(&mut rt, idle)?;
    let id = first(&rt)?.id;
    assert!(first(&rt)?.error.is_some_and(|e| e.starts_with(OFFLINE)));
    assert_eq!(rt.state.devices.computers.healthy(), Some(false));
    assert!(rt.find("computer-error-0").is_some());

    peer.serve(&address)?;
    click(&mut rt, "computers-check")?;
    pump_until(&mut rt, idle)?;
    assert_eq!(
        rt.state.devices.computers.reach.get(&id),
        Some(&Reach::Here(true))
    );
    click(&mut rt, "computer-sync-0")?;
    pump_until(&mut rt, idle)?;
    assert_eq!(rt.state.devices.computers.healthy(), Some(true));

    let grant = omarchycode_remote::clients(&peer.store)?;
    let grant = grant.first().context("no grant")?;
    assert!(grant.seen.is_some());
    omarchycode_remote::revoke(&peer.store, grant.id)?;
    click(&mut rt, "computer-sync-0")?;
    pump_until(&mut rt, idle)?;
    let error = first(&rt)?.error.context("no error")?;
    assert!(error.contains("no longer accepts"), "{error}");
    click(&mut rt, "computer-open-0")?;
    click(&mut rt, "computer-remove")?;
    click(&mut rt, "computer-forget")?;
    pump_until(&mut rt, idle)?;
    assert_eq!(rt.state.devices.computers.list, []);
    assert_eq!(rt.state.note, None);
    Ok(())
}

#[test]
fn a_conflict_waits_for_a_choice_and_the_toolbar_reports_it() -> Result<()> {
    let (here, there) = (tempfile::tempdir()?, tempfile::tempdir()?);
    let peer = Peer::start(there.path())?;
    let mut rt = desk(&here)?;
    let code = peer.code()?;
    pair(&mut rt, &code)?;
    let choose = |store: &Store, theme: &str| {
        store.save_settings(&omarchycode::Settings {
            theme: theme.into(),
            provider: None,
        })
    };
    let mine = Store::at(here.path())?;
    choose(&mine, "dark")?;
    choose(&peer.store, "light")?;
    click(&mut rt, "close-panel")?;
    click(&mut rt, "devices-status")?;
    pump_until(&mut rt, idle)?;
    click(&mut rt, "devices-sync")?;
    pump_until(&mut rt, idle)?;
    assert!(rt.state.devices.computers.conflict.is_some());
    assert_eq!(mine.settings()?.theme, "dark");
    click(&mut rt, "devices-manage")?;
    pump_until(&mut rt, idle)?;
    click(&mut rt, "device-peer")?;
    pump_until(&mut rt, idle)?;
    assert!(rt.state.devices.computers.conflict.is_none());
    assert_eq!(mine.settings()?.theme, "light");
    assert_eq!(first(&rt)?.error, None);
    Ok(())
}

#[test]
fn automatic_sync_waits_five_minutes_between_tries() {
    let mut state = Computers::default();
    assert_eq!(state.due(1000), Err(None));
    state.list.push(Computer {
        id: "a".into(),
        auto: true,
        ..Computer::default()
    });
    assert_eq!(state.due(1000), Ok("a".into()));
    state.tried.insert("a".into(), Instant::now());
    assert!(matches!(state.due(1000), Err(Some(_))));
    state.tried.clear();
    if let Some(item) = state.list.first_mut() {
        item.synced = Some(900);
    }
    assert_eq!(state.due(1000), Err(Some(Duration::from_secs(200))));
    assert_eq!(state.due(1200), Ok("a".into()));
    // A clock set back must not stop it for good.
    assert!(matches!(state.due(0), Err(Some(wait)) if wait <= EVERY));
}

#[test]
fn times_read_plainly() {
    assert_eq!(ago(100, 90), "just now");
    assert_eq!(ago(0, 60), "1 minute ago");
    assert_eq!(ago(0, 7300), "2 hours ago");
    assert_eq!(ago(0, 200_000), "2 days ago");
    assert_eq!(explain("Something new"), "Something new");
}

#[test]
fn a_computer_a_phone_added_shows_up_in_an_open_window() -> Result<()> {
    let here = tempfile::tempdir()?;
    let mut rt = desk(&here)?;
    assert_eq!(rt.state.devices.computers.list, []);
    let next = Computer {
        id: "a".repeat(32),
        name: "Desk".into(),
        ..Computer::default()
    };
    omarchycode_remote::add_computer(here.path(), next)?;
    pump_until(&mut rt, |s| s.devices.computers.list.len() == 1)
}

#[test]
fn the_form_says_that_pairing_lets_the_other_one_in() -> Result<()> {
    let here = tempfile::tempdir()?;
    let mut rt = desk(&here)?;
    click(&mut rt, "computer-add")?;
    assert!(rt.find("computer-door").is_some());
    rt.update(|s, _| s.devices.door.on = true);
    rt.frame(0.);
    assert!(rt.find("computer-door").is_none());
    Ok(())
}
