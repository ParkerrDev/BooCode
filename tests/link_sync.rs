use anyhow::Result;
use omarchycode::Store;
use rusqlite::{Connection, params};

const ONE: &str = "https://github.com/owner/demo/pull/1";
const TWO: &str = "https://github.com/owner/demo/issues/2";
const THREE: &str = "https://github.com/owner/demo/pull/3";
const FOUR: &str = "https://github.com/owner/demo/pull/4";

struct Pair {
    host: Store,
    client: Store,
    peer: String,
    channel: String,
    _dir: tempfile::TempDir,
}

fn seed(store: &Store, url: &str) -> Result<()> {
    Connection::open(store.directory().join("state.db"))?.execute(
        "INSERT INTO github_links(thread,url,title) VALUES(1,?,'private title')",
        [url],
    )?;
    Ok(())
}

fn links(store: &Store) -> Result<Vec<String>> {
    let mut urls: Vec<_> = store.github_links(1)?.into_iter().map(|l| l.url).collect();
    urls.sort();
    Ok(urls)
}

impl Pair {
    fn new() -> Result<Self> {
        let dir = tempfile::tempdir()?;
        let host = Store::at(dir.path().join("host"))?;
        let client = Store::at(dir.path().join("client"))?;
        for store in [&host, &client] {
            std::fs::write(
                store.directory().join("providers.json"),
                r#"[{"name":"Local","command":"cat"}]"#,
            )?;
            store.thread(1, "Local", None)?;
        }
        let peer = "b".repeat(64);
        let channel = host.offer_links(1, 5, &peer)?;
        client.join_links(1, &peer, &channel)?;
        Ok(Self {
            host,
            client,
            peer,
            channel,
            _dir: dir,
        })
    }

    fn sync(&self) -> Result<()> {
        let p = self.client.propose_links(&self.peer, &self.channel)?;
        let receipt = self.host.exchange_links(&self.peer, &p)?;
        self.client.accept_links(&self.peer, &receipt)?;
        Ok(())
    }
}

#[test]
fn lost_response_preserves_both_sides_later_edits_and_cannot_reinstate_removed_links() -> Result<()>
{
    let pair = Pair::new()?;
    let (host, client, peer) = (&pair.host, &pair.client, &pair.peer);
    seed(host, ONE)?;
    seed(client, TWO)?;
    let sent = client.propose_links(peer, &pair.channel)?;
    let first = host.exchange_links(peer, &sent)?;
    assert_eq!(links(host)?, [TWO, ONE]);
    host.github_link(1, ONE, false)?;
    seed(host, THREE)?;
    client.github_link(1, TWO, false)?;
    seed(client, FOUR)?;
    let reopened = Store::at(client.directory())?;
    let retry = reopened.propose_links(peer, &pair.channel)?;
    assert_eq!(retry, sent);
    let receipt = host.exchange_links(peer, &retry)?;
    assert_eq!(receipt.urls, first.urls);
    assert_eq!(links(host)?, [TWO, THREE]);
    reopened.accept_links(peer, &receipt)?;
    assert_eq!(links(client)?, [ONE, FOUR]);
    assert!(client.accept_links(peer, &first).is_err());
    pair.sync()?;
    pair.sync()?;
    assert_eq!(links(host)?, [THREE, FOUR]);
    assert_eq!(links(host)?, links(client)?);
    assert!(host.exchange_links(peer, &sent).is_err());
    Ok(())
}

#[test]
fn grants_validate_urls_scope_rounds_and_delayed_replies_before_mutating() -> Result<()> {
    let pair = Pair::new()?;
    let (host, client, peer) = (&pair.host, &pair.client, &pair.peer);
    seed(client, ONE)?;
    let p = client.propose_links(peer, &pair.channel)?;
    let foreign = "c".repeat(64);
    assert!(host.exchange_links(&foreign, &p).is_err());
    assert!(host.propose_links(peer, &pair.channel).is_err());
    let mut forged = p.clone();
    forged.round = 3;
    assert!(host.exchange_links(peer, &forged).is_err());
    for raw in [
        "https://github.com.invalid/owner/demo/pull/1",
        "file:///tmp/key",
        "https://github.com/Owner/demo/issues/04",
        ONE,
    ] {
        forged = p.clone();
        forged.urls.push(raw.into());
        assert!(host.exchange_links(peer, &forged).is_err());
        assert_eq!(links(host)?, Vec::<String>::new());
    }
    let mut receipt = host.exchange_links(peer, &p)?;
    forged = p.clone();
    forged.urls.clear();
    assert!(host.exchange_links(peer, &forged).is_err());
    let stale = receipt.clone();
    receipt.ticket = "0".into();
    assert!(client.accept_links(peer, &receipt).is_err());
    client.stop_links(&pair.channel)?;
    assert!(client.accept_links(peer, &stale).is_err());
    host.revoke_links(peer)?;
    assert!(host.exchange_links(peer, &p).is_err());
    assert_eq!(links(host)?, [ONE]);
    Ok(())
}

#[test]
fn combined_list_limit_rolls_back_the_whole_exchange() -> Result<()> {
    let pair = Pair::new()?;
    let db = Connection::open(pair.host.directory().join("state.db"))?;
    for n in 1..=256 {
        db.execute(
            "INSERT INTO github_links(thread,url,title) VALUES(1,?,'item')",
            params![format!("https://github.com/other/project/pull/{n}")],
        )?;
    }
    seed(&pair.client, ONE)?;
    assert!(pair.sync().is_err());
    assert_eq!(links(&pair.host)?.len(), 256);
    assert_eq!(links(&pair.client)?, [ONE]);
    pair.host
        .github_link(1, "https://github.com/other/project/pull/2", false)?;
    pair.sync()?;
    assert_eq!(links(&pair.host)?.len(), 256);
    assert_eq!(links(&pair.host)?, links(&pair.client)?);
    Ok(())
}
