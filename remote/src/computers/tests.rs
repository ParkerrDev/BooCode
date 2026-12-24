use super::*;
use crate::{
    Phones, Report, Resolve,
    home::{Home, INTRODUCE, MEET},
    phone::tests::{client, invited, paired, store},
};
use serde::de::DeserializeOwned;

/// A computer a phone controls.
struct Desk {
    _dir: tempfile::TempDir,
    store: Store,
    _phones: Phones,
    home: Home,
}

async fn desk() -> Result<Desk> {
    let (dir, store) = store()?;
    let phones = Phones::start(&store)?;
    let home = paired(invited(&store, &phones, Scope::Control).await?).await?;
    Ok(Desk {
        _dir: dir,
        store,
        _phones: phones,
        home,
    })
}

impl Desk {
    async fn ask<T: DeserializeOwned>(&self, path: &str, body: &str) -> Result<T> {
        let home = self.home.clone();
        let http = tokio::task::spawn_blocking(move || client(&home)).await??;
        let reply = http
            .post(format!("{}{path}", self.home.origin()))
            .bearer_auth(&self.home.secret)
            .header("content-type", "application/json")
            .body(serde_json::to_vec(body)?)
            .send()
            .await?
            .error_for_status()?;
        Ok(serde_json::from_slice(&reply.bytes().await?)?)
    }

    fn list(&self) -> Result<Vec<Computer>> {
        computers(self.store.directory())
    }

    async fn sync(&self) -> Result<Report> {
        let path = self.list()?.first().context("no computer")?.path.clone();
        let store = self.store.clone();
        tokio::task::spawn_blocking(move || {
            let profile = SyncProfile::inspect(&path)?;
            assert!(profile.reach()?);
            profile.exchange(&store, Resolve::Stop)
        })
        .await?
    }
}

#[tokio::test]
async fn a_phone_introduces_two_computers_and_they_sync() -> Result<()> {
    let (one, two) = (desk().await?, desk().await?);
    one.store.import_prompts(&["Written on one".into()])?;
    two.store.import_prompts(&["Written on two".into()])?;
    let code: Option<String> = one.ask(INTRODUCE, &two.home.workspace).await?;
    let code = code.context("no code")?;
    two.ask::<()>(MEET, &code).await?;
    let list = two.list()?;
    let [met] = list.as_slice() else {
        anyhow::bail!("expected one computer")
    };
    assert!(met.auto && met.id == one.home.workspace && met.name == one.home.name);
    assert_eq!(met.path.metadata()?.permissions().mode() & 0o777, 0o600);
    let report = two.sync().await?;
    assert_eq!((report.imported, report.exported), (1, 1));
    assert_eq!(one.store.prompts("")?.len(), 2);

    // The one that keeps the pairing says so, and a second code changes nothing.
    let again: Option<String> = two.ask(INTRODUCE, &one.home.workspace).await?;
    assert_eq!(again, None);
    let more: Option<String> = one.ask(INTRODUCE, &two.home.workspace).await?;
    two.ask::<()>(MEET, &more.context("no code")?).await?;
    assert_eq!(two.list()?, list);
    let scopes = |store: &Store| -> Result<Vec<String>> {
        Ok(crate::devices(store)?.into_iter().map(|d| d.1).collect())
    };
    assert_eq!(scopes(&one.store)?, ["sync", "control"]);
    Ok(())
}

#[tokio::test]
async fn only_a_phone_in_control_makes_introductions() -> Result<()> {
    let (_dir, store) = store()?;
    let phones = Phones::start(&store)?;
    let home = paired(invited(&store, &phones, Scope::View).await?).await?;
    let watcher = Desk {
        _dir: tempfile::tempdir()?,
        store: store.clone(),
        _phones: phones,
        home,
    };
    assert!(
        watcher
            .ask::<Option<String>>(INTRODUCE, &"a".repeat(32))
            .await
            .is_err()
    );
    assert!(
        watcher
            .ask::<()>(MEET, "boocode://pair#3~no")
            .await
            .is_err()
    );
    assert_eq!(watcher.list()?, []);
    Ok(())
}

#[tokio::test]
async fn a_code_for_a_computer_leaves_the_phones_code_alone() -> Result<()> {
    let (_dir, store) = store()?;
    let phones = Phones::start(&store)?;
    let phone = invited(&store, &phones, Scope::Control).await?;
    let _computer = invited(&store, &phones, Scope::Sync).await?;
    assert_eq!(paired(phone).await?.scope, Scope::Control);
    Ok(())
}

#[test]
fn pairing_again_keeps_the_name_and_returns_the_old_file() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let known = Computer {
        id: "one".into(),
        path: "old".into(),
        name: "Desk".into(),
        auto: true,
        ..Computer::default()
    };
    assert_eq!(add_computer(dir.path(), known.clone())?, None);
    let next = Computer {
        path: "new".into(),
        name: "desk-7".into(),
        auto: false,
        ..known.clone()
    };
    assert_eq!(add_computer(dir.path(), next)?, Some("old".into()));
    let path = PathBuf::from("new");
    assert_eq!(computers(dir.path())?, [Computer { path, ..known }]);
    Ok(())
}

#[test]
fn addresses_read_as_names() {
    assert_eq!(name_of("https://desk.local"), "desk");
    assert_eq!(name_of("http://127.0.0.1:4000"), "127.0.0.1");
}
