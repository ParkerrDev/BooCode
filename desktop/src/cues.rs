//! Hold Ctrl for a moment and the window shows what to press with it: a
//! number on each pane and a key on each button that has one, as T3 Code
//! numbers its threads. They leave with the key, or once it is used.
use crate::{Studio, controls::BADGE, keys::Bindings, theme::Colors};
use rune::{Align, El, KeyEvent, Mods, Side, Transition, Tx, row, text};
use std::time::{Duration, Instant};

/// Shortcuts pressed at the usual speed show nothing.
const WAIT: Duration = Duration::from_millis(300);
const BADGE_HEIGHT: f32 = 20.;

#[derive(Default)]
pub struct State {
    /// Only Ctrl is down, or Ctrl and Shift, since then.
    held: Option<(Instant, bool)>,
    pub shown: bool,
}

impl State {
    pub fn sample() -> Self {
        Self {
            held: Some((Instant::now(), false)),
            shown: true,
        }
    }
}

/// Where a cue is drawn: the button, its command, and the side of it that has
/// room.
const BUTTONS: [(&str, &str, Side); 16] = [
    ("sidebar", "sidebar", Side::Bottom),
    ("new", "new", Side::Bottom),
    ("new-bar", "new", Side::Bottom),
    ("scratch", "scratch", Side::Bottom),
    ("scratch-bar", "scratch", Side::Bottom),
    ("project", "project", Side::Bottom),
    ("find-in-thread", "find", Side::Bottom),
    ("delegate", "delegate", Side::Bottom),
    ("changes", "changes", Side::Bottom),
    ("reload", "refresh", Side::Bottom),
    ("split", "split", Side::Bottom),
    ("settings-bar", "settings", Side::Bottom),
    ("settings", "settings", Side::Top),
    ("pulls", "github", Side::Top),
    ("providers", "usage", Side::Top),
    ("more", "help", Side::Top),
];

/// The same for what the pane in use has.
const PANE_BUTTONS: [(&str, &str, Side); 10] = [
    ("maximize", "zoom", Side::Bottom),
    ("close", "close", Side::Bottom),
    ("prompts", "prompts", Side::Top),
    ("actions", "actions", Side::Top),
    ("access", "access", Side::Top),
    ("refine", "refine", Side::Top),
    ("providers", "model", Side::Top),
    ("dictate", "dictate", Side::Top),
    ("save-draft", "stash", Side::Left),
    ("expand", "expand", Side::Top),
];

fn badge(label: String, c: Colors) -> El {
    row()
        .center()
        .h(BADGE_HEIGHT)
        .min_w(BADGE_HEIGHT)
        .px(5.)
        .radius(c.soft(5.))
        .fill(c.background.mix(c.text, 0.16))
        .border(1., c.text.alpha(0.14))
        .child(text(label).font(BADGE).color(c.text))
}

impl Bindings {
    /// What is left to press of a command's shortcut while Ctrl is held, or
    /// Ctrl and Shift.
    fn left(&self, id: &str, shift: bool) -> Option<String> {
        let chords = self.chords(id);
        let after = |prefix: &str| {
            chords
                .iter()
                .filter_map(|chord| chord.strip_prefix(prefix))
                .find(|rest| !rest.is_empty() && !rest.contains("alt+"))
        };
        if shift {
            return after("mod+shift+").map(str::to_uppercase);
        }
        let plain = after("mod+").filter(|rest| !rest.starts_with("shift+"));
        plain
            .map(str::to_uppercase)
            .or_else(|| after("mod+shift+").map(|rest| format!("⇧{}", rest.to_uppercase())))
    }
}

impl Studio {
    /// The modifier keys that are down changed.
    pub fn modifiers(&mut self, mods: Mods, tx: &mut Tx) {
        let ours = mods.cmd && !mods.alt;
        if !ours {
            return self.end_cues(tx);
        }
        let since = self.cues.held.map_or_else(Instant::now, |(at, _)| at);
        self.cues.held = Some((since, mods.shift));
        if self.cues.shown {
            tx.animated();
        } else {
            tx.wake_after(WAIT);
        }
    }

    /// Any other key: the shortcut was found, or something else is meant.
    pub fn cue_key(&mut self, _: &KeyEvent, tx: &mut Tx) -> bool {
        self.end_cues(tx);
        false
    }

