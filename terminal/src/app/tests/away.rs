//! Messages to another computer when the network goes away under them. One
//! that may be there is never sent again by itself and never a draft again.
use super::*;
use omarchycode::{
    away::{Guest, Origin},
    seat::Doubt,
};
use omarchycode_remote::{Phones, Stand, add_computer, invite_phone, join_computer};
use std::{
    io::{Read as _, Write as _},
    net::{Shutdown, TcpListener, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
};

/// A network that can be cut.
#[derive(Clone, Default)]
struct Wire {
    port: u16,
    /// Nothing gets through.
    off: Arc<AtomicBool>,
    /// Goes up when what is open breaks off.
    cuts: Arc<AtomicU32>,
    /// Answers take a while.
    slow: Arc<AtomicBool>,
}

impl Wire {
    /// At the same private address as the other computer, since a pairing
    /// takes no other.
    fn to(address: &str, port: u16) -> Result<Self> {
        let listener = TcpListener::bind((address, 0))?;
        let wire = Self {
            port: listener.local_addr()?.port(),
            ..Self::default()
        };
        let own = wire.clone();
        let host = (address.to_owned(), port);
        std::thread::spawn(move || {
            for client in listener.incoming().take(4096).flatten() {
                if own.off.load(Ordering::Acquire) {
                    continue;
                }
                if let Ok(server) = TcpStream::connect(&host) {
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
    fn cut_after(&self, dir: &Path, thread: i64, off: bool) -> Result<()> {
        let (wire, store) = (self.clone(), Store::at(dir)?);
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
        Ok(())
    }
}

/// Two paired computers, and a thread of one that is open on the other.
struct Pair {
    host: tempfile::TempDir,
    here: tempfile::TempDir,
    store: Store,
    there: i64,
    copy: i64,
    wire: Wire,
    _phones: Phones,
}

fn pair() -> Result<Pair> {
    let (host, here) = (folder()?, folder()?);
    let store = Store::at(host.path())?;
    let phones = Phones::start(&store)?;
    let there = store.thread(1, "East", None)?;
    let code = invite_phone(&store, "sync", Some(&phones.handle()))?;
    let guest = Store::at(here.path())?;
    let met = join_computer(&guest, &code.text)?;
    let mut profile: serde_json::Value = serde_json::from_slice(&std::fs::read(&met.path)?)?;
    let port = profile.get("port").and_then(serde_json::Value::as_u64);
    let near = profile.pointer("/addresses/0").and_then(|a| a.as_str());
    let near = near.context("no private address")?.to_owned();
    let wire = Wire::to(&near, u16::try_from(port.context("no port")?)?)?;
    let all = profile.as_object_mut().context("no profile")?;
    all.insert("port".into(), wire.port.into());
    all.insert("addresses".into(), vec![near].into());
    std::fs::write(&met.path, serde_json::to_vec(&profile)?)?;
    let device = met.id.clone();
    add_computer(guest.directory(), met)?;
    let about = Guest {
        title: "Pay".into(),
        project: "House".into(),
        provider: "East".into(),
        loose: false,
    };
    let at = Origin {
        device,
        thread: there,
    };
    let copy = guest.open_copy(&at, &about)?;
    Ok(Pair {
        host,
        here,
        store,
        there,
        copy,
        wire,
        _phones: phones,
    })
}

impl Pair {
    fn open(&self) -> Result<Rig> {
        Rig::open(self.here.path(), &self.copy.to_string())
    }

    fn said(&self) -> Result<Vec<(String, String)>> {
        messages(&self.store, self.there)
    }
}

fn stand(app: &App) -> Option<Stand> {
    let slot = app.slots.first()?;
    let (way, _) = slot.live.as_ref()?.away.as_ref()?;
    Some(way.stand())
}

const PAY: &str = "Pay the invoice";

#[test]
fn a_message_that_cannot_leave_comes_back_to_the_box() -> Result<()> {
    let pair = pair()?;
    let mut rig = pair.open()?;
    pair.wire.cut(true);
    rig.write(PAY)?;
    rig.idle()?;
    assert_eq!((rig.draft().as_str(), rig.waiting().len()), (PAY, 0));
    assert_eq!(pair.said()?.len(), 0);
    // Another try with the network back is the only message there.
    pair.wire.cut(false);
    rig.press(KeyCode::Enter, NONE)?;
    rig.sees("finished Pay the invoice")?;
    rig.idle()?;
    assert!(rig.draft().is_empty() && rig.waiting().is_empty());
    assert_eq!(pair.said()?.len(), 2);
    assert_eq!(calls(pair.host.path()), [PAY]);
    Ok(())
}

#[test]
fn a_message_whose_answer_was_lost_is_found_and_not_sent_twice() -> Result<()> {
    let pair = pair()?;
    let mut rig = pair.open()?;
    pair.wire.cut_after(pair.host.path(), pair.there, false)?;
    rig.write(PAY)?;
    rig.sees("finished Pay the invoice")?;
    rig.idle()?;
    assert!(rig.draft().is_empty() && rig.waiting().is_empty());
    assert_eq!(calls(pair.host.path()), [PAY]);
    Ok(())
}

#[test]
fn a_message_that_may_be_there_waits_and_leaves_once_it_is_found() -> Result<()> {
    let pair = pair()?;
    let mut rig = pair.open()?;
    pair.wire.cut_after(pair.host.path(), pair.there, true)?;
    rig.write(PAY)?;
    rig.until("it left", |app| stand(app) == Some(Stand::Sending))?;
    let slot = rig.slot()?;
    let pane = rig.app.view.screen.panes.first().context("pane")?;
    let kept = slot.unsent(pane).queue;
    let first = kept.first().context("on disk")?;
    assert!(first.doubt.is_some(), "a crash now would send it again");
    // Nobody answers for as long as it looks for it.
    let start = Instant::now();
    while rig.slot()?.outbox.is_empty() {
        ensure!(start.elapsed() < Duration::from_secs(50), "{}", rig.text());
        rig.turn();
    }
    assert!(rig.draft().is_empty(), "it came back to the box");
    let text = rig.text();
    assert!(text.contains("Unsure   Pay the invoice"), "{text}");
    assert!(
        text.contains("It may have arrived on ") && text.contains("Send again"),
        "{text}"
    );
    // Neither the queue key nor opening it for a change sends it.
    assert!(rig.press(KeyCode::Char('h'), ALT).is_err());
    let edit = Act::Queued {
        at: 0,
        what: Waiting::Edit,
    };
    assert!(rig.app.act(edit).is_err() && rig.draft().is_empty());
    // Back on the network it turns out to be there.
    pair.wire.cut(false);
    rig.app.far.look_again(pair.copy);
    rig.until("it is found", |app| {
        app.slots.first().is_some_and(|s| s.outbox.is_empty())
    })?;
    rig.sees("finished Pay the invoice")?;
    assert_eq!(calls(pair.host.path()), [PAY]);
    Ok(())
}

/// As it lies on disk when nobody could tell.
fn doubtful(pair: &Pair) -> Result<()> {
    let store = Store::at(pair.here.path())?;
    let seat = store.sit(omarchycode::seat::Place::Thread(pair.copy))?;
    let item = omarchycode::seat::Waiting {
        prompt: PAY.into(),
        doubt: Some(Doubt {
            after: 0,
            why: "It could not be reached.".into(),
        }),
        ..Default::default()
    };
    seat.context("taken")?.save(&omarchycode::seat::Unsent {
        queue: vec![item],
        ..Default::default()
    })?;
    Ok(())
}

#[test]
fn only_the_person_sends_it_again() -> Result<()> {
    let pair = pair()?;
    doubtful(&pair)?;
    let mut rig = pair.open()?;
    rig.sees("Send again")?;
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(600) {
        rig.turn();
    }
    assert!(pair.said()?.is_empty() && rig.waiting() == [PAY]);
    // Another message goes past it.
    rig.write("Water the ferns")?;
    rig.sees("finished Water the ferns")?;
    rig.idle()?;
    assert_eq!(rig.waiting(), [PAY]);
    rig.app.act(Act::Queued {
        at: 0,
        what: Waiting::Now,
    })?;
    rig.sees("finished Pay the invoice")?;
    rig.idle()?;
    assert!(rig.waiting().is_empty() && rig.draft().is_empty());
    assert_eq!(calls(pair.host.path()), ["Water the ferns", PAY]);
    Ok(())
}

#[test]
fn one_that_did_arrive_leaves_the_queue_by_itself() -> Result<()> {
    let pair = pair()?;
    let quiet = AtomicBool::new(false);
    pair.store.run(pair.there, PAY, &quiet, |_| {})?;
    doubtful(&pair)?;
    let mut rig = pair.open()?;
    rig.until("it is found", |app| {
        app.slots.first().is_some_and(|s| s.outbox.is_empty())
    })?;
    assert!(rig.draft().is_empty() && calls(pair.host.path()) == [PAY]);
    Ok(())
}

#[test]
fn quitting_waits_a_moment_and_keeps_the_rest() -> Result<()> {
    let pair = pair()?;
    let mut rig = pair.open()?;
    rig.write(PAY)?;
    rig.quit()?;
    let arrived = pair.said()?.iter().any(|(_, body)| body == PAY);
    let mut rig = pair.open()?;
    // It arrived, or it is in the box again. It is never both or neither.
    assert_eq!(rig.draft(), if arrived { "" } else { PAY });
    rig.sees(PAY)?;

    // With the answer lost it stays in sight as what it is.
    drop(rig);
    let pair = self::pair()?;
    let mut rig = pair.open()?;
    pair.wire.cut_after(pair.host.path(), pair.there, true)?;
    rig.write(PAY)?;
    rig.until("it left", |app| stand(app) == Some(Stand::Sending))?;
    let start = Instant::now();
    rig.quit()?;
    let took = start.elapsed();
    assert!(took < Duration::from_secs(5), "{took:?}");
    let left = Store::at(pair.here.path())?.unsent(pair.copy)?;
    let left = left.context("nothing kept")?;
    let first = left.queue.first().context("not in the queue")?;
    assert!(left.draft.is_empty() && first.prompt == PAY && first.doubt.is_some());
    // Back on the network the next window sees that it is there.
    pair.wire.cut(false);
    let mut rig = pair.open()?;
    rig.until("it is found", |app| {
        app.slots.first().is_some_and(|s| s.outbox.is_empty())
    })?;
    rig.sees("finished Pay the invoice")?;
    assert_eq!(calls(pair.host.path()), [PAY]);
    Ok(())
}
