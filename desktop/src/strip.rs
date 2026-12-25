//! Which computer a thread runs on and how far its agents go. Under the prompt
//! until the first message is sent, as in T3 Code. After that the computer
//! stands beside the project and the access among the prompt's tools.
use crate::{
    Action, Panel, Studio,
    access::{about, mark, name},
    controls::{Icon, LABEL, button},
    devices::computers::{Act, act},
    layout::{Pane, PaneAction},
};
use rune::{El, el, row, text};

impl Studio {
    /// Under the prompt until the first message is sent, while both are still
    /// a choice to make.
    pub fn place_strip(&self, pane: &Pane) -> Option<El> {
        self.unsent(pane).then(|| {
            row()
                .key(format!("pane-{}/strip", pane.number))
                .w_full()
                .max_w(self.column_width())
                .h(28.)
                .px(4.)
                .center_y()
                .gap(8.)
                .child(self.device_button(pane).shrink().min_w(28.))
                .child(el().grow(1.))
                .children(
                    (!self.is_away(pane)).then(|| self.access_button(pane, true).shrink_by(0.)),
                )
        })
    }

    /// Beside the project at the top once a thread has begun.
    pub fn device_top(&self, pane: &Pane) -> Option<El> {
        (!self.unsent(pane)).then(|| self.device_button(pane).shrink().min_w(28.))
    }

    /// Among the prompt's tools once a thread has begun.
    pub fn access_tool(&self, pane: &Pane) -> Option<El> {
        (!self.unsent(pane) && !self.is_away(pane))
            .then(|| self.access_button(pane, false).shrink_by(0.))
    }

    /// The other tools of the prompt are icons, their names come on hover.
    pub fn prompt_tool(
        &self,
        pane: &Pane,
        (key, help): (&str, &str),
        icon: Icon,
        action: Action,
    ) -> El {
        self.strip_button((pane, key, false), icon, ("", help.to_owned()), action)
            .shrink_by(0.)
    }

    fn device_button(&self, pane: &Pane) -> El {
        let (name, silent) = self.runs_on(pane);
        let words = match silent {
            Some(_) => format!("{name}, offline"),
            None => name.to_owned(),
        };
        let help = match silent {
            Some(why) => format!("Runs on {name}. {why}"),
            None => format!("Runs on {name}"),
        };
        let open = act(Act::Over(pane.number));
        self.strip_button((pane, "device", true), Icon::Laptop, (&words, help), open)
    }

    fn access_button(&self, pane: &Pane, named: bool) -> El {
        let reach = self.pane_reach(pane);
        self.strip_button(
            (pane, "access", named),
            mark(reach),
            (name(reach), format!("{}: {}", name(reach), about(reach))),
            Action::InPane(pane.number, PaneAction::Show(Panel::Access)),
        )
    }

    fn strip_button(
        &self,
        (pane, key, named): (&Pane, &str, bool),
        icon: Icon,
        (words, help): (&str, String),
        action: Action,
    ) -> El {
        let c = self.data.colors;
        let words = named.then(|| {
            text(words.to_owned())
                .font(LABEL)
                .color(c.muted)
                .truncate()
                .min_w(0.)
                .shrink()
        });
        button(
            format!("pane-{}/{key}", pane.number),
            help.clone(),
            c,
            action,
        )
        .help(help)
        .h(28.)
        .px(if named { 7. } else { 6. })
        .gap(6.)
        .max_w(230.)
        .child(icon.draw(15., c.muted))
        .children(words)
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        Action,
        check::{act, open},
        tests::{live_runtime, pump_until, workspace},
    };
    use anyhow::{Context, Result};

    #[test]
    fn a_narrow_pane_keeps_its_send_button_in_sight() -> Result<()> {
        let dir = tempfile::tempdir()?;
        drop(workspace(&dir, 1)?);
        for width in [680., 900., 1420.] {
            let mut rt = open(&dir, (width, 700.))?;
            act(&mut rt, Action::Split);
            rt.frame(1.);
            let rect = |key: &str| {
                let mut all = rt.elements().into_iter();
                let found = all.find(|e| e.key.as_deref() == Some(key));
                found.map(|e| e.rect).with_context(|| format!("no {key}"))
            };
            for pane in rt.state.panes().map(|p| p.number) {
                let Ok([left, _, wide, _]) = rect(&format!("pane-{pane}/card")) else {
                    continue;
                };
                let [x, _, w, _] = rect(&format!("pane-{pane}/send"))?;
                assert!(x + w <= left + wide, "{width}: pane {pane} cuts it off");
                let [x, _, w, _] = rect(&format!("pane-{pane}/providers"))?;
                assert!(w > 60., "{width}: no room for the model in {pane}: {x}");
            }
        }
        Ok(())
    }

