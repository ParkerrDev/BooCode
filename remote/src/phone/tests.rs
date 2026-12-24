use super::*;
use crate::link::{Grant, PAIR};
use reqwest::{Client, StatusCode};

pub(crate) fn client(home: &Home) -> Result<Client> {
    Ok(Client::builder()
        .use_preconfigured_tls(home.tls()?)
        .resolve(NAME, home.reach(true)?)
        .no_proxy()
        .timeout(Duration::from_secs(5))
        .build()?)
}

pub(crate) fn here() -> Vec<String> {
    vec!["127.0.0.1".into()]
}

pub(crate) async fn invited(store: &Store, phones: &Phones, scope: Scope) -> Result<Home> {
    let (store, nudge) = (store.clone(), phones.handle());
    let home = tokio::task::spawn_blocking(move || {
        invitation(&store, scope, here(), Some(&nudge)).map(|(home, _)| home)
    });
    home.await?
}

pub(crate) async fn paired(mut home: Home) -> Result<Home> {
    let body = serde_json::to_vec(&home.claim())?;
    let open = || async {
        let request = client(&home)?
            .post(format!("{}{PAIR}", home.origin()))
            .bearer_auth(&home.secret)
            .header("content-type", "application/json")
            .body(body.clone());
        Ok::<_, anyhow::Error>(request.send().await?)
    };
    let reply = open().await?.error_for_status()?;
    let grant: Grant = serde_json::from_slice(&reply.bytes().await?)?;
    assert_eq!(open().await?.status(), StatusCode::UNAUTHORIZED);
    home.accept(grant)?;
    Ok(home)
}

async fn status(home: &Home, path: &str) -> Result<StatusCode> {
    let request = client(home)?
        .get(format!("{}{path}", home.origin()))
        .bearer_auth(&home.secret);
    Ok(request.send().await?.status())
}

async fn closed(home: &Home) -> bool {
    for _ in 0..100 {
        if status(home, "/v1/workspace").await.is_err() {
            return true;
        }
        sleep(Duration::from_millis(50)).await;
    }
    false
}

pub(crate) fn store() -> Result<(tempfile::TempDir, Store)> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    // Tests run side by side: each takes a port of its own.
    let port = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?
        .local_addr()?
        .port();
    save(&store, &Identity { port, ..fresh()? })?;
    Ok((dir, store))
}

#[tokio::test]
async fn a_phone_pairs_once_and_comes_back_after_a_restart() -> Result<()> {
    let (dir, store) = store()?;
    let phones = Phones::start(&store)?;
    let home = paired(invited(&store, &phones, Scope::View).await?).await?;
    assert_eq!(status(&home, "/v1/workspace").await?, StatusCode::OK);
    assert_eq!(
        status(&home, "/v1/models").await?,
        StatusCode::UNAUTHORIZED,
        "a phone that may only look asked for more"
    );
    drop(phones);
    assert!(closed(&home).await);
    let again = Phones::start(&Store::at(dir.path())?)?;
    again.nudge();
    let mut back = None;
    for _ in 0..100 {
        back = status(&home, "/v1/workspace").await.ok();
        if back.is_some() {
            break;
        }
        sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(back, Some(StatusCode::OK));
    Ok(())
}

#[tokio::test]
async fn turning_access_off_closes_the_port_and_another_process_can_take_it() -> Result<()> {
    let (_dir, store) = store()?;
    let first = Phones::start(&store)?;
    let home = paired(invited(&store, &first, Scope::Control).await?).await?;
    let second = Phones::start(&store)?;
    drop(first);
    let mut served = false;
    for _ in 0..200 {
        second.nudge();
        sleep(Duration::from_millis(50)).await;
        served = matches!(status(&home, "/v1/workspace").await, Ok(StatusCode::OK));
        if served {
            break;
        }
    }
    assert!(served, "the second process did not take over");
    set_door(&store, false)?;
    second.nudge();
    assert!(closed(&home).await);
    assert!(!door(&store)?.on);
    set_door(&store, true)?;
    assert_eq!(door(&store)?.port, home.port);
    Ok(())
}

#[test]
fn a_code_round_trips_and_only_its_own_certificate_is_trusted() -> Result<()> {
    let identity = fresh()?;
    let home = Home {
        scope: Scope::Control,
        workspace: "a".repeat(32),
        secret: "b".repeat(64),
        port: identity.port,
        certificate: identity.certificate,
        name: "strixy".into(),
        addresses: vec!["192.168.1.4".into(), "strixy.local".into()],
    };
    let raw = home.encode();
    assert!(Home::parse(&raw, false)? == home);
    assert!(Home::parse(&raw.replace("192.168.1.4", "8.8.8.8"), false).is_err());
    let code = qr::render(&raw, home.scope)?;
    assert!(code.side < 110, "too fine to scan: {}", code.side);
    Ok(())
}

#[test]
fn a_code_names_the_home_network_even_behind_an_exit_node() {
    let at = |name: &str, ip: [u8; 4]| (name.to_owned(), Ipv4Addr::from(ip));
    let all = [
        at("lo", [127, 0, 0, 1]),
        at("tailscale0", [100, 105, 1, 3]),
        at("docker0", [172, 17, 0, 1]),
        at("br-8683839cb7e4", [172, 19, 0, 1]),
        at("eth0", [8, 8, 8, 8]),
        at("wlo1", [192, 168, 1, 197]),
    ];
    assert_eq!(sorted(all.into_iter()), ["192.168.1.197", "100.105.1.3"]);
    let many = (1..20).map(|n| at("en0", [10, 0, 0, n]));
    assert_eq!(sorted(many).len(), ADDRESSES - 1);
}
