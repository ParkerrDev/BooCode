//! The phone against a real computer. `tests/phone_home.py` starts one and
//! passes its code; without a code these tests do nothing.
use super::*;
use crate::{
    aside::{Next, Tab},
    net::Gateway,
    pocket::{Act, Flag, TaskChange},
};

fn wait(rt: &mut Runtime<State>, what: &str, done: impl Fn(&State) -> bool) -> Result<()> {
    // Usage and models come from tools that may wait for the network.
    for _ in 0..1_200 {
        rt.update(|s, tx| {
            s.poll(tx);
        });
        rt.frame(0.02);
        if done(&rt.state) {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    anyhow::bail!("{what} did not happen: {}", rt.state.error)
}

fn settled(s: &State) -> bool {
    s.fact(s.thread).is_some_and(|f| f.has(Flag::Settled))
}

fn pair(rt: &mut Runtime<State>, code: &str) -> Result<()> {
    rt.update(|s, tx| s.scan(code, tx));
    assert!(rt.state.invitation.is_some(), "{}", rt.state.error);
    tap(rt, "pair")?;
    wait(rt, "the thread list", |s| s.page == Page::Projects)?;
    assert!(rt.state.ws.control && rt.state.ws.machines.len() == 1);
    assert!(rt.state.aside.sheet == Some(aside::Sheet::Joined));
    rt.update(|s, _| s.aside.sheet = None);
    Ok(())
}

fn start_a_thread(rt: &mut Runtime<State>) -> Result<()> {
    tap(rt, "compose")?;
    wait(rt, "the models", |s| !s.aside.models.is_empty())?;
    rt.update(|s, _| {
        s.aside.pick.provider = "Sample".into();
        s.aside.first = TextEdit::new("Say ok");
        s.begin(Next::Send);
    });
    wait(rt, "the reply", |s| {
        s.page == Page::Chat
            && s.transcript
                .messages
                .last()
                .is_some_and(|m| m.role == "assistant" && m.body == "ok")
    })?;
    wait(rt, "the title and the read mark", |s| {
        let named = |t: &&crate::net::Thread| t.id == s.thread && t.title == "Say ok";
        s.ws.threads.iter().any(|t| named(&t))
            && s.fact(s.thread).is_some_and(|f| !f.has(Flag::Unread))
    })
}

fn keep_order(rt: &mut Runtime<State>) -> Result<()> {
    rt.update(|s, _| s.change_task(TaskChange::Add("Check the build".into())));
    wait(rt, "the task", |s| {
        s.aside.tasks.first().is_some_and(|t| t.id > 0)
    })?;
    rt.update(|s, tx| s.organize(s.thread, Act::Settle(true), tx));
    assert!(settled(&rt.state), "a settled thread shows at once");
    tap(rt, "back")?;
    wait(rt, "the list", |s| s.page == Page::Projects && !s.busy)?;
    rt.update(|s, _| s.aside.seen = None);
    wait(rt, "the settled mark", |s| {
        settled(s) && s.fact(s.thread).is_some_and(|f| f.tasks == 1)
    })?;
    for (tab, key) in [(Tab::Usage, "tab-usage"), (Tab::Pulls, "tab-pull requests")] {
        tap(rt, key)?;
        assert_eq!(rt.state.aside.tab, tab);
    }
    wait(rt, "usage and pull requests", |s| {
        s.aside.usage.is_some() && s.aside.pulls.is_some()
    })?;
    assert!(rt.state.error.is_empty(), "{}", rt.state.error);
    Ok(())
}

#[test]
fn a_scanned_code_opens_the_computer_until_it_is_forgotten() -> Result<()> {
    let Ok(code) = std::env::var("BOOCODE_PHONE_CODE") else {
        return Ok(());
    };
    let mut rt = Runtime::new(
        State::initial(),
        view::screen,
        (393., 852.),
        Env::new(true, 3.),
    );
    pair(&mut rt, &code)?;
    start_a_thread(&mut rt)?;
    keep_order(&mut rt)?;
    let Some(Gateway::Fleet(kept)) = rt.state.gateway.clone() else {
        anyhow::bail!("not a remembered computer");
    };
    // The key from pairing opens it again after a restart. The code does not.
    let again = Gateway::Fleet(kept.clone());
    assert!(matches!(
        again.execute(Query::Projects)?,
        Reply::Projects(_)
    ));
    assert!(Gateway::join((kept, home::Home::parse(&code, net::TUNNEL)?)).is_err());
    rt.update(|s, _| s.disconnect());
    for _ in 0..200 {
        match again.execute(Query::Projects) {
            Err(error) if net::removed(&error) => return Ok(()),
            _ => std::thread::sleep(Duration::from_millis(25)),
        }
    }
    anyhow::bail!("the computer still knows the phone")
}

/// Two computers become one list, and the phone introduces them.
#[test]
fn two_scanned_codes_are_one_list_and_the_computers_meet() -> Result<()> {
    let codes = (
        std::env::var("BOOCODE_PHONE_CODE"),
        std::env::var("BOOCODE_OTHER_CODE"),
    );
    let (Ok(one), Ok(other)) = codes else {
        return Ok(());
    };
    let mut rt = Runtime::new(
        State::initial(),
        view::screen,
        (393., 852.),
        Env::new(true, 3.),
    );
    pair(&mut rt, &one)?;
    rt.update(|s, tx| {
        s.aside.scanning = true;
        s.scan(&other, tx);
    });
    wait(&mut rt, "both computers and their meeting", |s| {
        s.ws.machines.len() == 2
            && s.fleet().is_some_and(|f| f.strangers.is_empty())
            && !s.aside.introduced.is_empty()
    })?;
    assert!(rt.state.error.is_empty(), "{}", rt.state.error);
    Ok(())
}
