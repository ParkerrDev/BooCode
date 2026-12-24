//! Which computer a thread runs on, beside its project at the top, and how far
//! its agents go, among the prompt's tools.
use crate::{
    Action, Panel, Studio,
    access::{about, mark, name},
    controls::{Icon, LABEL, button},
    devices::computers::{Act, act},
    layout::{Pane, PaneAction},
};
use rune::{El, text};

/// A narrower pane has no room for every tool beside the access level's words.
const TOOLS: f32 = 405.;
/// A narrower pane spells out the access level and nothing else.
const SPELLED: f32 = 700.;

impl Studio {
    /// Beside the project at the top, from the first moment of a thread.
    pub fn device_top(&self, pane: &Pane) -> El {
        self.device_button(pane, true).shrink().min_w(28.)
    }

    /// Among the prompt's tools. It is spelled out until the first message is
    /// sent, while it is still a choice to make. After that its icon will do.
    pub fn access_tool(&self, pane: &Pane) -> El {
        self.access_button(pane, self.unsent(pane)).shrink_by(0.)
    }

    /// The other tools of the prompt, spelled out as long as the access level
    /// is, where there is room for that.
    pub fn prompt_tool(
        &self,
        pane: &Pane,
        (key, word, help): (&str, &str, &str),
        icon: Icon,
        action: Action,
    ) -> El {
        let named = self.unsent(pane) && self.places.fits(pane.number, SPELLED);
        self.strip_button((pane, key, named), icon, (word, help.to_owned()), action)
            .shrink_by(0.)
    }

    /// Whether every tool fits beside the words of the access level.
    pub fn has_room_for_all(&self, pane: &Pane) -> bool {
        !self.unsent(pane) || self.places.fits(pane.number, TOOLS)
    }

    fn device_button(&self, pane: &Pane, named: bool) -> El {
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
        self.strip_button((pane, "device", named), Icon::Laptop, (&words, help), open)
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

    /// Whatever a thread is called, its choices are words until something was
    /// sent, and icons from then on.
    #[test]
    fn the_prompt_spells_its_choices_until_the_first_message() -> Result<()> {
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
        settle(&mut rt);
        let tools = ["attach", "prompts", "actions", "access"];
        let words = |rt: &rune::Runtime<crate::Studio>, pane: u8, tool: &str| {
            wide(rt, &format!("pane-{pane}/{tool}")).is_some_and(|w| w > 50.)
        };
        for tool in tools {
            assert!(words(&rt, 1, tool), "{tool} of a named thread");
        }
        rt.paste("Draw it");
        settle(&mut rt);
        for tool in tools {
            assert!(words(&rt, 1, tool), "{tool} beside a draft");
        }
        act(&mut rt, Action::Split);
        settle(&mut rt);
        for pane in [1, 2] {
            assert!(words(&rt, pane, "access"), "access in pane {pane}");
        }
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
        for tool in tools {
            let icon = wide(&rt, &format!("pane-1/{tool}")).context(tool)?;
            assert!(icon < 40., "{tool} is still {icon} wide");
        }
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
