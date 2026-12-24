use super::*;
use crate::sync::{Peer, Resolve};
use omarchycode::Settings;
use tokio::task::JoinHandle;

async fn gateway(store: &Store, lose: bool) -> Result<(Peer, JoinHandle<std::io::Result<()>>)> {
    let mut access = Access::from_file(&store.directory().join("key"))?;
    access.sync = true;
    let mut app = router(store.clone(), access, std::sync::Arc::default());
    if lose {
        app = app.layer(axum::middleware::from_fn_with_state(
            DropOnce::default(),
            drop_saved_preferences,
        ));
    }
    let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).await?;
    let peer = Peer::new(
        &format!("http://{}", listener.local_addr()?),
        &format!("Bearer {}", "a".repeat(64)),
    )?;
    let host = tokio::spawn(async move { axum::serve(listener, app).await });
    Ok((peer, host))
}

fn fixture_pair() -> Result<(TempDir, Store, Store)> {
    let root = tempfile::tempdir()?;
    let local = Store::at(root.path().join("local"))?;
    let other = Store::at(root.path().join("remote"))?;
    for store in [&local, &other] {
        write_fixture(store.directory())?;
    }
    Ok((root, local, other))
}

fn edit(store: &Store, task: impl FnOnce(&mut omarchycode::interface::Interface)) -> Result<()> {
    let mut ui = store.interface()?;
    task(&mut ui.value);
    store.save_interface(ui.revision, &ui.value)?;
    Ok(())
}

fn theme(store: &Store, name: &str) -> Result<()> {
    store.save_settings(&Settings {
        theme: name.into(),
        provider: None,
    })?;
    Ok(())
}

#[tokio::test]
async fn retry_after_remote_commit_never_resurrects_a_deleted_favorite() -> Result<()> {
    let (_root, local, remote) = fixture_pair()?;
    let (first, task) = gateway(&remote, true).await?;
    let key = ("Echo".to_owned(), "removed".to_owned());
    theme(&local, "dark")?;
    edit(&local, |ui| {
        ui.models.favorites.insert(key.clone());
    })?;
    edit(&remote, |ui| ui.compact = true)?;
    assert!(first.sync(&local, Resolve::Stop).await.is_err());
    assert!(remote.interface()?.value.models.favorites.contains(&key));
    assert_eq!(remote.settings()?.theme, "dark");
    task.abort();
    theme(&remote, "black")?;
    edit(&remote, |ui| ui.models.favorites.clear())?;
    edit(&local, |ui| ui.chat.plain = true)?;
    let (retry, fallback) = gateway(&remote, false).await?;
    let reopened = Store::at(local.directory())?;
    retry.sync(&reopened, Resolve::Stop).await?;
    let end = local.interface()?;
    assert!(end.value.models.favorites.is_empty());
    assert!(end.value.compact && end.value.chat.plain);
    assert_eq!(remote.interface()?.value, end.value);
    assert_eq!(remote.settings()?.theme, "black");
    assert_eq!(remote.settings()?, local.settings()?);
    retry.sync(&reopened, Resolve::Stop).await?;
    assert_eq!(local.interface()?, end);
    fallback.abort();
    Ok(())
}

async fn review(peer: &Peer, local: &Store, choice: Resolve) -> Result<crate::Conflict> {
    peer.sync(local, choice)
        .await
        .err()
        .context("expected a field conflict")?
        .downcast::<crate::Conflict>()
}

#[tokio::test]
async fn reviewed_choices_apply_to_one_field_and_one_pair_of_snapshots() -> Result<()> {
    let (_root, local, remote) = fixture_pair()?;
    let (peer, host) = gateway(&remote, false).await?;
    theme(&local, "dark")?;
    theme(&remote, "light")?;
    for (store, model) in [(&local, "first"), (&remote, "second")] {
        edit(store, |ui| {
            ui.models.order.push(("Echo".into(), model.into()));
        })?;
    }
    let conflict = review(&peer, &local, Resolve::Stop).await?;
    assert_eq!(conflict.0, "model order");
    assert_eq!(conflict.values(), ("1. Echo / first", "1. Echo / second"));
    let keep = conflict.choose(true);
    let next = review(&peer, &local, keep).await?;
    assert_eq!(next.values(), ("dark", "light"));
    let before = remote.interface()?;
    assert_eq!(
        before
            .value
            .models
            .order
            .first()
            .context("missing model")?
            .1,
        "second"
    );
    theme(&remote, "system")?;
    assert!(peer.sync(&local, next.choose(false)).await.is_err());
    assert_eq!(local.settings()?.theme, "dark");
    assert_eq!(remote.interface()?, before);
    let retry = review(&peer, &local, Resolve::Stop).await?;
    let retry = review(&peer, &local, retry.choose(true)).await?;
    peer.sync(&local, retry.choose(false)).await?;
    assert_eq!(local.settings()?.theme, "system");
    assert_eq!(remote.interface()?.value, local.interface()?.value);
    assert_eq!(
        remote
            .interface()?
            .value
            .models
            .order
            .first()
            .context("missing model")?
            .1,
        "first"
    );
    host.abort();
    Ok(())
}

