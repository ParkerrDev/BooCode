//! The one panel right of the conversation. Its tabs are what used to be a
//! button each: changes, activity, tokens, experiments and what extensions
//! add. It opens on the tab it was left on.
use crate::{
    Action, Studio,
    controls::{Icon, LABEL, button, scroll},
    frame::Frame,
    top::Input,
};
use rune::{Color, El, Transition, col, row, text};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub enum Tab {
    #[default]
    Changes,
    Activity,
    /// What the thread costs in tokens and time.
    Tokens,
    Lab,
}

/// Whether the panel is open, and on what.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default)]
pub struct Beside {
    pub open: bool,
    pub tab: Tab,
}

impl Tab {
    const ALL: [Self; 4] = [Self::Changes, Self::Activity, Self::Tokens, Self::Lab];

    /// Its key, its name and its icon.
    fn face(self) -> (&'static str, &'static str, Icon) {
        match self {
            Self::Changes => ("inspector", "Changes", Icon::Git),
            Self::Activity => ("activity", "Activity", Icon::Pulse),
            Self::Tokens => ("expert", "Tokens", Icon::Gauge),
            Self::Lab => ("lab", "Experiments", Icon::Flask),
        }
    }
}

impl Studio {
    /// Tabs that have something to say here. Extensions may hide some.
    fn offers(&self, tab: Tab) -> bool {
        match tab {
            Tab::Changes => true,
            Tab::Activity => !self.extend.hides("activity"),
            Tab::Tokens => self.active.target.thread.is_some() && !self.extend.hides("expert"),
            Tab::Lab => !self.extend.hides("experimental"),
        }
    }

    pub fn side_open(&self) -> bool {
        self.display.side.open || self.extend.beside()
    }

    /// The tab on screen, when it is one of the app's own.
    pub fn side_tab(&self) -> Option<Tab> {
        if !self.display.side.open || self.extend.beside() {
            return None;
        }
        let tab = self.display.side.tab;
        Some(if self.offers(tab) { tab } else { Tab::Changes })
    }

    fn set_side(&mut self, side: Beside) {
        self.extend.leave_side();
        self.display.side = side;
        self.change_interface();
        if self.side_tab() == Some(Tab::Changes) && !self.review_matches() {
            self.inspect();
        }
    }

    pub fn toggle_side(&mut self) {
        self.set_side(Beside {
            open: !self.side_open(),
            ..self.display.side
        });
    }

    pub fn open_side(&mut self, tab: Tab) {
        self.set_side(Beside { open: true, tab });
    }

    pub fn side_panel(&self, frame: Frame, room: f32, chat: bool) -> Option<El> {
        if !chat || !self.side_fits(room) {
            return None;
        }
        let panel = if let Some(own) = self.extension_side(frame) {
            own
        } else {
            match self.side_tab()? {
                Tab::Changes => self.inspector_view(frame),
                Tab::Activity => self.activity_panel(frame),
                Tab::Tokens => self.expert_panel(frame),
                Tab::Lab => self.lab_panel(frame),
            }
        };
        // One panel for every tab: it slides in once and stays where it is
        // while its tabs change.
        Some(self.paced(
            panel.key("beside"),
            Transition::move_edge(rune::Edge::Trailing),
        ))
    }

    /// The panel's frame: the tabs, one more control, and what scrolls below.
    /// Only what is below the tabs changes with them, and it fades in place.
    pub fn side_frame(&self, key: &str, frame: Frame, extra: Option<El>, body: El) -> El {
        let body = scroll(format!("{key}-list")).child(body);
        let fades = Transition::asymmetric(Transition::opacity(), Transition::none());
        let head = frame
            .band(row())
            .center_y()
            .gap(2.)
            .pr(frame.trailing)
            .h(crate::frame::HEIGHT)
            .children(self.side_tabs())
            .child(rune::el().grow(1.))
            .children(extra)
            .children(self.popout_changes());
        row().h_full().child(self.edge(true)).child(
            col()
                .key("side-frame")
                .w(self.splits.inspector() - 5.)
                .h_full()
                .px(8.)
                .child(head)
                .child(self.paced(body, fades)),
        )
    }

