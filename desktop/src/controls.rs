use crate::{Action, Studio, theme::Colors};
use rune::{Color, El, ScrollSpec, TextStyle, Tx, col, icon, row, text};

pub const CAPTION: TextStyle = TextStyle::new(12., 400.).lh(16.);
/// A key on a button, as T3 Code sets it.
pub const BADGE: TextStyle = TextStyle::new(12., 500.).lh(16.);
pub const LABEL: TextStyle = TextStyle::new(14., 400.).lh(20.);
pub const TITLE: TextStyle = TextStyle::new(14., 500.).lh(20.);
pub const BODY: TextStyle = TextStyle::new(14., 400.).lh(22.);
pub const CODE: TextStyle = TextStyle::new(13., 400.).mono().lh(20.);

#[path = "../../assets/brand.rs"]
mod logo;
pub use logo::brand;

#[expect(dead_code, reason = "The phone draws a few of its own.")]
#[path = "../../assets/icons.rs"]
mod icons;
pub use icons::Icon;

pub fn button(key: impl Into<String>, label: impl Into<String>, c: Colors, action: Action) -> El {
    row()
        .key(key.into())
        .role("button")
        .label(label.into())
        .focusable(true)
        .h(32.)
        .center_y()
        .radius(c.round(8.))
        .gap(8.)
        .px(9.)
        .hover(c.text.alpha(0.06))
        .press(c.text.alpha(0.1))
        .on_press(move |s: &mut Studio, tx: &mut Tx| s.act(action.clone(), tx))
}

pub fn small(
    key: impl Into<String>,
    label: &'static str,
    icon: Icon,
    c: Colors,
    action: Action,
) -> El {
    button(key, label, c, action)
        .px(0.)
        .w(28.)
        .h(28.)
        .center()
        .help(label)
        .child(icon.draw(16., c.muted))
}

/// What a row offers while the pointer is on it. It lies over the end of the
/// row, so it takes no room from the text, and the row is a `hover_group`.
pub fn over_row(tools: El, shown: bool, c: Colors) -> El {
    tools
        .center_y()
        .radius(c.round(7.))
        .fill(c.surface.mix(c.text, 0.05))
        .group_opacity(if shown { 1. } else { 0. }, 1.)
        .pin(None, Some(3.), Some(3.), None)
}

/// A button that folds what stands under it.
pub fn folding(
    key: impl Into<String>,
    label: &'static str,
    open: bool,
    c: Colors,
    action: Action,
) -> El {
    button(key, label, c, action)
        .px(0.)
        .w(28.)
        .h(28.)
        .center()
        .help(label)
        .child(turning(open, 16., c.muted))
}

/// T3 Code's 32 point circles for sending and stopping.
fn circle(key: String, label: &'static str, fill: Color, c: Colors, action: Action) -> El {
    button(key, label, c, action)
        .w(32.)
        .h(32.)
        .center()
        .px(0.)
        .radius(16.)
        .fill(fill)
        .hover(fill.mix(c.text, 0.1))
        .press(fill.mix(c.background, 0.18))
        .help(label)
}

/// The arrow T3 Code draws in its send button.
static ARROW: rune::Icon = rune::Icon {
    name: "Send",
    view: 14.,
    body: r#"<path d="M7 11.5V2.5M7 2.5L3 6.5M7 2.5L11 6.5" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

pub fn send_circle(key: String, enabled: bool, c: Colors, action: Action) -> El {
    let (fill, ink) = if enabled {
        (c.accent, c.ink())
    } else {
        (c.text.alpha(0.12), c.muted)
    };
    circle(key, "Submit message", fill, c, action)
        .disabled(!enabled)
        .child(icon(&ARROW, 14.).color(ink))
}

pub fn queue_circle(key: String, c: Colors, action: Action) -> El {
    circle(key, "Queue follow-up", c.accent, c, action)
        .help("Queue message")
        .child(Icon::Queue.draw(16., c.ink()))
}

pub fn stop_circle(key: String, c: Colors, action: Action) -> El {
    circle(key, "Stop", Color::srgb(STOP).alpha(0.9), c, action)
        .help("Interrupt (Esc)")
        .child(rune::el().w(8.).h(8.).radius(1.5).fill(Color::WHITE))
}

const STOP: u32 = 0x00e4_383b;

/// T3 Code's ghost `xs` button: 24 tall, 8 inset around a 12 icon, 8 radius.
pub fn tool(
    key: impl Into<String>,
    label: &'static str,
    icon: Icon,
    c: Colors,
    action: Action,
) -> El {
    tool_frame(key, label, c, action).child(icon.draw(12., c.muted))
}

pub fn tool_frame(key: impl Into<String>, label: &'static str, c: Colors, action: Action) -> El {
    button(key, label, c, action)
        .px(0.)
        .w(28.)
        .h(24.)
        .center()
        .radius(c.soft(8.))
        .help(label)
}

pub fn named(
    key: impl Into<String>,
    label: &'static str,
    icon: Icon,
    c: Colors,
    action: Action,
) -> El {
    button(key, label, c, action)
        .child(icon.draw(16., c.muted))
        .child(text(label).font(LABEL).color(c.text))
}

pub fn primary(key: impl Into<String>, title: impl Into<String>, c: Colors, action: Action) -> El {
    let title = title.into();
    button(key, title.clone(), c, action)
        .h(32.)
        .center()
        .px(12.)
        .fill(c.accent)
        .hover(c.accent.mix(c.text, 0.09))
        .press(c.accent.mix(c.background, 0.18))
        .child(text(title).font(TITLE).color(c.ink()))
}

/// The mark of a row that folds. It points right and turns down as it opens.
pub fn turning(open: bool, size: f32, color: Color) -> El {
    Icon::Chevron.draw(size, color).rotate(if open {
        std::f32::consts::FRAC_PI_2
    } else {
        0.
    })
}

/// How far ahead of the clock a turning mark aims. Its owner has to draw it
/// again before this runs out, or it comes to a stop.
const LEAD: f32 = 0.8;
pub const SPIN: std::time::Duration = std::time::Duration::from_millis(500);

/// A mark that turns once a second while something is under way.
pub fn spinning(size: f32, color: Color) -> El {
    static START: std::sync::LazyLock<std::time::Instant> =
        std::sync::LazyLock::new(std::time::Instant::now);
    let turns = START.elapsed().as_secs_f32() + LEAD;
    Icon::Working
        .draw(size, color)
        .rotate(turns * std::f32::consts::TAU)
        .rotate_motion(rune::Curve::tween(LEAD, rune::Easing::Linear))
}

/// A row wider than its place, moved sideways with the wheel.
pub fn scroll_x(key: impl Into<String>) -> El {
    row().key(key.into()).w_full().min_w(0.).scroll_x()
}

pub fn scroll(key: impl Into<String>) -> El {
    col()
        .key(key.into())
        .w_full()
        .grow(1.)
        .min_h(0.)
        .shrink()
        .scroll(ScrollSpec::default())
}
