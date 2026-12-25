//! What becomes of a message when the network goes away under it.
use super::*;
use std::{
    io::{Read as _, Write as _},
    net::{Shutdown, TcpListener, TcpStream},
    sync::{Arc, atomic::AtomicU32},
};

/// A network between two computers that can be cut.
#[derive(Clone, Default)]
struct Wire {
    port: u16,
    /// Nothing gets through.
    off: Arc<AtomicBool>,
    /// Answers take a while.
    slow: Arc<AtomicBool>,
    /// Goes up when what is open breaks off.
    cuts: Arc<AtomicU32>,
}

impl Wire {
    fn to(port: u16) -> Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let wire = Self {
            port: listener.local_addr()?.port(),
            ..Self::default()
        };
        let own = wire.clone();
        std::thread::spawn(move || {
            for client in listener.incoming().take(4096).flatten() {
                if own.off.load(Ordering::Acquire) {
                    continue;
                }
                if let Ok(server) = TcpStream::connect(("127.0.0.1", port)) {
                    let _joined = own.join(&client, &server);
                }
            }
        });
        Ok(wire)
    }

    fn join(&self, client: &TcpStream, server: &TcpStream) -> Result<()> {
        let (mut ask, mut to) = (client.try_clone()?, server.try_clone()?);
        std::thread::spawn(move || {
            let _count = std::io::copy(&mut ask, &mut to);
            let _done = to.shutdown(Shutdown::Both);
        });
        let (mut answer, mut back) = (server.try_clone()?, client.try_clone()?);
        let (wire, born) = (self.clone(), self.cuts.load(Ordering::Acquire));
        std::thread::spawn(move || {
            let mut data = vec![0_u8; 65536];
            while let Ok(count @ 1..) = answer.read(&mut data) {
                if wire.slow.load(Ordering::Acquire) {
                    std::thread::sleep(Duration::from_millis(150));
                }
                let whole = wire.cuts.load(Ordering::Acquire) == born;
                let sent = data.get(..count).filter(|_| whole);
                if sent.is_none_or(|d| back.write_all(d).is_err()) {
                    break;
                }
            }
            let _done = (
                back.shutdown(Shutdown::Both),
                answer.shutdown(Shutdown::Both),
            );
        });
        Ok(())
    }

    fn cut(&self, off: bool) {
        self.off.store(off, Ordering::Release);
        self.cuts.fetch_add(1, Ordering::AcqRel);
        self.slow.store(false, Ordering::Release);
    }

    /// Cuts once the message is there, before anybody hears so.
    fn cut_after(&self, host: &Store, thread: i64, off: bool) {
        let (wire, store) = (self.clone(), host.clone());
        self.slow.store(true, Ordering::Release);
        std::thread::spawn(move || {
            for _ in 0..4000 {
                if store.messages(thread).is_ok_and(|m| !m.is_empty()) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(3));
            }
            wire.cut(off);
        });
    }
}

fn over(host: &Desk, guest: &Desk) -> Result<(Computer, SyncProfile, Wire)> {
    let nudge = host.phones.handle();
    let (mut home, _) = invitation(&host.store, Scope::Sync, here(), Some(&nudge))?;
    let wire = Wire::to(home.port)?;
    home.port = wire.port;
    let met = join_computer(&guest.store, &home.encode())?;
    let profile = SyncProfile::inspect(&met.path)?;
    Ok((met, profile, wire))
}

#[test]
fn a_message_whose_answer_was_lost_is_found_there() -> Result<()> {
    for files in [Vec::new(), vec![("notes.txt".into(), b"Lamp".to_vec())]] {
        let (host, guest) = (desk(ECHO)?, desk(ECHO)?);
        let (_, profile, wire) = over(&host, &guest)?;
        let far = profile.visit()?;
        let there = host.store.thread(1, "Echo", None)?;
        let page = far.page(there, 0)?;
        let mut sent = errand("Pay the invoice");
        sent.files = files;
        wire.cut_after(&host.store, there, false);
        far.deliver(there, &sent, &page, &mut |_| ())?;
        assert_eq!(sent.way.stand(), Stand::Arrived);
    }
    Ok(())
}

#[test]
fn nobody_says_a_message_was_not_sent_when_it_may_be_there() -> Result<()> {
    let (host, guest) = (desk(ECHO)?, desk(ECHO)?);
    let (met, profile, wire) = over(&host, &guest)?;
    let far = profile.visit()?;
    let there = host.store.thread(1, "Echo", None)?;
    let here = copy(&guest, &met.id, there)?;
    let page = far.page(there, 0)?;
    let sent = errand("Pay the invoice");
    wire.cut_after(&host.store, there, true);
    let Err(error) = far.deliver(there, &sent, &page, &mut |_| ()) else {
        anyhow::bail!("nothing got through")
    };
    let unsure = error.downcast_ref::<Unsure>().context("it was sure")?;
    assert_eq!((unsure.after, sent.way.stand()), (0, Stand::Sending));
    assert!(!sent.way.hold(), "it left already");
    // Back on the network the copy shows that it did arrive.
    wire.cut(false);
    profile.visit()?.follow(&guest.store, here)?;
    let found = guest.store.arrived(here, unsure.after, &sent.prompt)?;
    assert!(found && said(&host.store, there)?.len() == 2);
    Ok(())
}

#[test]
fn a_message_that_never_left_comes_back() -> Result<()> {
    let (host, guest) = (desk(ECHO)?, desk(ECHO)?);
    let (met, profile, wire) = over(&host, &guest)?;
    let far = profile.visit()?;
    let there = host.store.thread(1, "Echo", None)?;
    let here = copy(&guest, &met.id, there)?;
    let page = far.page(there, 0)?;
    // It cannot connect, or there is no such thread any more.
    for gone in [false, true] {
        wire.cut(!gone);
        if gone {
            host.store.delete_thread(there)?;
        }
        let sent = errand("Pay the invoice");
        let error = far.deliver(there, &sent, &page, &mut |_| ());
        assert!(error.is_err_and(|e| !e.is::<Unsure>()), "gone: {gone}");
        assert_eq!(sent.way.stand(), Stand::Here);
    }
    // The window took it back before it left.
    let kept = errand("Pay the invoice");
    assert!(kept.way.hold());
    let ended = far.converse((&guest.store, here), Some(&kept), Wish::default, |_| ());
    assert!(ended.is_err() && kept.way.stand() == Stand::Here);
    Ok(())
}

#[test]
fn an_answer_that_arrived_is_no_failure_when_contact_ends() -> Result<()> {
    let (host, guest) = (desk(ECHO)?, desk(ECHO)?);
    let (met, profile, wire) = over(&host, &guest)?;
    let far = profile.visit()?;
    let there = host.store.thread(1, "Echo", None)?;
    let here = copy(&guest, &met.id, there)?;
    let sent = errand("Pay the invoice");
    let store = (&guest.store, here);
    let ended = far.converse(store, Some(&sent), Wish::default, |h| {
        let whole = said(&guest.store, here).is_ok_and(|s| s.len() == 2);
        if matches!(h, Heard::Copied) && whole {
            wire.cut(true);
        }
    });
    let lost = ended.is_err_and(|e| !e.to_string().contains("Lost contact"));
    assert!(!lost, "the look at its name failed the turn");
    assert_eq!(sent.way.stand(), Stand::Arrived);
    Ok(())
}
