//! Apple's own controls for the iPhone app, behind a safe door.
//!
//! The app describes a control as JSON and gives it a place, a view that Rune
//! hosts in its layout. Objective-C builds the `UIKit` control there. What the
//! person does comes back as a key and a value from [`take`].
//!
//! The app itself forbids unsafe code. Calling Objective-C needs it, so it is
//! kept in [`door`], and nothing else is allowed any.
use raw_window_handle::HasWindowHandle;
use std::{collections::VecDeque, sync::Mutex};

/// What the person did: the key of a control, and its text or number.
pub type Said = (String, String);
type Wake = Box<dyn Fn() + Send>;

const WAITING: usize = 256;

static SAID: Mutex<VecDeque<Said>> = Mutex::new(VecDeque::new());
static WAKE: Mutex<Option<Wake>> = Mutex::new(None);

/// Listen to the controls. `wake` is called after each thing they say.
pub fn start(wake: impl Fn() + Send + 'static) {
    if let Ok(mut slot) = WAKE.lock() {
        *slot = Some(Box::new(wake));
    }
    door::start();
}

/// The oldest thing a control said.
pub fn take() -> Option<Said> {
    SAID.lock().ok()?.pop_front()
}

/// Show a control in a place. `name` is the place's own, `spec` its JSON.
/// Says whether there was a view to put it in.
pub fn put(place: &impl HasWindowHandle, name: &str, spec: &str) -> bool {
    door::put(place, name, spec)
}

/// Show a sheet or an alert over everything. An empty `spec` closes it.
pub fn present(spec: &str) {
    door::present(spec);
}

/// 0 as the phone has it, 1 light, 2 dark. `tint` is 0xRRGGBB.
pub fn look(style: u8, tint: u32) {
    door::look(style, tint);
}

/// Put the keyboard away.
pub fn blur() {
    door::blur();
}

/// The system has Liquid Glass.
#[must_use]
pub fn glass() -> bool {
    door::glass()
}

#[cfg_attr(
    not(target_os = "ios"),
    expect(dead_code, reason = "only the iPhone has controls that speak")
)]
fn say(key: String, value: String) {
    if let Ok(mut all) = SAID.lock() {
        // A control that never stops cannot use up the memory.
        if all.len() >= WAITING {
            all.pop_front();
        }
        all.push_back((key, value));
    }
    if let Ok(slot) = WAKE.lock()
        && let Some(wake) = slot.as_ref()
    {
        wake();
    }
}

#[cfg(target_os = "ios")]
#[expect(
    unsafe_code,
    reason = "Objective-C can only be called through unsafe declarations"
)]
mod door {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use std::ffi::{CStr, CString, c_char, c_void};

    // SAFETY: these match the C functions in bridge.m and stage.m. The `safe`
    // ones take plain values. All are called from the app's view and event
    // code, which `UIKit` runs on the main thread, and check that themselves.
    unsafe extern "C" {
        safe fn boo_native_start(said: extern "C" fn(*const c_char, *const c_char));
        fn boo_native_put(place: *mut c_void, name: *const c_char, spec: *const c_char);
        fn boo_native_present(spec: *const c_char);
        safe fn boo_native_look(style: u8, tint: u32);
        safe fn boo_native_blur();
        safe fn boo_native_glass() -> bool;
    }

    fn words(from: *const c_char) -> String {
        if from.is_null() {
            return String::new();
        }
        // SAFETY: bridge.m passes the bytes of an `NSString`, which end in a
        // zero and live until this returns.
        unsafe { CStr::from_ptr(from) }
            .to_string_lossy()
            .into_owned()
    }

    extern "C" fn said(key: *const c_char, value: *const c_char) {
        super::say(words(key), words(value));
    }

    pub fn start() {
        boo_native_start(said);
    }

    pub fn put(place: &impl HasWindowHandle, name: &str, spec: &str) -> bool {
        let (Ok(handle), Ok(name), Ok(spec)) = (
            place.window_handle(),
            CString::new(name),
            CString::new(spec),
        ) else {
            return false;
        };
        let RawWindowHandle::UiKit(view) = handle.as_raw() else {
            return false;
        };
        // SAFETY: a borrowed window handle is a live `UIView` for as long as
        // `handle` is, which is past this call, and is only given out on the
        // main thread. `UIKit` keeps what is added to the view, not the pointer.
        unsafe { boo_native_put(view.ui_view.as_ptr(), name.as_ptr(), spec.as_ptr()) };
        true
    }

    pub fn present(spec: &str) {
        if let Ok(spec) = CString::new(spec) {
            // SAFETY: the text ends in a zero and is copied before this returns.
            unsafe { boo_native_present(spec.as_ptr()) };
        }
    }

    pub fn look(style: u8, tint: u32) {
        boo_native_look(style, tint);
    }

    pub fn blur() {
        boo_native_blur();
    }

    pub fn glass() -> bool {
        boo_native_glass()
    }
}

#[cfg(not(target_os = "ios"))]
mod door {
    use raw_window_handle::HasWindowHandle;

    pub const fn start() {}
    pub fn put(_: &impl HasWindowHandle, _: &str, _: &str) -> bool {
        false
    }
    pub const fn present(_: &str) {}
    pub const fn look(_: u8, _: u32) {}
    pub const fn blur() {}
    pub const fn glass() -> bool {
        true
    }
}
