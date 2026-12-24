//! Apple's own controls on the iPhone: where each stands and what it does.
//!
//! The pages describe a control as JSON. `boocode_native` builds it from `UIKit`
//! inside a view that Rune places. A tap or a typed word comes back as a key,
//! and [`State::poll_native`] runs what the page tied to it. Other systems have
//! no such controls and draw their own.
use crate::State;
use rune::{El, NativeView, Tx, el};
use serde_json::Value;
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    rc::Rc,
};

pub type Act = Rc<dyn Fn(&mut State, &str, &mut Tx)>;

/// Things that are heard in one go before the page is drawn again.
const MOST: usize = 256;

/// What follows when a control is used.
#[derive(Clone)]
pub struct Deed {
    pub act: Act,
    /// Also while the phone waits for an answer.
    pub always: bool,
    /// The keyboard stays.
    pub quiet: bool,
}

struct Place {
    view: NativeView,
    spec: String,
}

#[derive(Default)]
struct Known {
    places: BTreeMap<String, Place>,
    deeds: BTreeMap<String, Deed>,
    /// How many times each field had said its text.
    seen: BTreeMap<String, i64>,
    /// How high each growing field wants to be.
    tall: BTreeMap<String, f32>,
    /// How many times each field was given the keyboard.
    focused: BTreeMap<String, u32>,
    /// The sheet or alert over the page.
    over: String,
    page: &'static str,
    look: Option<(u8, u32)>,
}

pub struct Native {
    on: Cell<bool>,
    /// The field that gets the keyboard once it is on the page.
    wanted: RefCell<String>,
    known: RefCell<Known>,
}

impl Default for Native {
    fn default() -> Self {
        Self {
            on: Cell::new(cfg!(target_os = "ios")),
            wanted: RefCell::default(),
            known: RefCell::default(),
        }
    }
}

impl Native {
    pub fn on(&self) -> bool {
        self.on.get()
    }

    /// Describe the controls on a system without them too, to check them.
    #[cfg(test)]
    pub fn try_out(&self) {
        self.on.set(true);
    }

    /// A page is described again. What the last description did is forgotten.
    pub fn begin(&self, page: &'static str, look: (u8, u32)) {
        let mut known = self.known.borrow_mut();
        known.deeds.clear();
        if known.page != page {
            if !known.page.is_empty() {
                boocode_native::blur();
            }
            known.page = page;
        }
        if known.look != Some(look) {
            known.look = Some(look);
            boocode_native::look(look.0, look.1);
        }
    }

    pub fn learn(&self, key: &str, deed: Deed) {
        self.known.borrow_mut().deeds.insert(key.to_owned(), deed);
    }

    /// The control `spec` describes, as an element to lay out.
    pub fn place(&self, name: &str, spec: &Value) -> El {
        let words = spec.to_string();
        let mut known = self.known.borrow_mut();
        let place = known
            .places
            .entry(name.to_owned())
            .or_insert_with(|| Place {
                view: NativeView::new(),
                spec: String::new(),
            });
        if place.spec != words {
            boocode_native::put(&place.view, name, &words);
            place.spec = words;
        }
        el().key(name.to_owned()).native_view(&place.view)
    }

    /// Show this sheet or alert over the page. Nothing closes it.
    pub fn over(&self, spec: Option<&Value>) {
        let words = spec.map_or_else(String::new, Value::to_string);
        let mut known = self.known.borrow_mut();
        if known.over != words {
            boocode_native::present(&words);
            known.over = words;
        }
    }

    pub fn seen(&self, place: &str) -> i64 {
        self.known.borrow().seen.get(place).copied().unwrap_or(0)
    }

    pub fn tall(&self, place: &str, least: f32) -> f32 {
        let tall = self.known.borrow().tall.get(place).copied();
        tall.unwrap_or(least).clamp(least, 600.)
    }

    /// Give the keyboard to a field on the next description of its page.
    fn want(&self, key: &str) {
        key.clone_into(&mut self.wanted.borrow_mut());
    }

    /// A number that is new each time the field in this place gets the keyboard.
    pub fn focus(&self, place: &str, key: &str) -> u32 {
        let mut known = self.known.borrow_mut();
        let count = known.focused.entry(place.to_owned()).or_default();
        let mut wanted = self.wanted.borrow_mut();
        if *wanted == key {
            wanted.clear();
            *count = count.wrapping_add(1).max(1);
        }
        *count
    }

    /// The height a field asks for, if that is what was said.
    fn measured(&self, key: &str, value: &str) -> bool {
        let Some(place) = key.strip_prefix("tall-") else {
            return false;
        };
        if let Ok(tall) = value.parse::<f32>() {
            self.known.borrow_mut().tall.insert(place.to_owned(), tall);
        }
        true
    }

    /// What stands on the page and over it, as the system would hear it.
    #[cfg(test)]
    pub fn described(&self) -> Vec<(String, Value)> {
        let known = self.known.borrow();
        let over = ("over".to_owned(), known.over.clone());
        let places = known
            .places
            .iter()
            .map(|(k, p)| (k.clone(), p.spec.clone()));
        places
            .chain([over])
            .filter_map(|(name, spec)| Some((name, serde_json::from_str(&spec).ok()?)))
            .collect()
    }

    #[cfg(test)]
    pub fn does(&self, key: &str) -> bool {
        self.deed(key).is_some()
    }

    fn deed(&self, key: &str) -> Option<Deed> {
        self.known.borrow().deeds.get(key).cloned()
    }
}

/// Fields count what they say, so an answer to older text is not put back.
fn counted(value: &str) -> Option<(i64, &str)> {
    let (count, text) = value.split_once('\n')?;
    Some((count.parse().ok()?, text))
}

impl State {
    /// Put the cursor in a field, drawn or not.
    pub fn focus(&self, key: &str, tx: &mut Tx) {
        if self.native.on() && matches!(key, "draft" | "first" | "find-text" | "rename") {
            self.native.want(key);
        } else {
            tx.focus(key, false);
        }
    }

    /// Do what the person asked of the system's controls.
    pub fn poll_native(&mut self, tx: &mut Tx) -> bool {
        let mut any = false;
        for _ in 0..MOST {
            let Some((key, value)) = boocode_native::take() else {
                break;
            };
            any = true;
            self.heard(&key, &value, tx);
        }
        any
    }

    pub fn heard(&mut self, key: &str, value: &str, tx: &mut Tx) {
        if self.native.measured(key, value) {
            return;
        }
        let Some(deed) = self.native.deed(key).filter(|d| d.always || !self.busy) else {
            return;
        };
        if !deed.quiet {
            boocode_native::blur();
            tx.blur();
        }
        let text = match counted(value) {
            Some((count, text)) => {
                let mut known = self.native.known.borrow_mut();
                known.seen.insert(key.to_owned(), count);
                text.to_owned()
            }
            None => value.to_owned(),
        };
        (deed.act)(self, &text, tx);
    }
}