#[test]
fn a_missing_request_can_be_retired_and_cannot_arrive_late() -> Result<()> {
    use omarchycode::interface::receipt::{Commit, Side, Stamp};
    let (_root, _local, remote) = fixture_pair()?;
    let side = Side::Receiver;
    let stamp = Stamp {
        pair: [7; 32],
        previous: [0; 16],
        request: [1; 16],
    };
    let change = Commit {
        side,
        stamp,
        accepted_provider: true,
    };
    let current = remote.settings()?;
    let next = Settings {
        theme: "system".into(),
        provider: None,
    };
    assert_eq!(remote.settle_preferences(side, stamp)?, None);
    assert_eq!(remote.settle_preferences(side, stamp)?, None);
    assert!(
        remote
            .commit_preferences(&current, &next, None, change)
            .is_err()
    );
    assert_eq!(remote.settings()?, current);
    let second = Stamp {
        previous: stamp.request,
        request: [2; 16],
        ..stamp
    };
    let commit = Commit {
        stamp: second,
        accepted_provider: false,
        ..change
    };
    assert!(!remote.commit_preferences(&next, &current, None, commit)?);
    assert!(remote.commit_preferences(&current, &next, None, commit)?);
    assert_eq!(remote.settle_preferences(side, second)?, Some(false));
    assert!(remote.settle_preferences(side, stamp).is_err());
    assert!(
        remote
            .commit_preferences(&next, &current, None, change)
            .is_err()
    );
    assert_eq!(remote.settings()?, next);
    Ok(())
}

#[tokio::test]
async fn a_recovered_checkpoint_keeps_new_local_values_after_a_second_interruption() -> Result<()> {
    let (_root, local, remote) = fixture_pair()?;
    let (peer, host) = gateway(&remote, true).await?;
    theme(&remote, "dark")?;
    edit(&remote, |ui| ui.compact = true)?;
    assert!(peer.sync(&local, Resolve::Stop).await.is_err());
    let journal = fs::read_dir(local.directory())?
        .take(64)
        .flatten()
        .map(|entry| entry.path())
        .find(|p| p.extension().is_some_and(|x| x == "pending"))
        .context("missing journal")?;
    let content = fs::read(&journal)?;
    let checkpoint = journal.with_extension("interface");
    let new_key = ("Echo".to_owned(), "new-local".to_owned());
    edit(&local, |ui| {
        ui.models.favorites.insert(new_key.clone());
    })?;
    fs::create_dir(&checkpoint)?;
    assert!(peer.sync(&local, Resolve::Stop).await.is_err());
    assert_eq!(fs::read(&journal)?, content);
    assert!(local.interface()?.value.compact);
    assert!(local.interface()?.value.models.favorites.contains(&new_key));
    fs::remove_dir(checkpoint)?;
    theme(&local, "black")?;
    edit(&local, |ui| ui.compact = false)?;
    peer.sync(&local, Resolve::Stop).await?;
    assert!(!journal.exists());
    assert_eq!(local.settings()?.theme, "black");
    assert_eq!(remote.settings()?, local.settings()?);
    assert!(!remote.interface()?.value.compact);
    assert!(
        remote
            .interface()?
            .value
            .models
            .favorites
            .contains(&new_key)
    );
    host.abort();
    Ok(())
}

#[tokio::test]
async fn recovery_skips_a_provider_disabled_during_the_interruption() -> Result<()> {
    let (_root, local, remote) = fixture_pair()?;
    fs::write(
        local.directory().join("providers.json"),
        r#"[{"name":"Echo","command":"cat"},{"name":"Other","command":"cat"}]"#,
    )?;
    remote.save_settings(&Settings {
        theme: "dark".into(),
        provider: Some("Echo".into()),
    })?;
    let (peer, host) = gateway(&remote, true).await?;
    assert!(peer.sync(&local, Resolve::Stop).await.is_err());
    local.set_enabled("Echo", false)?;
    let retry = peer.sync(&local, Resolve::Stop).await?;
    assert!(retry.provider_skipped);
    let recovered = local.settings()?;
    assert_eq!(recovered.theme, "dark");
    assert_eq!(recovered.provider, None);
    assert_eq!(remote.settings()?.provider.as_deref(), Some("Echo"));
    assert!(local.profiles()?.iter().all(|p| p.name != "Echo"));
    local.set_enabled("Echo", true)?;
    peer.sync(&local, Resolve::Stop).await?;
    assert_eq!(remote.settings()?, local.settings()?);
    assert_eq!(local.settings()?.provider.as_deref(), Some("Echo"));
    local.set_enabled("Echo", false)?;
    remote.save_settings(&Settings {
        theme: "black".into(),
        provider: Some("Echo".into()),
    })?;
    peer.sync(&local, Resolve::Stop).await?;
    assert_eq!(local.settings()?.theme, "black");
    assert!(local.profiles()?.iter().all(|p| p.name != "Echo"));
    host.abort();
    Ok(())
}