    fn wide(rt: &rune::Runtime<crate::Studio>, key: &str) -> Option<f32> {
        let mut all = rt.elements().into_iter();
        let found = all.find(|e| e.key.as_deref() == Some(key));
        found.map(|e| e.rect[2])
    }

    /// Whatever a thread is called, the computer and the access level are words
    /// under the prompt until something was sent. The other tools are icons.
    #[test]
    fn the_first_message_moves_the_computer_and_the_access() -> Result<()> {
        let dir = tempfile::tempdir()?;
        drop(workspace(&dir, 1)?);
        let store = omarchycode::Store::at(dir.path())?;
        let id = *store.layout()?.first().context("no thread")?;
        store.rename_thread(id, "Sketch the lamp")?;
        let mut rt = live_runtime(&store);
        pump_until(&mut rt, |s| s.data.histories.contains_key(&id))?;
        let settle = |rt: &mut rune::Runtime<crate::Studio>| {
            rt.settle_all();
            rt.frame(1.);
        };
        let rect = |rt: &rune::Runtime<crate::Studio>, key: &str| {
            let mut all = rt.elements().into_iter();
            let found = all.find(|e| e.key.as_deref() == Some(key));
            found.map(|e| e.rect).with_context(|| format!("no {key}"))
        };
        let below = |rt: &rune::Runtime<crate::Studio>, pane: u8| -> Result<()> {
            let [_, y, _, h] = rect(rt, &format!("pane-{pane}/card"))?;
            for choice in ["device", "access"] {
                let [_, top, w, _] = rect(rt, &format!("pane-{pane}/{choice}"))?;
                assert!(top >= y + h, "{choice} of pane {pane} is not under it");
                assert!(w > 50., "{choice} of pane {pane} has no words");
            }
            Ok(())
        };
        let icons = |rt: &rune::Runtime<crate::Studio>, tools: &[&str]| -> Result<()> {
            for tool in tools {
                let [_, _, w, _] = rect(rt, &format!("pane-1/{tool}"))?;
                assert!(w < 40., "{tool} is {w} wide");
            }
            Ok(())
        };
        settle(&mut rt);
        below(&rt, 1)?;
        icons(&rt, &["attach", "prompts", "actions"])?;
        rt.paste("Draw it");
        settle(&mut rt);
        below(&rt, 1)?;
        act(&mut rt, Action::Split);
        settle(&mut rt);
        below(&rt, 1)?;
        below(&rt, 2)?;
        act(&mut rt, Action::Close(2));
        crate::check::click(&mut rt, "pane-1/send")?;
        pump_until(&mut rt, |s| {
            s.jobs.is_empty()
                && s.data
                    .histories
                    .get(&id)
                    .is_some_and(|h| h.messages.len() > 1)
        })?;
        settle(&mut rt);
        icons(&rt, &["attach", "prompts", "actions", "access"])?;
        let [_, y, _, h] = rect(&rt, "pane-1/card")?;
        let [_, access, _, _] = rect(&rt, "pane-1/access")?;
        assert!(access > y && access < y + h, "access is not in the prompt");
        let [_, device, w, _] = rect(&rt, "pane-1/device")?;
        assert!(device < 60. && w > 50., "the computer is not at the top");
        assert!(rt.find("pane-1/strip").is_none());
        Ok(())
    }

    #[test]
    fn a_narrow_pane_still_spells_the_access_level() -> Result<()> {
        let dir = tempfile::tempdir()?;
        drop(workspace(&dir, 1)?);
        let mut full = None;
        for width in [1420., 680.] {
            let mut rt = open(&dir, (width, 700.))?;
            if rt.state.others.is_empty() {
                act(&mut rt, Action::Split);
            }
            rt.frame(1.);
            let found = wide(&rt, "pane-1/access").context("no access level")?;
            assert!(found > 80., "{width}: {found}");
            let first = *full.get_or_insert(found);
            assert!((first - found).abs() < 1., "{width}: cut to {found}");
        }
        Ok(())
    }
}