    fn end_cues(&mut self, tx: &mut Tx) {
        self.cues.held = None;
        if std::mem::take(&mut self.cues.shown) {
            tx.animated();
        } else {
            tx.live_only();
        }
    }

    pub fn poll_cues(&mut self, tx: &mut Tx) -> bool {
        let Some((since, _)) = self.cues.held.filter(|_| !self.cues.shown) else {
            return false;
        };
        let left = WAIT.saturating_sub(since.elapsed());
        if !left.is_zero() {
            tx.wake_after(left);
            return false;
        }
        self.cues.shown = true;
        tx.animated();
        true
    }

    /// Every cue that has something on screen to point at.
    pub fn cue_badges(&self) -> Vec<El> {
        let Some((_, shift)) = self.cues.held.filter(|_| self.cues.shown) else {
            return Vec::new();
        };
        if self.panel.is_some() {
            return Vec::new();
        }
        let n = self.active.number;
        let own = PANE_BUTTONS.map(|(part, id, side)| (format!("pane-{n}/{part}"), id, side));
        BUTTONS
            .map(|(key, id, side)| (key.to_owned(), id, side))
            .into_iter()
            .chain(own)
            .filter_map(|(key, id, side)| Some(self.cue(&key, self.keys.left(id, shift)?, side)))
            .chain(self.pane_numbers(shift))
            .collect()
    }

    fn cue(&self, key: &str, label: String, side: Side) -> El {
        let place = badge(label, self.data.colors)
            .key(format!("cue-{key}"))
            .anchored(key, side, Align::Center, -7.)
            .anchored_margin(2.);
        self.paced(place, Transition::opacity())
    }

    /// Over the mark at the start of each pane's title.
    fn pane_numbers(&self, shift: bool) -> Vec<El> {
        if self.others.is_empty() || self.expanded {
            return Vec::new();
        }
        self.panes()
            .filter_map(|pane| {
                let n = pane.number;
                let place = self.place(n);
                let label = self.keys.left(&format!("pane-{place}"), shift)?;
                let mark = row()
                    .pl(6.)
                    .child(badge(label, self.data.colors).min_w(24.).h(22.))
                    .key(format!("cue-pane-{n}"))
                    .anchored(format!("pane-{n}/title"), Side::Bottom, Align::Start, -26.);
                Some(self.paced(mark, Transition::opacity()))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use crate::{Studio, tests::workspace};
    use anyhow::Result;
    use rune::{Key, KeyEvent, Mods, Runtime};

    const CTRL: Mods = Mods {
        cmd: true,
        ctrl: true,
        ..Mods::NONE
    };

    fn hold(rt: &mut Runtime<Studio>, mods: Mods) {
        rt.update(|s, tx| s.modifiers(mods, tx));
        std::thread::sleep(super::WAIT);
        rt.update(|s, tx| {
            s.poll_cues(tx);
        });
        rt.frame(0.);
    }

    #[test]
    fn holding_ctrl_shows_what_to_press_and_any_key_hides_it() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut rt = workspace(&dir, 2)?;
        rt.update(|s, tx| s.modifiers(CTRL, tx));
        rt.frame(0.);
        assert!(rt.find("cue-pane-1").is_none(), "it shows at once");
        hold(&mut rt, CTRL);
        for key in ["cue-pane-1", "cue-pane-2", "cue-new", "cue-pane-1/actions"] {
            assert!(rt.find(key).is_some(), "no {key}");
        }
        hold(
            &mut rt,
            Mods {
                shift: true,
                ..CTRL
            },
        );
        assert!(rt.find("cue-pane-1/prompts").is_some());
        assert!(rt.find("cue-pane-1").is_none(), "Shift+1 is not a shortcut");
        rt.update(|s, tx| {
            s.cue_key(&KeyEvent::from(Key::Command('1')), tx);
        });
        assert!(!rt.state.cues.shown);
        Ok(())
    }

    #[test]
    fn a_cue_names_only_what_is_left_to_press() {
        let keys = crate::keys::Bindings::default();
        assert_eq!(keys.left("new", false).as_deref(), Some("N"));
        assert_eq!(keys.left("search", false).as_deref(), Some("⇧F"));
        assert_eq!(keys.left("search", true).as_deref(), Some("F"));
        assert_eq!(keys.left("scratch", false).as_deref(), Some("⇧N"));
        assert_eq!(keys.left("new", true).as_deref(), Some("O"));
        assert_eq!(keys.left("storage", false), None);
    }
}
