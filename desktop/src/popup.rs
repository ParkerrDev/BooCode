//! Where popups sit and how they come and go. A popup stays where its button
//! was when it opened: a button that moves or changes width under an open
//! popup does not take the popup with it.
use crate::Studio;
use rune::{Align, Curve, Easing, El, Side, Transition, Vec2, el};
use std::{cell::RefCell, collections::BTreeMap};

/// How long a panel takes to leave, as a share of its entrance.
const EXIT: f32 = 0.65;

#[derive(Clone, Copy, PartialEq)]
struct Held {
    /// Nothing once the window changed size, which moved every button: the
    /// popup then keeps to the button itself.
    place: Option<[f32; 4]>,
    used: bool,
}

/// The buttons that opened the popups on show, as they were at the time.
#[derive(Default)]
pub struct Holds {
    held: RefCell<BTreeMap<String, Held>>,
    window: RefCell<(f32, f32, f32)>,
}

impl Holds {
    /// Starts a view.
    pub fn begin(&self, window: (f32, f32), scale: f32) {
        let now = (window.0, window.1, scale);
        let moved = self.window.replace(now) != now;
        for held in self.held.borrow_mut().values_mut() {
            held.used = false;
            if moved {
                held.place = None;
            }
        }
    }

    /// Ends a view: forgets the popups that closed, and returns the stand-ins
    /// the open ones are attached to.
    pub fn finish(&self) -> Vec<El> {
        let mut held = self.held.borrow_mut();
        held.retain(|_, h| h.used);
        held.iter()
            .filter_map(|(key, h)| {
                let [x, y, w, height] = h.place?;
                let spot = el().key(stand_in(key)).w(w).h(height);
                Some(
                    spot.pin(Some(x), Some(y), None, None)
                        .motion(rune::Spring::NONE)
                        .transition(Transition::none()),
                )
            })
            .collect()
    }

    fn hold(&self, key: &str) -> Option<String> {
        let mut held = self.held.borrow_mut();
        if let Some(h) = held.get_mut(key) {
            h.used = true;
            return h.place.map(|_| stand_in(key));
        }
        let place = Some(rune::memo::window_layout(key)?);
        held.insert(key.to_owned(), Held { place, used: true });
        Some(stand_in(key))
    }
}

fn stand_in(key: &str) -> String {
    format!("held-{key}")
}

/// The corner or edge of a popup that touches its button, which it grows from.
fn origin(side: Side, align: Align) -> Vec2 {
    let along = match align {
        Align::Start => 0.,
        Align::Center => 0.5,
        Align::End => 1.,
    };
    match side {
        Side::Top => Vec2::new(along, 1.),
        Side::Bottom => Vec2::new(along, 0.),
        Side::Left => Vec2::new(1., along),
        Side::Right => Vec2::new(0., along),
    }
}

impl Studio {
    /// Attach a popup to the button `key`, held where the button is now, and
    /// let it grow out of the button and shrink back into it.
    pub fn attach(
        &self,
        surface: El,
        key: impl Into<String>,
        (side, align, gap): (Side, Align, f32),
    ) -> El {
        let key = key.into();
        let anchor = self.holds.hold(&key).unwrap_or(key);
        self.pop(
            surface.anchored_fit(anchor, side, align, gap),
            origin(side, align),
        )
    }

    /// Attach a popup that keeps to its anchor, for one the anchor grows under.
    pub fn follow_anchor(
        &self,
        surface: El,
        key: impl Into<String>,
        (side, align, gap): (Side, Align, f32),
    ) -> El {
        self.pop(
            surface.anchored_fit(key, side, align, gap),
            origin(side, align),
        )
    }

    /// A dialog in the middle of the window: it grows out of its own centre.
    pub fn pop_centred(&self, surface: El) -> El {
        self.pop(surface, Vec2::new(0.5, 0.5))
    }

    fn pop(&self, surface: El, from: Vec2) -> El {
        self.paced(surface, Transition::scale_anchor(0.96, from))
    }

    /// Plays a change at the speed set for panels, or not at all at 0 ms.
    pub fn paced(&self, surface: El, transition: Transition) -> El {
        let time = self.options.now.panel_ms;
        if !self.library_ui.interactive || time == 0 {
            return surface.transition(Transition::none());
        }
        let seconds = f32::from(time) / 1000.;
        let ease = Easing::cubic(0.16, 1., 0.3, 1.);
        surface.transition(transition).transition_motion(
            Curve::tween(seconds, ease),
            Curve::tween(seconds * EXIT, Easing::EASE_OUT),
        )
    }
}