    fn side_tabs(&self) -> Vec<El> {
        let open = self.side_tab();
        let mut tabs: Vec<El> = Tab::ALL
            .into_iter()
            .filter(|tab| self.offers(*tab))
            .map(|tab| {
                let (key, name, icon) = tab.face();
                let action = Action::Bar(Input::Tab(tab));
                self.side_part(key.to_owned(), name, icon, (action, open == Some(tab)))
            })
            .collect();
        tabs.extend(self.extension_tabs());
        tabs
    }

    /// One tab. Only the open one spells its name out.
    pub fn side_part(
        &self,
        key: String,
        name: &str,
        icon: Icon,
        (action, open): (Action, bool),
    ) -> El {
        let c = self.data.colors;
        let ink = if open { c.text } else { c.muted };
        button(key, name.to_owned(), c, action)
            .role("tab")
            .a11y_selected(open)
            .h(28.)
            .min_w(28.)
            .px(6.)
            .gap(6.)
            .center()
            .help(name.to_owned())
            .fill(if open { c.tint } else { Color::TRANSPARENT })
            .child(icon.draw(16., ink))
            .children(open.then(|| text(name.to_owned()).font(LABEL).color(ink)))
    }
}

#[cfg(test)]
mod tests {
    use super::Tab;
    use crate::{Studio, tests::workspace};
    use anyhow::{Context, Result, ensure};
    use rune::Runtime;

    /// Where every copy of the panel is drawn right now, and whether it shows.
    fn drawn(rt: &Runtime<Studio>) -> Vec<[f32; 4]> {
        let all = rt.elements().into_iter();
        all.filter(|e| e.key.as_deref() == Some("side-frame"))
            .map(|e| e.rect)
            .collect()
    }

    fn close(a: [f32; 4], b: [f32; 4]) -> bool {
        a.into_iter().zip(b).all(|(a, b)| (a - b).abs() < 0.5)
    }

    /// A press as a hand makes it: animations run on, nothing is settled.
    fn press(rt: &mut Runtime<Studio>, key: &str) -> Result<()> {
        let (x, y) = rt.find(key).with_context(|| format!("no {key}"))?;
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        Ok(())
    }

    #[test]
    fn the_panel_stands_still_while_its_tabs_change() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut rt = workspace(&dir, 1)?;
        rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
        // Animations play as they do in the app.
        rt.update(|s, _| s.library_ui.interactive = true);
        press(&mut rt, "side")?;
        let mut slid = false;
        let mut last = None;
        for _ in 0..60 {
            rt.frame(1. / 60.);
            let now = drawn(&rt).first().copied();
            slid |= last.is_some() && last != now;
            last = now;
        }
        ensure!(slid, "nothing moves, so this proves nothing");
        let rest = last.context("the panel did not open")?;
        let edge = 1420. / rt.state.options.now.scale();
        ensure!(
            (rest[0] + rest[2] - edge).abs() < 1.,
            "not at the edge: {rest:?}"
        );
        for (key, tab) in [
            ("activity", Tab::Activity),
            ("expert", Tab::Tokens),
            ("lab", Tab::Lab),
            ("inspector", Tab::Changes),
            ("activity", Tab::Activity),
        ] {
            press(&mut rt, key)?;
            for frame in 0..40 {
                rt.frame(1. / 60.);
                let now = drawn(&rt);
                ensure!(now.len() == 1, "{key}, frame {frame}: {} panels", now.len());
                ensure!(
                    now.iter().all(|r| close(*r, rest)),
                    "{key}, frame {frame}: {now:?} moved from {rest:?}"
                );
            }
            ensure!(rt.state.side_tab() == Some(tab), "{key} is not open");
        }
        Ok(())
    }
}
